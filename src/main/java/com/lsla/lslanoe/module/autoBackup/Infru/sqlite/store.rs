use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, ErrorCode, OptionalExtension, Row};

use crate::error::{error, result};
use crate::module::autoBackup::constants::DEFAULT_GLOBAL_INTERVAL_SECS;
use crate::module::autoBackup::domain::model::{
    OutcomeKind, RunSummary, ScheduleRecord, TriggerKind,
};

pub struct AutoBackupStore {
    conn: Connection,
    dbPath: PathBuf,
}

impl AutoBackupStore {
    pub fn open(path: &Path) -> result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)
            .map_err(|e| error::dbOf(format!("打开自动备份数据库失败: {e}")))?;
        conn.busy_timeout(Duration::from_secs(5))
            .map_err(|e| error::dbOf(format!("设置自动备份 busy_timeout 失败: {e}")))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(|e| error::dbOf(format!("设置自动备份连接参数失败: {e}")))?;
        Ok(Self {
            conn,
            dbPath: path.to_path_buf(),
        })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn probeWriteConflict(&self) -> result<bool> {
        let probeConn = Connection::open(&self.dbPath)
            .map_err(|e| error::dbOf(format!("打开自动备份冲突探测连接失败: {e}")))?;
        probeConn
            .busy_timeout(Duration::from_millis(200))
            .map_err(|e| error::dbOf(format!("设置自动备份冲突探测超时失败: {e}")))?;
        match probeConn.execute_batch("BEGIN IMMEDIATE") {
            Ok(()) => {
                probeConn
                    .execute_batch("ROLLBACK")
                    .map_err(|e| error::dbOf(format!("释放自动备份冲突探测事务失败: {e}")))?;
                Ok(false)
            }
            Err(rusqlite::Error::SqliteFailure(ffiErr, _))
                if ffiErr.code == ErrorCode::DatabaseBusy
                    || ffiErr.code == ErrorCode::DatabaseLocked =>
            {
                Ok(true)
            }
            Err(e) => Err(error::dbOf(format!("自动备份冲突探测失败: {e}"))),
        }
    }

    pub fn beginImmediate(&self) -> result<()> {
        self.conn
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(|e| error::dbOf(format!("开启自动备份写事务失败: {e}")))
    }

    pub fn commit(&self) -> result<()> {
        self.conn
            .execute_batch("COMMIT")
            .map_err(|e| error::dbOf(format!("提交自动备份写事务失败: {e}")))
    }

    pub fn rollback(&self) -> result<()> {
        self.conn
            .execute_batch("ROLLBACK")
            .map_err(|e| error::dbOf(format!("回滚自动备份写事务失败: {e}")))
    }

    pub fn getMeta(&self, key: &str) -> result<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM ab_meta WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| error::dbOf(format!("读取自动备份元数据失败: {e}")))
    }

    pub fn setMeta(&self, key: &str, value: &str) -> result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO ab_meta (key, value) VALUES (?1, ?2)",
                params![key, value],
            )
            .map_err(|e| error::dbOf(format!("写入自动备份元数据失败: {e}")))?;
        Ok(())
    }

    pub fn getGlobalIntervalSecs(&self) -> result<i64> {
        let value: Option<i64> = self
            .conn
            .query_row(
                "SELECT global_interval_secs FROM ab_config WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| error::dbOf(format!("读取自动备份全局间隔失败: {e}")))?;
        Ok(value.unwrap_or(DEFAULT_GLOBAL_INTERVAL_SECS))
    }

    pub fn setGlobalIntervalSecs(&self, secs: i64, updatedAtMs: i64) -> result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO ab_config (id, global_interval_secs, updated_at_ms) VALUES (1, ?1, ?2)",
                params![secs, updatedAtMs],
            )
            .map_err(|e| error::dbOf(format!("写入自动备份全局间隔失败: {e}")))?;
        Ok(())
    }

    pub fn rescheduleEnabledWithoutOverride(&self, nextRunAtMs: i64) -> result<()> {
        self.conn
            .execute(
                "UPDATE ab_schedule SET next_run_at_ms = ?1 WHERE enabled = 1 AND interval_override_secs IS NULL",
                params![nextRunAtMs],
            )
            .map_err(|e| error::dbOf(format!("重排自动备份计划失败: {e}")))?;
        Ok(())
    }

    pub fn getSchedule(&self, repoId: i64) -> result<Option<ScheduleRecord>> {
        self.conn
            .query_row(
                "SELECT * FROM ab_schedule WHERE repo_id = ?1",
                params![repoId],
                rowToSchedule,
            )
            .optional()
            .map_err(|e| error::dbOf(format!("读取自动备份计划失败: {e}")))
    }

    pub fn listSchedules(&self) -> result<Vec<ScheduleRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT * FROM ab_schedule ORDER BY repo_id ASC")
            .map_err(|e| error::dbOf(format!("读取自动备份计划列表失败: {e}")))?;
        let rows = stmt
            .query_map([], rowToSchedule)
            .map_err(|e| error::dbOf(format!("查询自动备份计划列表失败: {e}")))?;
        rows.map(|row| row.map_err(|e| error::dbOf(format!("解析自动备份计划失败: {e}"))))
            .collect()
    }

    pub fn findDueSchedules(&self, nowMs: i64) -> result<Vec<ScheduleRecord>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT * FROM ab_schedule
                 WHERE enabled = 1 AND running_since_ms IS NULL
                   AND (next_run_at_ms <= ?1 OR delay_run_at_ms <= ?1)
                 ORDER BY CASE
                     WHEN next_run_at_ms <= ?1 AND (delay_run_at_ms IS NULL OR next_run_at_ms <= delay_run_at_ms)
                     THEN next_run_at_ms ELSE delay_run_at_ms
                 END ASC,
                 CASE
                     WHEN next_run_at_ms <= ?1 AND (delay_run_at_ms IS NULL OR next_run_at_ms <= delay_run_at_ms)
                     THEN 0 ELSE 1
                 END ASC,
                 repo_id ASC",
            )
            .map_err(|e| error::dbOf(format!("准备查询到期自动备份计划失败: {e}")))?;
        let rows = stmt
            .query_map(params![nowMs], rowToSchedule)
            .map_err(|e| error::dbOf(format!("查询到期自动备份计划失败: {e}")))?;
        rows.map(|row| row.map_err(|e| error::dbOf(format!("解析到期自动备份计划失败: {e}"))))
            .collect()
    }

    pub fn findEarliestDueSchedule(&self, nowMs: i64) -> result<Option<ScheduleRecord>> {
        self.conn
            .query_row(
                "SELECT * FROM ab_schedule
                 WHERE enabled = 1 AND running_since_ms IS NULL
                   AND (next_run_at_ms <= ?1 OR delay_run_at_ms <= ?1)
                 ORDER BY CASE
                     WHEN next_run_at_ms <= ?1 AND (delay_run_at_ms IS NULL OR next_run_at_ms <= delay_run_at_ms)
                     THEN next_run_at_ms ELSE delay_run_at_ms
                 END ASC,
                 CASE
                     WHEN next_run_at_ms <= ?1 AND (delay_run_at_ms IS NULL OR next_run_at_ms <= delay_run_at_ms)
                     THEN 0 ELSE 1
                 END ASC,
                 repo_id ASC
                 LIMIT 1",
                params![nowMs],
                rowToSchedule,
            )
            .optional()
            .map_err(|e| error::dbOf(format!("读取最早到期自动备份计划失败: {e}")))
    }

    pub fn insertSchedule(&self, record: &ScheduleRecord) -> result<()> {
        self.conn
            .execute(
                "INSERT INTO ab_schedule (
                    repo_id, interval_override_secs, enabled, paused_by_system,
                    resume_snapshot_enabled, next_run_at_ms, delay_run_at_ms,
                    delay_scheduled_at_ms, running_since_ms, last_attempt_at_ms,
                    last_success_at_ms, last_outcome, last_message
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params_from_iter(scheduleParams(record)),
            )
            .map_err(|e| error::dbOf(format!("插入自动备份计划失败: {e}")))?;
        Ok(())
    }

    pub fn upsertSchedule(&self, record: &ScheduleRecord) -> result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO ab_schedule (
                    repo_id, interval_override_secs, enabled, paused_by_system,
                    resume_snapshot_enabled, next_run_at_ms, delay_run_at_ms,
                    delay_scheduled_at_ms, running_since_ms, last_attempt_at_ms,
                    last_success_at_ms, last_outcome, last_message
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params_from_iter(scheduleParams(record)),
            )
            .map_err(|e| error::dbOf(format!("写入自动备份计划失败: {e}")))?;
        Ok(())
    }

    pub fn updateSchedule(&self, record: &ScheduleRecord) -> result<()> {
        self.conn
            .execute(
                "UPDATE ab_schedule SET
                    interval_override_secs = ?2,
                    enabled = ?3,
                    paused_by_system = ?4,
                    resume_snapshot_enabled = ?5,
                    next_run_at_ms = ?6,
                    delay_run_at_ms = ?7,
                    delay_scheduled_at_ms = ?8,
                    running_since_ms = ?9,
                    last_attempt_at_ms = ?10,
                    last_success_at_ms = ?11,
                    last_outcome = ?12,
                    last_message = ?13
                 WHERE repo_id = ?1",
                params_from_iter(scheduleParams(record)),
            )
            .map_err(|e| error::dbOf(format!("更新自动备份计划失败: {e}")))?;
        Ok(())
    }

    pub fn deleteSchedule(&self, repoId: i64) -> result<()> {
        self.conn
            .execute(
                "DELETE FROM ab_schedule WHERE repo_id = ?1",
                params![repoId],
            )
            .map_err(|e| error::dbOf(format!("删除自动备份计划失败: {e}")))?;
        Ok(())
    }

    pub fn clearRunningSince(&self, repoId: i64) -> result<()> {
        self.conn
            .execute(
                "UPDATE ab_schedule SET running_since_ms = NULL WHERE repo_id = ?1",
                params![repoId],
            )
            .map_err(|e| error::dbOf(format!("清理自动备份运行占位失败: {e}")))?;
        Ok(())
    }

    pub fn clearAllRunningSince(&self) -> result<()> {
        self.conn
            .execute("UPDATE ab_schedule SET running_since_ms = NULL", [])
            .map_err(|e| error::dbOf(format!("清理自动备份崩溃残留失败: {e}")))?;
        Ok(())
    }

    pub fn claimRegularRun(
        &self,
        repoId: i64,
        nowMs: i64,
        placeholderNextRunAtMs: i64,
    ) -> result<()> {
        self.conn
            .execute(
                "UPDATE ab_schedule SET running_since_ms = ?1, next_run_at_ms = ?2
                 WHERE repo_id = ?3 AND enabled = 1",
                params![nowMs, placeholderNextRunAtMs, repoId],
            )
            .map_err(|e| error::dbOf(format!("认领常规自动备份失败: {e}")))?;
        Ok(())
    }

    pub fn claimDelayRun(&self, repoId: i64, nowMs: i64) -> result<()> {
        self.conn
            .execute(
                "UPDATE ab_schedule SET running_since_ms = ?1, delay_run_at_ms = NULL, delay_scheduled_at_ms = NULL
                 WHERE repo_id = ?2 AND enabled = 1",
                params![nowMs, repoId],
            )
            .map_err(|e| error::dbOf(format!("认领延迟自动备份失败: {e}")))?;
        Ok(())
    }

    pub fn insertRun(&self, summary: &RunSummary) -> result<i64> {
        self.conn
            .execute(
                "INSERT INTO ab_run (
                    repo_id, trigger_kind, started_at_ms, finished_at_ms,
                    outcome, version_id, message
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    summary.repoId,
                    summary.triggerKind.asStr(),
                    summary.startedAtMs,
                    summary.finishedAtMs,
                    summary.outcome.asStr(),
                    summary.versionId,
                    summary.message,
                ],
            )
            .map_err(|e| error::dbOf(format!("写入自动备份执行记录失败: {e}")))?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn listRunsByRepo(&self, repoId: i64) -> result<Vec<RunSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT repo_id, trigger_kind, started_at_ms, finished_at_ms,
                        outcome, version_id, message
                 FROM ab_run WHERE repo_id = ?1 ORDER BY run_id ASC",
            )
            .map_err(|e| error::dbOf(format!("准备读取自动备份执行记录失败: {e}")))?;
        let rows = stmt
            .query_map(params![repoId], rowToRunSummary)
            .map_err(|e| error::dbOf(format!("读取自动备份执行记录失败: {e}")))?;
        rows.map(|row| row.map_err(|e| error::dbOf(format!("解析自动备份执行记录失败: {e}"))))
            .collect()
    }

    pub fn getDaemonHeartbeat(&self) -> result<Option<(i32, i64, i64)>> {
        self.conn
            .query_row(
                "SELECT pid, started_at_ms, beat_at_ms FROM ab_daemon_heartbeat WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|e| error::dbOf(format!("读取自动备份后台心跳失败: {e}")))
    }

    pub fn upsertDaemonHeartbeat(&self, pid: i32, startedAtMs: i64, beatAtMs: i64) -> result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO ab_daemon_heartbeat (id, pid, started_at_ms, beat_at_ms)
                 VALUES (1, ?1, ?2, ?3)",
                params![pid, startedAtMs, beatAtMs],
            )
            .map_err(|e| error::dbOf(format!("写入自动备份后台心跳失败: {e}")))?;
        Ok(())
    }
}

