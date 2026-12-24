use crate::error::{errorCode, result};
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::applicationService::scheduleService::{
    applyPathStatusToSchedule, withImmediateTx,
};
use crate::module::autoBackup::domain::model::{OutcomeKind, RunSummary, TriggerKind};
use crate::module::autoBackup::domain::rule::{
    computeCatchUpTriggerKind, computeNextRunAt, planDelayRunAt, resolveEffectiveInterval,
    shouldSkipDelayForManualBackup,
};
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::Infru::mapper::isConflictError;
use crate::module::Core::Infru::system::logging;

const UNREACHABLE_MESSAGE: &str = "目标路径不可达";
const CONFLICT_MESSAGE: &str = "存在其他写操作冲突，本次让路";
const DELAY_MERGED_MESSAGE: &str = "延迟窗口内已产生新版本，本次补备份合并取消";

struct ClaimedRun {
    repoId: i64,
    kind: TriggerKind,
    origNextRunAtMs: i64,
    origDelayScheduledAtMs: Option<i64>,
}

pub(super) enum CaptureDecision {
    Success { versionId: i64, finishedAtMs: i64 },
    Unreachable { finishedAtMs: i64 },
    Conflict { finishedAtMs: i64 },
    Failed { message: String, finishedAtMs: i64 },
}

fn clearRunningSince(store: &AutoBackupStore, repoId: i64) -> result<()> {
    withImmediateTx(store, |store| {
        store.clearRunningSince(repoId)?;
        Ok(())
    })
}

fn claimDue(store: &AutoBackupStore, nowMs: i64) -> result<Option<ClaimedRun>> {
    withImmediateTx(store, |store| {
        let Some(schedule) = store.findEarliestDueSchedule(nowMs)? else {
            return Ok(None);
        };
        let globalSecs = store.getGlobalIntervalSecs()?;
        let intervalSecs = resolveEffectiveInterval(schedule.intervalOverrideSecs, globalSecs).secs;
        let regularDue = schedule.nextRunAtMs.filter(|atMs| *atMs <= nowMs);
        let delayDue = schedule.delayRunAtMs.filter(|atMs| *atMs <= nowMs);
        let takeRegular = match (regularDue, delayDue) {
            (Some(regularAtMs), Some(delayAtMs)) => regularAtMs <= delayAtMs,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => return Ok(None),
        };
        if let Some(origNextRunAtMs) = regularDue.filter(|_| takeRegular) {
            let kind = computeCatchUpTriggerKind(origNextRunAtMs, nowMs);
            let placeholderNextRunAtMs =
                (origNextRunAtMs + intervalSecs * 1000).max(nowMs + intervalSecs * 1000);
            store.claimRegularRun(schedule.repoId, nowMs, placeholderNextRunAtMs)?;
            Ok(Some(ClaimedRun {
                repoId: schedule.repoId,
                kind,
                origNextRunAtMs,
                origDelayScheduledAtMs: schedule.delayScheduledAtMs,
            }))
        } else {
            let origDelayScheduledAtMs = schedule.delayScheduledAtMs;
            store.claimDelayRun(schedule.repoId, nowMs)?;
            Ok(Some(ClaimedRun {
                repoId: schedule.repoId,
                kind: TriggerKind::Delay,
                origNextRunAtMs: schedule.nextRunAtMs.unwrap_or(nowMs),
                origDelayScheduledAtMs,
            }))
        }
    })
}

fn truncateMessage(message: &str) -> String {
    message.chars().take(500).collect()
}

fn finishTimeMs(startedAtMs: i64) -> i64 {
    chrono::Utc::now().timestamp_millis().max(startedAtMs)
}

fn writebackDelayMerged(
    store: &AutoBackupStore,
    repoId: i64,
    finishedAtMs: i64,
) -> result<RunSummary> {
    let summary = RunSummary {
        repoId,
        triggerKind: TriggerKind::Delay,
        startedAtMs: finishedAtMs,
        finishedAtMs,
        outcome: OutcomeKind::SkippedDelayMerged,
        versionId: None,
        message: Some(DELAY_MERGED_MESSAGE.to_string()),
    };
    withImmediateTx(store, |store| {
        let Some(mut record) = store.getSchedule(repoId)? else {
            return Ok(summary);
        };
        record.delayRunAtMs = None;
        record.delayScheduledAtMs = None;
        record.runningSinceMs = None;
        record.lastAttemptAtMs = Some(finishedAtMs);
        record.lastOutcome = Some(OutcomeKind::SkippedDelayMerged);
        record.lastMessage = summary.message.clone();
        store.updateSchedule(&record)?;
        store.insertRun(&summary)?;
        Ok(summary)
    })
}

