use std::collections::HashSet;

use crate::error::{error, result};
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::applicationService::executor;
use crate::module::autoBackup::domain::model::{
    OutcomeKind, RunSummary, ScheduleRecord, TriggerKind,
};
use crate::module::autoBackup::domain::rule::{resolveEffectiveInterval, validateIntervalSecs};
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::domain::repository::repo::{backupPathUnreachableException, pathStatus};

pub(super) fn withImmediateTx<T>(
    store: &AutoBackupStore,
    body: impl FnOnce(&AutoBackupStore) -> result<T>,
) -> result<T> {
    store.beginImmediate()?;
    match body(store) {
        Ok(value) => match store.commit() {
            Ok(()) => Ok(value),
            Err(err) => {
                let _ = store.rollback();
                Err(err)
            }
        },
        Err(err) => {
            let _ = store.rollback();
            Err(err)
        }
    }
}

fn defaultSchedule(repoId: i64) -> ScheduleRecord {
    ScheduleRecord {
        repoId,
        intervalOverrideSecs: None,
        enabled: false,
        pausedBySystem: false,
        resumeSnapshotEnabled: None,
        nextRunAtMs: None,
        delayRunAtMs: None,
        delayScheduledAtMs: None,
        runningSinceMs: None,
        lastAttemptAtMs: None,
        lastSuccessAtMs: None,
        lastOutcome: None,
        lastMessage: None,
    }
}

fn ensureRepoExists(gateway: &CoreGateway, repoId: i64) -> result<()> {
    if gateway
        .listRepoIdsAndStatus()?
        .iter()
        .any(|(id, _)| *id == repoId)
    {
        Ok(())
    } else {
        Err(error::illegalArgumentOf(format!("仓库不存在: {repoId}")))
    }
}

pub fn setGlobalInterval(store: &AutoBackupStore, secs: i64, nowMs: i64) -> result<()> {
    validateIntervalSecs(secs)?;
    withImmediateTx(store, |store| {
        store.setGlobalIntervalSecs(secs, nowMs)?;
        store.rescheduleEnabledWithoutOverride(nowMs + secs * 1000)?;
        Ok(())
    })
}

pub fn setRepoInterval(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    secs: i64,
    nowMs: i64,
) -> result<()> {
    ensureRepoExists(gateway, repoId)?;
    validateIntervalSecs(secs)?;
    withImmediateTx(store, |store| {
        let mut record = store
            .getSchedule(repoId)?
            .unwrap_or_else(|| defaultSchedule(repoId));
        record.intervalOverrideSecs = Some(secs);
        record.nextRunAtMs = if record.enabled {
            Some(nowMs + secs * 1000)
        } else {
            None
        };
        store.upsertSchedule(&record)?;
        Ok(())
    })
}

pub fn clearRepoInterval(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    nowMs: i64,
) -> result<()> {
    ensureRepoExists(gateway, repoId)?;
    withImmediateTx(store, |store| {
        let Some(mut record) = store.getSchedule(repoId)? else {
            return Ok(());
        };
        let globalSecs = store.getGlobalIntervalSecs()?;
        record.intervalOverrideSecs = None;
        record.nextRunAtMs = if record.enabled {
            Some(nowMs + globalSecs * 1000)
        } else {
            None
        };
        store.updateSchedule(&record)?;
        Ok(())
    })
}

pub fn enableAutoBackup(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    nowMs: i64,
) -> result<i64> {
    ensureRepoExists(gateway, repoId)?;
    if let Some(record) = store.getSchedule(repoId)? {
        if record.enabled {
            return match record.nextRunAtMs {
                Some(nextRunAtMs) => Ok(nextRunAtMs),
                None => withImmediateTx(store, |store| {
                    let globalSecs = store.getGlobalIntervalSecs()?;
                    let mut current = store
                        .getSchedule(repoId)?
                        .unwrap_or_else(|| defaultSchedule(repoId));
                    let intervalSecs =
                        resolveEffectiveInterval(current.intervalOverrideSecs, globalSecs).secs;
                    let nextRunAtMs = nowMs + intervalSecs * 1000;
                    if current.enabled && current.nextRunAtMs.is_none() {
                        current.nextRunAtMs = Some(nextRunAtMs);
                        store.updateSchedule(&current)?;
                    }
                    Ok(current.nextRunAtMs.unwrap_or(nextRunAtMs))
                }),
            };
        }
    }

    gateway.maintainPathStatus(repoId)?;
    if gateway.getRepoPathStatus(repoId)? != Some(pathStatus::reachable) {
        applyPathStatusToSchedule(store, repoId, pathStatus::unreachable, nowMs)?;
        return Err(error::backupPathUnreachable(
            backupPathUnreachableException::new(repoId, "备份目标路径不可达，不能启用自动备份"),
        ));
    }

    withImmediateTx(store, |store| {
        let globalSecs = store.getGlobalIntervalSecs()?;
        let mut record = store
            .getSchedule(repoId)?
            .unwrap_or_else(|| defaultSchedule(repoId));
        if record.enabled {
            if let Some(nextRunAtMs) = record.nextRunAtMs {
                return Ok(nextRunAtMs);
            }
        }
        let intervalSecs = resolveEffectiveInterval(record.intervalOverrideSecs, globalSecs).secs;
        let nextRunAtMs = nowMs + intervalSecs * 1000;
        record.enabled = true;
        record.pausedBySystem = false;
        record.resumeSnapshotEnabled = None;
        record.nextRunAtMs = Some(nextRunAtMs);
        record.delayRunAtMs = None;
        record.delayScheduledAtMs = None;
        store.upsertSchedule(&record)?;
        Ok(nextRunAtMs)
    })
}

