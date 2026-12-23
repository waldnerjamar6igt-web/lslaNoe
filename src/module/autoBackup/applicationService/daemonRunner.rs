use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::error::result;
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::applicationService::executor;
use crate::module::autoBackup::applicationService::scheduleService;
use crate::module::autoBackup::constants::{PATH_CHECK_INTERVAL_SECS, TICK_MILLIS};
use crate::module::autoBackup::Infru::sqlite::daemonLock::acquireDaemonLock;
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::Infru::system::time;

const HEARTBEAT_INTERVAL_SECS: u64 = 5;

pub fn runDaemonLoop(
    gateway: &mut CoreGateway,
    store: &AutoBackupStore,
    lockPath: &Path,
    stopFn: impl Fn() -> bool,
) -> result<()> {
    let _lock = acquireDaemonLock(lockPath)?;
    let pid = std::process::id() as i32;
    let nowMs = time::now().timestamp_millis();
    let startedAtMs = nowMs;
    scheduleService::ensureRegisteredRepos(store, gateway, nowMs)?;
    store.clearAllRunningSince()?;
    scheduleService::runPathStatusMaintenance(store, gateway, nowMs)?;
    store.upsertDaemonHeartbeat(pid, startedAtMs, nowMs)?;
    let mut lastPathCheck = Instant::now();
    let mut lastHeartbeat = Instant::now();
    log::info!("自动备份后台守护已启动 pid={pid}");

    loop {
        if stopFn() {
            break;
        }
        let tickResult = catch_unwind(AssertUnwindSafe(|| -> result<bool> {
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
                "自动备份到期执行完成 repoId={} triggerKind={} outcome={} versionId={} message={}",
                summary.repoId,
                summary.triggerKind.asStr(),
                summary.outcome.asStr(),
                summary
                    .versionId
                    .map(|versionId| versionId.to_string())
                    .unwrap_or_else(|| "无".to_string()),
                summary.message.as_deref().unwrap_or("")
            );
            Ok(true)
        }));
        match tickResult {
            Ok(Ok(true)) => continue,
            Ok(Ok(false)) => std::thread::sleep(Duration::from_millis(TICK_MILLIS)),
            Ok(Err(err)) => {
                log::error!("自动备份后台单轮执行失败: {err}");
                std::thread::sleep(Duration::from_millis(TICK_MILLIS));
            }
            Err(panic) => {
                let message = panic
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("未知 panic");
                log::error!("自动备份后台单轮发生 panic: {message}");
                std::thread::sleep(Duration::from_millis(TICK_MILLIS));
            }
        }
    }
    log::info!("自动备份后台守护已退出 pid={pid}");
    Ok(())
}
