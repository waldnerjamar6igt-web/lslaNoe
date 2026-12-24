// 基础设施层 SQLite 共享存储句柄（Infru::mapper）。
// 一个 sqliteStore 对应一个 SQLite 数据库文件与一个连接；
// sqliteMapper 与 sqliteChunkManager 必须共享同一个 Arc<sqliteStore>，
// 从而让元数据写入、chunk 写入、显式事务全部落在同一个数据库与同一个连接上。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::Connection;

use crate::error::{error, errorCode, errorTag, result};

use super::sqliteSchemaModule;

const SAVEPOINT_NAME: &str = "lslaNoeAtomic";

pub(crate) fn mapSqliteError(context: &str, err: rusqlite::Error) -> error {
    use rusqlite::ffi::ErrorCode as sqliteCode;
    let code = match err.sqlite_error_code() {
        Some(sqliteCode::DatabaseBusy | sqliteCode::DatabaseLocked) => {
            return error::externalOf(context, err)
                .withCode(errorCode::backupPersistFailed)
                .withTag(errorTag::databaseBusy);
        }
        Some(
            sqliteCode::DiskFull
            | sqliteCode::SystemIoFailure
            | sqliteCode::PermissionDenied
            | sqliteCode::CannotOpen
            | sqliteCode::ReadOnly,
        ) => errorCode::backupStorageUnavailable,
        _ => errorCode::backupPersistFailed,
    };
    error::externalOf(context, err).withCode(code)
}

pub(crate) fn isConflictError(err: &error) -> bool {
    err.hasTag(errorTag::databaseBusy) || err.hasTag(errorTag::lockContention)
}

pub struct sqliteStore {
    path: PathBuf,
    connection: Mutex<Connection>,
}

impl sqliteStore {
    /* 职责实现 :
    打开（或创建）一个 lslaNoe SQLite 数据库文件，配置连接参数并初始化/检查 schema。
    */
    pub fn open(path: impl AsRef<Path>) -> result<Arc<Self>> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    error::from(e)
                        .withCode(errorCode::backupStorageUnavailable)
                        .withFailedPath(parent)
                })?;
            }
        }
        let conn = Connection::open(&path).map_err(|e| {
            mapSqliteError(&format!("打开 SQLite 数据库失败: {}", path.display()), e)
                .withFailedPath(path.clone())
        })?;
        conn.busy_timeout(Duration::from_secs(5))
            .map_err(|e| mapSqliteError("设置 SQLite busy_timeout 失败", e))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;",
        )
        .map_err(|e| mapSqliteError("设置 SQLite 连接参数失败", e))?;
        sqliteSchemaModule::initialize(&conn)?;
        Ok(Arc::new(Self {
            path,
            connection: Mutex::new(conn),
        }))
    }

    /* 数据库文件路径；生产环境由装配层传入，测试经测试支撑传入临时路径。 */
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn withConnection<T>(&self, f: impl FnOnce(&Connection) -> result<T>) -> result<T> {
        let guard = self
            .connection
            .lock()
            .map_err(|_| error::dbOf("SQLite 连接互斥锁已中毒"))?;
        f(&guard)
    }

    /* 单次多语句写操作若不在显式事务内，则用 SAVEPOINT 保证这一次方法调用原子；
    若已经在显式事务内，则直接加入外层事务，由 commandService 统一提交/回滚。 */
    pub(super) fn withAtomicConnection<T>(
        &self,
        f: impl FnOnce(&Connection) -> result<T>,
    ) -> result<T> {
        self.withConnection(|conn| {
            if conn.is_autocommit() {
                conn.execute_batch(&format!("SAVEPOINT {SAVEPOINT_NAME}"))
                    .map_err(|e| mapSqliteError("创建 SQLite SAVEPOINT 失败", e))?;
                match f(conn) {
                    Ok(value) => {
                        conn.execute_batch(&format!("RELEASE SAVEPOINT {SAVEPOINT_NAME}"))
                            .map_err(|e| mapSqliteError("释放 SQLite SAVEPOINT 失败", e))?;
                        Ok(value)
                    }
                    Err(err) => {
                        match conn.execute_batch(&format!(
                            "ROLLBACK TO SAVEPOINT {SAVEPOINT_NAME}; RELEASE SAVEPOINT {SAVEPOINT_NAME}"
                        )) {
                            Ok(()) => Err(err),
                            Err(rollbackErr) => Err(error::rollbackFailure(
                                err,
                                mapSqliteError("回滚 SQLite SAVEPOINT 失败", rollbackErr),
                            )),
                        }
                    }
                }
            } else {
                f(conn)
            }
        })
    }

    pub(super) fn beginTransaction(&self) -> result<()> {
        self.withConnection(|conn| {
            if !conn.is_autocommit() {
                log::warn!("事务状态异常: 存在未结束事务，禁止嵌套事务");
                return Err(
                    error::illegalStateOf("事务已开启，禁止嵌套事务").withCode(errorCode::internal)
                );
            }
            conn.execute_batch("BEGIN IMMEDIATE")
                .map_err(|e| mapSqliteError("开启 SQLite 事务失败", e))
        })
    }

    pub(super) fn commitTransaction(&self) -> result<()> {
        self.withConnection(|conn| {
            if conn.is_autocommit() {
                log::warn!("事务状态异常: 当前无活动事务，无法提交");
                return Err(error::illegalStateOf("没有可提交的事务").withCode(errorCode::internal));
            }
            conn.execute_batch("COMMIT")
                .map_err(|e| mapSqliteError("提交 SQLite 事务失败", e))
        })
    }

    pub(super) fn rollbackTransaction(&self) -> result<()> {
        self.withConnection(|conn| {
            if conn.is_autocommit() {
                log::warn!("事务状态异常: 当前无活动事务，无法回滚");
                return Err(error::illegalStateOf("没有可回滚的事务").withCode(errorCode::internal));
            }
            conn.execute_batch("ROLLBACK")
                .map_err(|e| mapSqliteError("回滚 SQLite 事务失败", e))
        })
    }
}