pub(super) fn writeback(
    store: &AutoBackupStore,
    repoId: i64,
    kind: TriggerKind,
    startedAtMs: i64,
    decision: CaptureDecision,
    origNextRunAtMsOpt: Option<i64>,
) -> result<RunSummary> {
    let (outcome, versionId, message, finishedAtMs) = match &decision {
        CaptureDecision::Success {
            versionId,
            finishedAtMs,
        } => (OutcomeKind::Success, Some(*versionId), None, *finishedAtMs),
        CaptureDecision::Unreachable { finishedAtMs } => (
            OutcomeKind::SkippedUnreachable,
            None,
            Some(UNREACHABLE_MESSAGE.to_string()),
            *finishedAtMs,
        ),
        CaptureDecision::Conflict { finishedAtMs } => (
            OutcomeKind::SkippedConflict,
            None,
            Some(CONFLICT_MESSAGE.to_string()),
            *finishedAtMs,
        ),
        CaptureDecision::Failed {
            message,
            finishedAtMs,
        } => (
            OutcomeKind::Failed,
            None,
            Some(message.clone()),
            *finishedAtMs,
        ),
    };
    let finishedAtMs = finishedAtMs.max(startedAtMs);
    let summary = RunSummary {
        repoId,
        triggerKind: kind,
        startedAtMs,
        finishedAtMs,
        outcome,
        versionId,
        message: message.clone(),
    };
    withImmediateTx(store, |store| {
        let Some(mut record) = store.getSchedule(repoId)? else {
            return Ok(summary);
        };
        let globalSecs = store.getGlobalIntervalSecs()?;
        let intervalSecs = resolveEffectiveInterval(record.intervalOverrideSecs, globalSecs).secs;
        let enabled = record.enabled;

        if kind == TriggerKind::Delay {
            record.delayRunAtMs = None;
            record.delayScheduledAtMs = None;
            if matches!(decision, CaptureDecision::Success { .. }) {
                record.lastSuccessAtMs = Some(finishedAtMs);
            }
        } else {
            match decision {
                CaptureDecision::Success { .. } => {
                    record.lastSuccessAtMs = Some(finishedAtMs);
                    record.nextRunAtMs = if enabled {
                        Some(computeNextRunAt(finishedAtMs, intervalSecs))
                    } else {
                        None
                    };
                    record.delayRunAtMs = None;
                    record.delayScheduledAtMs = None;
                }
                CaptureDecision::Unreachable { .. } => {
                    record.nextRunAtMs = None;
                    record.delayRunAtMs = None;
                    record.delayScheduledAtMs = None;
                }
                CaptureDecision::Conflict { .. } => {
                    if !enabled {
                        record.nextRunAtMs = None;
                        record.delayRunAtMs = None;
                        record.delayScheduledAtMs = None;
                    } else if kind == TriggerKind::Initial {
                        record.nextRunAtMs = Some(computeNextRunAt(startedAtMs, intervalSecs));
                        record.delayRunAtMs = None;
                        record.delayScheduledAtMs = None;
                    } else {
                        let regularBaseMs = match origNextRunAtMsOpt {
                            Some(atMs) if atMs > startedAtMs => atMs,
                            _ => record
                                .nextRunAtMs
                                .filter(|atMs| *atMs > startedAtMs)
                                .unwrap_or(startedAtMs + intervalSecs * 1000),
                        };
                        match planDelayRunAt(startedAtMs, regularBaseMs) {
                            Some(delayAtMs) => {
                                record.nextRunAtMs = Some(regularBaseMs);
                                record.delayRunAtMs = Some(delayAtMs);
                                record.delayScheduledAtMs = Some(startedAtMs);
                            }
                            None => {
                                record.nextRunAtMs =
                                    Some(computeNextRunAt(startedAtMs, intervalSecs));
                                record.delayRunAtMs = None;
                                record.delayScheduledAtMs = None;
                            }
                        }
                    }
                }
                CaptureDecision::Failed { .. } => {
                    record.nextRunAtMs = if enabled {
                        Some(computeNextRunAt(finishedAtMs, intervalSecs))
                    } else {
                        None
                    };
                    record.delayRunAtMs = None;
                    record.delayScheduledAtMs = None;
                }
            }
        }

        record.runningSinceMs = None;
        record.lastAttemptAtMs = Some(startedAtMs);
        record.lastOutcome = Some(outcome);
        record.lastMessage = message;
        store.updateSchedule(&record)?;
        store.insertRun(&summary)?;
        Ok(summary)
    })
}

