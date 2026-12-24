// 基础设施层持久化具体实现：chunkManager 的 SQLite 版（Infru::mapper）。
// chunk 内容以 BLOB 形式存放在与元数据相同的 SQLite 数据库 chunks 表中；
// 与 sqliteMapper 共享同一个 Arc<sqliteStore>，因此 chunk 写入与元数据写入
// 处于同一个 SQLite 事务，回滚时一起回滚。
// 临时目录 temp/<versionId> 只作为备份过程中的暂存，不是持久化存储。

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use rusqlite::{params, OptionalExtension};

use crate::error::{error, errorCode, result};
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::Infru::system::logging;

use super::sqliteStoreModule::mapSqliteError;
use super::sqliteStoreModule::sqliteStore;

#[derive(Clone)]
pub struct sqliteChunkManager {
    store: Arc<sqliteStore>,
}

impl sqliteChunkManager {
    pub fn new(store: Arc<sqliteStore>) -> Self {
        logging::initialize();
        log::debug!("sqliteChunkManager 装配完成");
        Self { store }
    }

    pub fn store(&self) -> Arc<sqliteStore> {
        self.store.clone()
    }
}

impl chunkManager for sqliteChunkManager {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        log::debug!(
            "sqliteChunkManager 写 chunk: repoId={repoId}, chunkHash={chunkHash}, bytes={}",
            content.len()
        );
        let size = content.len() as i64;
        self.store.withConnection(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
                params![repoId, chunkHash, content, size],
            )
            .map_err(|e| mapSqliteError("写 chunk 失败", e))?;
            Ok(())
        })
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        self.store.withConnection(|conn| {
            let content = conn
                .query_row(
                    "SELECT content FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2",
                    params![repoId, chunkHash],
                    |row| row.get::<_, Vec<u8>>(0),
                )
                .optional()
                .map_err(|e| mapSqliteError("读 chunk 失败", e))?;
            match content {
                Some(bytes) => {
                    log::debug!(
                        "sqliteChunkManager 读 chunk: repoId={repoId}, chunkHash={chunkHash}, bytes={}",
                        bytes.len()
                    );
                    Ok(bytes)
                }
                None => {
                    log::debug!(
                        "sqliteChunkManager 读取 chunk 缺失: repoId={repoId}, chunkHash={chunkHash}"
                    );
                    Err(error::illegalStateOf(format!(
                        "库里没有这块 chunk: {chunkHash}"
                    )))
                }
            }
        })
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        let mut pending: Vec<(String, Vec<u8>)> = Vec::new();
        for entry in std::fs::read_dir(tempChunkFolderPath).map_err(|e| {
            error::from(e)
                .withCode(errorCode::backupStorageUnavailable)
                .withFailedPath(tempChunkFolderPath)
        })? {
            let entry = entry.map_err(|e| {
                error::from(e)
                    .withCode(errorCode::backupStorageUnavailable)
                    .withFailedPath(tempChunkFolderPath)
            })?;
            let entryPath = entry.path();
            let fileType = entry.file_type().map_err(|e| {
                error::from(e)
                    .withCode(errorCode::backupStorageUnavailable)
                    .withFailedPath(&entryPath)
            })?;
            if !fileType.is_file() {
                continue;
            }
            let chunkHash = entry.file_name().to_string_lossy().into_owned();
            let content = std::fs::read(&entryPath).map_err(|e| {
                error::from(e)
                    .withCode(errorCode::backupStorageUnavailable)
                    .withFailedPath(&entryPath)
            })?;
            pending.push((chunkHash, content));
        }
        let count = pending.len();
        self.store.withAtomicConnection(|conn| {
            let mut stmt = conn
                .prepare(
                    "INSERT OR IGNORE INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(|e| mapSqliteError("准备 chunk 入库语句失败", e))?;
            for (chunkHash, content) in &pending {
                let size = content.len() as i64;
                stmt.execute(params![repoId, chunkHash, content, size])
                    .map_err(|e| mapSqliteError("临时目录 chunk 入库失败", e))?;
            }
            Ok(())
        })?;
        log::debug!(
            "sqliteChunkManager 临时目录入库完成: repoId={repoId}, tempPath={}, chunks={count}",
            tempChunkFolderPath.display()
        );
        Ok(())
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        let waiting: Vec<String> = repo.getChunksWaitingDlt().iter().cloned().collect();
        log::debug!(
            "sqliteChunkManager 清理无头 chunk: repoId={}, chunks={}",
            repo.getRepoId(),
            waiting.len()
        );
        self.store.withAtomicConnection(|conn| {
            let mut stmt = conn
                .prepare("DELETE FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2")
                .map_err(|e| mapSqliteError("准备清理无头 chunk 语句失败", e))?;
            for chunkHash in &waiting {
                stmt.execute(params![repo.getRepoId(), chunkHash])
                    .map_err(|e| mapSqliteError("清理无头 chunk 失败", e))?;
            }
            Ok(())
        })
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        log::debug!("sqliteChunkManager 清空仓库 chunk: repoId={repoId}");
        self.store.withConnection(|conn| {
            conn.execute("DELETE FROM chunks WHERE repo_id = ?1", params![repoId])
                .map_err(|e| mapSqliteError("删除仓库 chunk 失败", e))?;
            Ok(())
        })
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.store.withConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT chunk_hash FROM chunks WHERE repo_id = ?1")
                .map_err(|e| mapSqliteError("准备 chunk hash 列表查询失败", e))?;
            let rows = stmt
                .query_map(params![repoId], |row| row.get::<_, String>(0))
                .map_err(|e| mapSqliteError("查询 chunk hash 列表失败", e))?;
            let mut out = HashSet::new();
            for row in rows {
                out.insert(row.map_err(|e| mapSqliteError("读取 chunk hash 行失败", e))?);
            }
            Ok(out)
        })
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        self.store.withConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT chunk_hash, content FROM chunks WHERE repo_id = ?1")
                .map_err(|e| mapSqliteError("准备仓库 chunk 字节查询失败", e))?;
            let rows = stmt
                .query_map(params![repoId], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
                })
                .map_err(|e| mapSqliteError("查询仓库 chunk 字节失败", e))?;
            let mut out = HashMap::new();
            for row in rows {
                let (hash, content) =
                    row.map_err(|e| mapSqliteError("读取仓库 chunk 字节行失败", e))?;
                out.insert(hash, content);
            }
            Ok(out)
        })
    }
}
