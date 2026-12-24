use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{error, result};
use crate::module::autoBackup::constants::DEFAULT_GLOBAL_INTERVAL_SECS;
use crate::module::Core::Infru::mapper::mapSqliteError;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS ab_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ab_config (
    id                        INTEGER PRIMARY KEY CHECK (id = 1),
    global_interval_secs      INTEGER NOT NULL,
    updated_at_ms             INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS ab_schedule (
    repo_id                   INTEGER PRIMARY KEY,
    interval_override_secs    INTEGER,
    enabled                   INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1)),
    paused_by_system          INTEGER NOT NULL DEFAULT 0 CHECK (paused_by_system IN (0, 1)),
    resume_snapshot_enabled   INTEGER CHECK (resume_snapshot_enabled IN (0, 1)),
    next_run_at_ms            INTEGER,
    delay_run_at_ms           INTEGER,
    delay_scheduled_at_ms     INTEGER,
    running_since_ms          INTEGER,
    last_attempt_at_ms        INTEGER,
    last_success_at_ms        INTEGER,
    last_outcome              TEXT,
    last_message              TEXT,
    FOREIGN KEY (repo_id) REFERENCES repos(repo_id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ab_schedule_enabled ON ab_schedule(enabled);

CREATE TABLE IF NOT EXISTS ab_run (
    run_id        INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id       INTEGER NOT NULL,
    trigger_kind  TEXT NOT NULL,
    started_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER NOT NULL,
    outcome       TEXT NOT NULL,
    version_id    INTEGER,
    message       TEXT,
    FOREIGN KEY (repo_id) REFERENCES repos(repo_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ab_daemon_heartbeat (
    id            INTEGER PRIMARY KEY CHECK (id = 1),
    pid           INTEGER NOT NULL,
    started_at_ms INTEGER NOT NULL,
    beat_at_ms    INTEGER NOT NULL
);
"#;

pub fn initialize(conn: &Connection) -> result<()> {
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| mapSqliteError("启动自动备份存储初始化事务失败", e))?;
    let initialized = (|| -> result<()> {
        let hasMeta: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'ab_meta')",
                [],
                |row| row.get(0),
            )
            .map_err(|e| mapSqliteError("检查自动备份存储元数据表失败", e))?;
        let schemaVersion: Option<String> = if hasMeta {
            conn.query_row(
                "SELECT value FROM ab_meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| mapSqliteError("读取自动备份存储版本失败", e))?
        } else {
            None
        };
        if let Some(version) = schemaVersion {
            if version != "1" {
                return Err(error::dbOf("不支持的自动备份存储版本"));
            }
        }
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| mapSqliteError("初始化自动备份存储表失败", e))?;
        let nowMs = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT OR IGNORE INTO ab_config (id, global_interval_secs, updated_at_ms) VALUES (1, ?1, ?2)",
            params![DEFAULT_GLOBAL_INTERVAL_SECS, nowMs],
        )
        .map_err(|e| mapSqliteError("初始化自动备份全局配置失败", e))?;
        conn.execute(
            "INSERT OR REPLACE INTO ab_meta (key, value) VALUES ('schema_version', '1')",
            [],
        )
        .map_err(|e| mapSqliteError("写入自动备份存储版本失败", e))?;
        Ok(())
    })();
    match initialized {
        Ok(()) => conn
            .execute_batch("COMMIT")
            .map_err(|e| mapSqliteError("提交自动备份存储初始化失败", e)),
        Err(err) => match conn.execute_batch("ROLLBACK") {
            Ok(()) => Err(err),
            Err(rbErr) => Err(error::rollbackFailure(
                err,
                mapSqliteError("回滚自动备份存储初始化事务失败", rbErr),
            )),
        },
    }
}