fn runCaptureAttemptWithContext(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    kind: TriggerKind,
    startedAtMs: i64,
    delayScheduledAtMsOpt: Option<i64>,
    origNextRunAtMsOpt: Option<i64>,
) -> result<RunSummary> {
    let logSkipSummary = |summary: &RunSummary| {
        if summary.outcome == OutcomeKind::SkippedUnreachable
            || summary.outcome == OutcomeKind::SkippedConflict
        {
            let reasonText = summary.message.as_deref().unwrap_or("业务跳过");
            log::info!(
                "自动备份跳过本次执行 repoId={repoId} outcome={} reason={}",
                summary.outcome.asStr(),
                logging::safeFieldText(reasonText)
            );
        }
    };
    if kind == TriggerKind::Delay {
        if let Some(delayScheduledAtMs) = delayScheduledAtMsOpt {
            if shouldSkipDelayForManualBackup(
                gateway.latestVersionTimeMs(repoId)?,
                delayScheduledAtMs,
            ) {
                log::info!(
                    "延迟自动备份已被手动备份合并 repoId={repoId} delayScheduledAtMs={delayScheduledAtMs}"
                );
                return writebackDelayMerged(store, repoId, startedAtMs);
            }
        }
    }

    let pathStatusOpt = match gateway.maintainPathStatus(repoId) {
        Ok(_) => match gateway.getRepoPathStatus(repoId) {
            Ok(status) => status,
            Err(err) => {
                if let Err(clearErr) = clearRunningSince(store, repoId) {
                    log::warn!(
                        "清理运行中标记失败: repoId={repoId}, reason={}",
                        logging::safeFieldText(&clearErr.to_string())
                    );
                }
                return Err(err);
            }
        },
        Err(err) if err.code() == errorCode::backupPathUnreachable => Some(pathStatus::unreachable),
        Err(err) if isConflictError(&err) => {
            let summary = writeback(
                store,
                repoId,
                kind,
                startedAtMs,
                CaptureDecision::Conflict {
                    finishedAtMs: finishTimeMs(startedAtMs),
                },
                origNextRunAtMsOpt,
            )?;
            logSkipSummary(&summary);
            return Ok(summary);
        }
        Err(err) => {
            if let Err(clearErr) = clearRunningSince(store, repoId) {
                log::warn!(
                    "清理运行中标记失败: repoId={repoId}, reason={}",
                    logging::safeFieldText(&clearErr.to_string())
                );
            }
            return Err(err);
        }
    };

    let decision = if pathStatusOpt == Some(pathStatus::unreachable) {
        CaptureDecision::Unreachable {
            finishedAtMs: startedAtMs,
        }
    } else if store.probeWriteConflict()? {
        CaptureDecision::Conflict {
            finishedAtMs: startedAtMs,
        }
    } else {
        match gateway.backUpRepo(repoId) {
            Ok(versionId) => CaptureDecision::Success {
                versionId,
                finishedAtMs: finishTimeMs(startedAtMs),
            },
            Err(err) if err.code() == errorCode::backupPathUnreachable => {
                if let Err(refreshErr) = gateway.maintainPathStatus(repoId) {
                    if !isConflictError(&refreshErr) {
                        log::warn!(
                            "路径状态刷新失败: repoId={}, reason={}",
                            repoId,
                            logging::safeFieldText(&refreshErr.to_string())
                        );
                    }
                }
                CaptureDecision::Unreachable {
                    finishedAtMs: finishTimeMs(startedAtMs),
                }
            }
            Err(err) if isConflictError(&err) => CaptureDecision::Conflict {
                finishedAtMs: finishTimeMs(startedAtMs),
            },
            Err(err) => CaptureDecision::Failed {
                message: truncateMessage(&err.to_string()),
                finishedAtMs: finishTimeMs(startedAtMs),
            },
        }
    };

    let summary = writeback(
        store,
        repoId,
        kind,
        startedAtMs,
        decision,
        origNextRunAtMsOpt,
    )?;
    if summary.outcome == OutcomeKind::SkippedUnreachable {
        applyPathStatusToSchedule(store, repoId, pathStatus::unreachable, summary.finishedAtMs)?;
    }
    logSkipSummary(&summary);
    Ok(summary)
}

pub fn runCaptureAttempt(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    repoId: i64,
    kind: TriggerKind,
    startedAtMs: i64,
    delayScheduledAtMsOpt: Option<i64>,
) -> result<RunSummary> {
    runCaptureAttemptWithContext(
        store,
        gateway,
        repoId,
        kind,
        startedAtMs,
        delayScheduledAtMsOpt,
        None,
    )
}

pub fn executeDueOnce(
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    nowMs: i64,
) -> result<Option<RunSummary>> {
    if store.findEarliestDueSchedule(nowMs)?.is_none() {
        return Ok(None);
    }
    if store.probeWriteConflict()? {
        return Ok(None);
    }
    let claimed = match claimDue(store, nowMs) {
        Ok(Some(claimed)) => claimed,
        Ok(None) => return Ok(None),
        Err(err) if isConflictError(&err) => return Ok(None),
        Err(err) => return Err(err),
    };
    let outcome: result<Option<RunSummary>> = (|| {
        let current = store.getSchedule(claimed.repoId)?;
        if !current.as_ref().is_some_and(|record| record.enabled) {
            clearRunningSince(store, claimed.repoId)?;
            return Ok(None);
        }
        let summary = runCaptureAttemptWithContext(
            store,
            &mut *gateway,
            claimed.repoId,
            claimed.kind,
            nowMs,
            claimed.origDelayScheduledAtMs,
            Some(claimed.origNextRunAtMs),
        )?;
        Ok(Some(summary))
    })();
    match outcome {
        Ok(value) => Ok(value),
        Err(err) => {
            if let Err(clearErr) = clearRunningSince(store, claimed.repoId) {
                log::warn!(
                    "清理运行中标记失败: repoId={}, reason={}",
                    claimed.repoId,
                    logging::safeFieldText(&clearErr.to_string())
                );
            }
            Err(err)
        }
    }
}
