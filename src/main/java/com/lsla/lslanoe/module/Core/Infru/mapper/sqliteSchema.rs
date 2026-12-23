// 基础设施层 SQLite schema（v1）。
// 负责数据库身份、schemaVersion 检查以及初始建表；
// 后续结构变更只允许在这里按版本追加迁移，不在业务层散落 CREATE/ALTER。

use rusqlite::Connection;

use crate::error::{error, result};

pub(super) const CURRENT_SCHEMA_VERSION: i64 = 1;
pub(super) const APPLICATION_ID: i64 = 0x4C534C41;

const SCHEMA_V1: &str = r#"
CREATE TABLE repos (
    repo_id       INTEGER PRIMARY KEY AUTOINCREMENT,
    target_path   TEXT NULL,
    generate_time TEXT NOT NULL,
    path_status   TEXT NOT NULL CHECK(path_status IN ('REACHABLE', 'UNREACHABLE'))
);

CREATE TABLE repo_version_refs (
    repo_id    INTEGER NOT NULL REFERENCES repos(repo_id) ON DELETE CASCADE,
    version_id INTEGER NOT NULL,
    position   INTEGER NOT NULL,
    PRIMARY KEY (repo_id, version_id)
);

CREATE TABLE versions (
    version_id    INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id       INTEGER NOT NULL,
    generate_time TEXT NOT NULL,
    target_path   TEXT NOT NULL
);

CREATE TABLE version_files (
    version_id         INTEGER NOT NULL REFERENCES versions(version_id) ON DELETE CASCADE,
    file_index         INTEGER NOT NULL,
    relative_path      TEXT NOT NULL,
    size               INTEGER NOT NULL,
    last_modified_time TEXT NOT NULL,
    permissions        TEXT NOT NULL,
    owner              TEXT NULL,
    group_name         TEXT NULL,
    file_id            INTEGER NOT NULL,
    intnl_file_id      INTEGER NULL,
    is_init_finished   INTEGER NOT NULL CHECK(is_init_finished IN (0, 1)),
    PRIMARY KEY (version_id, file_index)
);

CREATE TABLE file_chunks (
    version_id  INTEGER NOT NULL,
    file_index  INTEGER NOT NULL,
    chunk_index INTEGER NOT NULL,
    chunk_hash  TEXT NOT NULL,
    PRIMARY KEY (version_id, file_index, chunk_index),
    FOREIGN KEY (version_id, file_index)
        REFERENCES version_files(version_id, file_index) ON DELETE CASCADE
);

CREATE TABLE folder_nodes (
    version_id         INTEGER NOT NULL REFERENCES versions(version_id) ON DELETE CASCADE,
    node_id            INTEGER NOT NULL,
    parent_node_id     INTEGER NULL,
    child_index        INTEGER NOT NULL,
    relative_path      TEXT NOT NULL,
    last_modified_time TEXT NOT NULL,
    permissions        TEXT NOT NULL,
    owner              TEXT NULL,
    group_name         TEXT NULL,
    PRIMARY KEY (version_id, node_id)
);

CREATE TABLE version_chunk_refs (
    version_id INTEGER NOT NULL REFERENCES versions(version_id) ON DELETE CASCADE,
    chunk_hash TEXT NOT NULL,
    PRIMARY KEY (version_id, chunk_hash)
);

CREATE TABLE chunk_identities (
    chunk_hash    TEXT PRIMARY KEY,
    repo_id       INTEGER NOT NULL,
    intnl_file_id INTEGER NOT NULL
);

CREATE TABLE chunks (
    repo_id    INTEGER NOT NULL,
    chunk_hash TEXT NOT NULL,
    content    BLOB NOT NULL,
    size       INTEGER NOT NULL,
    PRIMARY KEY (repo_id, chunk_hash)
);

CREATE TABLE auto_backup (
    repo_id          INTEGER PRIMARY KEY,
    interval_secs    INTEGER NOT NULL,
    interval_nanos   INTEGER NOT NULL,
    last_backup_time TEXT NOT NULL,
    next_backup_time TEXT NOT NULL
);

CREATE INDEX idx_repo_version_refs_position ON repo_version_refs(repo_id, position);
CREATE INDEX idx_versions_repo ON versions(repo_id);
CREATE INDEX idx_file_chunks_hash ON file_chunks(chunk_hash);
CREATE INDEX idx_folder_nodes_parent ON folder_nodes(version_id, parent_node_id, child_index);
CREATE INDEX idx_version_chunk_refs_hash ON version_chunk_refs(chunk_hash);
"#;

fn readPragmaInteger(conn: &Connection, name: &str) -> result<i64> {
    let sql = format!("PRAGMA {name}");
    conn.query_row(&sql, [], |row| row.get(0))
        .map_err(|e| error::dbOf(format!("读取 SQLite PRAGMA {name} 失败: {e}")))
}

pub(super) fn initialize(conn: &Connection) -> result<()> {
    let applicationId = readPragmaInteger(conn, "application_id")?;
    let userVersion = readPragmaInteger(conn, "user_version")?;

    if userVersion == 0 && applicationId == 0 {
        conn.execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| error::dbOf(format!("启动 schema 初始化事务失败: {e}")))?;
        let initialized = (|| -> result<()> {
            conn.execute_batch(SCHEMA_V1)
                .map_err(|e| error::dbOf(format!("初始化 SQLite schema 失败: {e}")))?;
            conn.execute_batch(&format!(
                "PRAGMA application_id = {APPLICATION_ID}; PRAGMA user_version = {CURRENT_SCHEMA_VERSION};"
            ))
            .map_err(|e| error::dbOf(format!("写入 SQLite schema 版本失败: {e}")))?;
            Ok(())
        })();
        match initialized {
            Ok(()) => conn
                .execute_batch("COMMIT")
                .map_err(|e| error::dbOf(format!("提交 schema 初始化失败: {e}"))),
            Err(err) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    } else if applicationId != APPLICATION_ID {
        Err(error::dbOf(format!(
            "不是 lslaNoe 的 SQLite 数据库（application_id={applicationId}）"
        )))
    } else if userVersion > CURRENT_SCHEMA_VERSION {
        Err(error::unsupportedOf(format!(
            "数据库 schema 版本 {userVersion} 高于当前程序支持版本 {CURRENT_SCHEMA_VERSION}"
        )))
    } else if userVersion < CURRENT_SCHEMA_VERSION {
        Err(error::unsupportedOf(format!(
            "数据库 schema 版本 {userVersion} 低于当前程序支持版本 {CURRENT_SCHEMA_VERSION}，缺少迁移"
        )))
    } else {
        Ok(())
    }
}