fn scheduleParams(record: &ScheduleRecord) -> [Value; 13] {
    [
        Value::Integer(record.repoId),
        record
            .intervalOverrideSecs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        Value::Integer(i64::from(record.enabled)),
        Value::Integer(i64::from(record.pausedBySystem)),
        record
            .resumeSnapshotEnabled
            .map(|v| Value::Integer(i64::from(v)))
            .unwrap_or(Value::Null),
        record
            .nextRunAtMs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        record
            .delayRunAtMs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        record
            .delayScheduledAtMs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        record
            .runningSinceMs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        record
            .lastAttemptAtMs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        record
            .lastSuccessAtMs
            .map(Value::Integer)
            .unwrap_or(Value::Null),
        record
            .lastOutcome
            .as_ref()
            .map(|o| Value::Text(o.asStr().to_string()))
            .unwrap_or(Value::Null),
        record
            .lastMessage
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
    ]
}

fn rowToSchedule(row: &Row<'_>) -> rusqlite::Result<ScheduleRecord> {
    let lastOutcome: Option<String> = row.get("last_outcome")?;
    Ok(ScheduleRecord {
        repoId: row.get("repo_id")?,
        intervalOverrideSecs: row.get("interval_override_secs")?,
        enabled: row.get::<_, i64>("enabled")? != 0,
        pausedBySystem: row.get::<_, i64>("paused_by_system")? != 0,
        resumeSnapshotEnabled: row
            .get::<_, Option<i64>>("resume_snapshot_enabled")?
            .map(|v| v != 0),
        nextRunAtMs: row.get("next_run_at_ms")?,
        delayRunAtMs: row.get("delay_run_at_ms")?,
        delayScheduledAtMs: row.get("delay_scheduled_at_ms")?,
        runningSinceMs: row.get("running_since_ms")?,
        lastAttemptAtMs: row.get("last_attempt_at_ms")?,
        lastSuccessAtMs: row.get("last_success_at_ms")?,
        lastOutcome: lastOutcome.as_deref().and_then(OutcomeKind::fromStr),
        lastMessage: row.get("last_message")?,
    })
}

fn rowToRunSummary(row: &Row<'_>) -> rusqlite::Result<RunSummary> {
    let triggerKind: String = row.get("trigger_kind")?;
    let outcome: String = row.get("outcome")?;
    Ok(RunSummary {
        repoId: row.get("repo_id")?,
        triggerKind: TriggerKind::fromStr(&triggerKind).unwrap_or(TriggerKind::Regular),
        startedAtMs: row.get("started_at_ms")?,
        finishedAtMs: row.get("finished_at_ms")?,
        outcome: OutcomeKind::fromStr(&outcome).unwrap_or(OutcomeKind::Failed),
        versionId: row.get("version_id")?,
        message: row.get("message")?,
    })
}
