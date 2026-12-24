use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::error::{error, result};
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::applicationService::executor;
use crate::module::autoBackup::applicationService::scheduleService;
use crate::module::autoBackup::constants::{PATH_CHECK_INTERVAL_SECS, TICK_MILLIS};
use crate::module::autoBackup::Infru::sqlite::daemonLock::{acquireDaemonLock, DaemonLockGuard};
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::time;

const HEARTBEAT_INTERVAL_SECS: u64 = 5;

struct tickPanicGuard<'a> {
    store: &'a AutoBackupStore,
    armed: bool,
}

impl Drop for tickPanicGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            if let Err(err) = self.store.clearAllRunningSince() {
                log::warn!(
                    "清理运行中标记失败: reason={}",
                    logging::safeFieldText(&err.to_string())
                );
            }
        }
    }
}

fn runDaemonTick(
    tickIndex: u64,
    store: &AutoBackupStore,
    tickBody: impl FnOnce() -> result<bool>,
) -> result<bool> {
    logging::withUseCase("autoBackupTick", &format!("tickIndex={tickIndex}"), || {
        let mut guard = tickPanicGuard { store, armed: true };
        let outcome = tickBody();
        guard.armed = false;
        outcome
    })
}

pub fn runDaemonLoop(
    gateway: &mut CoreGateway,
    store: &AutoBackupStore,
    lockPath: &Path,
    stopFn: impl Fn() -> bool,
) -> result<()> {
    let pid = std::process::id() as i32;
    let nowMs = time::now().timestamp_millis();
    let startedAtMs = nowMs;
    let _lock = logging::withUseCase(
        "autoBackupDaemonInit",
        &format!("pid={pid}"),
        || -> result<DaemonLockGuard> {
            let lock = acquireDaemonLock(lockPath)?;
            scheduleService::ensureRegisteredRepos(store, gateway, nowMs)?;
            store.clearAllRunningSince()?;
            scheduleService::runPathStatusMaintenance(store, gateway, nowMs)?;
            store.upsertDaemonHeartbeat(pid, startedAtMs, nowMs)?;
            Ok(lock)
        },
    )?;
    let mut lastPathCheck = Instant::now();
    let mut lastHeartbeat = Instant::now();
    let mut tickIndex: u64 = 0;
    log::info!("自动备份后台守护已启动 pid={pid}");

    loop {
        if stopFn() {
            break;
        }
        let tickResult = catch_unwind(AssertUnwindSafe(|| {
            runDaemonTick(tickIndex, store, || -> result<bool> {
                let nowMs = time::now().timestamp_millis();
                if lastPathCheck.elapsed() >= Duration::from_secs(PATH_CHECK_INTERVAL_SECS) {
                    scheduleService::runPathStatusMaintenance(store, gateway, nowMs)?;
                    lastPathCheck = Instant::now();
                }
                if lastHeartbeat.elapsed() >= Duration::from_secs(HEARTBEAT_INTERVAL_SECS) {
                    store.upsertDaemonHeartbeat(pid, startedAtMs, nowMs)?;
                    lastHeartbeat = Instant::now();
                }
                if stopFn() {
                    return Ok(false);
                }
                let Some(summary) = executor::executeDueOnce(store, gateway, nowMs)? else {
                    return Ok(false);
                };
                log::info!(
                    "自动备份到期执行完成 repoId={} triggerKind={} outcome={} versionId={} detail={}",
                    summary.repoId,
                    summary.triggerKind.asStr(),
                    summary.outcome.asStr(),
                    summary
                        .versionId
                        .map(|versionId| versionId.to_string())
                        .unwrap_or_else(|| "无".to_string()),
                    logging::safeFieldText(summary.message.as_deref().unwrap_or(""))
                );
                Ok(true)
            })
        }));
        tickIndex = tickIndex.wrapping_add(1);
        match tickResult {
            Ok(Ok(true)) => continue,
            Ok(Ok(false)) => std::thread::sleep(Duration::from_millis(TICK_MILLIS)),
            Ok(Err(_)) => std::thread::sleep(Duration::from_millis(TICK_MILLIS)),
            Err(_panicPayload) => {
                return Err(error::otherOf(
                    "自动备份后台单轮发生 panic，已清理状态并退出",
                ));
            }
        }
    }
    log::info!("自动备份后台守护已退出 pid={pid}");
    Ok(())
}