pub fn disableAutoBackup(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    _nowMs: i64,
) -> result<()> {
    ensureRepoExists(gateway, repoId)?;
    withImmediateTx(store, |store| {
        let Some(mut record) = store.getSchedule(repoId)? else {
            return Ok(());
        };
        record.enabled = false;
        record.nextRunAtMs = None;
        record.delayRunAtMs = None;
        record.delayScheduledAtMs = None;
        record.resumeSnapshotEnabled = if record.pausedBySystem {
            Some(false)
        } else {
            None
        };
        store.updateSchedule(&record)?;
        Ok(())
    })
}

pub fn ensureRegisteredRepos(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    _nowMs: i64,
) -> result<()> {
    let repos = gateway.listRepoIdsAndStatus()?;
    withImmediateTx(store, |store| {
        let existing: HashSet<i64> = store
            .listSchedules()?
            .into_iter()
            .map(|record| record.repoId)
            .collect();
        for (repoId, _) in repos {
            if !existing.contains(&repoId) {
                store.insertSchedule(&defaultSchedule(repoId))?;
            }
        }
        Ok(())
    })
}

pub fn applyPathStatusToSchedule(
    store: &AutoBackupStore,
    repoId: i64,
    corePathStatus: pathStatus,
    nowMs: i64,
) -> result<()> {
    let logMessage = withImmediateTx(store, |store| {
        let Some(mut record) = store.getSchedule(repoId)? else {
            return Ok(None);
        };
        let message = match corePathStatus {
            pathStatus::unreachable => {
                if !record.enabled {
                    return Ok(None);
                }
                record.resumeSnapshotEnabled = Some(true);
                record.enabled = false;
                record.pausedBySystem = true;
                record.nextRunAtMs = None;
                record.delayRunAtMs = None;
                record.delayScheduledAtMs = None;
                store.updateSchedule(&record)?;
                Some(format!("目标不可达，已暂停自动备份 repoId={repoId}"))
            }
            pathStatus::reachable => {
                if !record.pausedBySystem {
                    return Ok(None);
                }
                let globalSecs = store.getGlobalIntervalSecs()?;
                let intervalSecs =
                    resolveEffectiveInterval(record.intervalOverrideSecs, globalSecs).secs;
                let message = match record.resumeSnapshotEnabled {
                    Some(true) => {
                        record.enabled = true;
                        record.nextRunAtMs = Some(nowMs + intervalSecs * 1000);
                        "目标已恢复可达，已恢复自动备份"
                    }
                    _ => {
                        record.enabled = false;
                        record.nextRunAtMs = None;
                        "目标已恢复可达，自动备份保持停用"
                    }
                };
                record.pausedBySystem = false;
                record.resumeSnapshotEnabled = None;
                record.delayRunAtMs = None;
                record.delayScheduledAtMs = None;
                store.updateSchedule(&record)?;
                Some(format!("{message} repoId={repoId}"))
            }
        };
        Ok(message)
    })?;
    if let Some(message) = logMessage {
        log::info!("{message}");
    }
    Ok(())
}

pub fn runPathStatusMaintenance(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    nowMs: i64,
) -> result<()> {
    let repos = gateway.listRepoIdsAndStatus()?;
    for (repoId, _) in repos {
        gateway.maintainPathStatus(repoId)?;
        if let Some(status) = gateway.getRepoPathStatus(repoId)? {
            applyPathStatusToSchedule(store, repoId, status, nowMs)?;
        }
    }
    Ok(())
}

pub fn onRepoCreated(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    intervalOverrideSecsOpt: Option<i64>,
    autoEnabledOpt: Option<bool>,
    nowMs: i64,
) -> result<RunSummary> {
    if let Some(secs) = intervalOverrideSecsOpt {
        validateIntervalSecs(secs)?;
    }
    ensureRepoExists(gateway, repoId)?;
    withImmediateTx(store, |store| {
        let mut record = store
            .getSchedule(repoId)?
            .unwrap_or_else(|| defaultSchedule(repoId));
        record.intervalOverrideSecs = intervalOverrideSecsOpt;
        record.enabled = autoEnabledOpt.unwrap_or(true);
        record.pausedBySystem = false;
        record.resumeSnapshotEnabled = None;
        record.nextRunAtMs = None;
        record.delayRunAtMs = None;
        record.delayScheduledAtMs = None;
        record.runningSinceMs = None;
        record.lastAttemptAtMs = None;
        record.lastSuccessAtMs = None;
        record.lastOutcome = None;
        record.lastMessage = None;
        store.upsertSchedule(&record)?;
        Ok(())
    })?;

    let mut summary =
        executor::runCaptureAttempt(store, gateway, repoId, TriggerKind::Initial, nowMs, None)?;
    if summary.outcome == OutcomeKind::SkippedUnreachable {
        summary.message =
            Some("Repo 已创建，但目标路径不可达，未生成基线版本，自动备份已暂停".to_string());
    }
    Ok(summary)
}
