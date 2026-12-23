use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::{error, result};
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::domain::model::{
    AutoBackupStatusItem, AutoBackupStatusReport, ScheduleRecord,
};
use crate::module::autoBackup::domain::rule::resolveEffectiveInterval;
use crate::module::autoBackup::Infru::sqlite::daemonLock::probeDaemonRunning;
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::domain::repository::repo::pathStatus;

fn validatePagination(page: i32, size: i32) -> result<()> {
    if page < 1 {
        return Err(error::illegalArgumentOf(format!(
            "页号从 1 起 , 收到 : {page}"
        )));
    }
    if size < 1 {
        return Err(error::illegalArgumentOf(format!(
            "每页条数必须为正 , 收到 : {size}"
        )));
    }
    Ok(())
}

fn buildItem(
    repoId: i64,
    pathStatus: pathStatus,
    targetPath: Option<PathBuf>,
    schedule: Option<&ScheduleRecord>,
    globalIntervalSecs: i64,
) -> AutoBackupStatusItem {
    let effective = resolveEffectiveInterval(
        schedule.and_then(|s| s.intervalOverrideSecs),
        globalIntervalSecs,
    );
    AutoBackupStatusItem {
        repoId,
        targetPath,
        pathStatus,
        enabled: schedule.is_some_and(|s| s.enabled),
        pausedBySystem: schedule.is_some_and(|s| s.pausedBySystem),
        effectiveIntervalSecs: effective.secs,
        isIntervalOverride: effective.isOverride,
        nextRunAtMs: schedule.and_then(|s| s.nextRunAtMs),
        delayRunAtMs: schedule.and_then(|s| s.delayRunAtMs),
        lastAttemptAtMs: schedule.and_then(|s| s.lastAttemptAtMs),
        lastSuccessAtMs: schedule.and_then(|s| s.lastSuccessAtMs),
        lastOutcome: schedule.and_then(|s| s.lastOutcome),
        lastMessage: schedule.and_then(|s| s.lastMessage.clone()),
    }
}

fn buildReport(
    store: &AutoBackupStore,
    lockPath: &Path,
    globalIntervalSecs: i64,
    page: i32,
    size: i32,
    total: i32,
    items: Vec<AutoBackupStatusItem>,
) -> result<AutoBackupStatusReport> {
    let (daemonRunning, daemonPid) = probeDaemonRunning(lockPath)?;
    let daemonLastBeatAtMs = store.getDaemonHeartbeat()?.map(|(_, _, beatAtMs)| beatAtMs);
    Ok(AutoBackupStatusReport {
        daemonRunning,
        daemonPid,
        daemonLastBeatAtMs,
        globalIntervalSecs,
        page,
        size,
        total,
        items,
    })
}

pub fn queryAutoBackupStatus(
    store: &AutoBackupStore,
    gateway: &CoreGateway,
    lockPath: &Path,
    page: i32,
    size: i32,
) -> result<AutoBackupStatusReport> {
    validatePagination(page, size)?;
    let repos = gateway.listReposBasic()?;
    let schedules: HashMap<i64, ScheduleRecord> = store
        .listSchedules()?
        .into_iter()
        .map(|record| (record.repoId, record))
        .collect();
    let globalIntervalSecs = store.getGlobalIntervalSecs()?;
    let total = i32::try_from(repos.len()).unwrap_or(i32::MAX);
    let offset = (i64::from(page) - 1).saturating_mul(i64::from(size));
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    let items = repos
        .into_iter()
        .skip(offset)
        .take(size as usize)
        .map(|(repoId, status, targetPath)| {
            buildItem(
                repoId,
                status,
                targetPath,
                schedules.get(&repoId),
                globalIntervalSecs,
            )
        })
        .collect();
    buildReport(
        store,
        lockPath,
        globalIntervalSecs,
        page,
        size,
        total,
        items,
    )
}

pub fn queryRepoAutoBackupStatus(
    store: &AutoBackupStore,
    gateway: &CoreGateway,
    lockPath: &Path,
    repoId: i64,
) -> result<AutoBackupStatusReport> {
    let (repoId, status, targetPath) = gateway
        .listReposBasic()?
        .into_iter()
        .find(|(id, _, _)| *id == repoId)
        .ok_or_else(|| error::illegalArgumentOf(format!("仓库不存在: {repoId}")))?;
    let schedule = store.getSchedule(repoId)?;
    let globalIntervalSecs = store.getGlobalIntervalSecs()?;
    let item = buildItem(
        repoId,
        status,
        targetPath,
        schedule.as_ref(),
        globalIntervalSecs,
    );
    buildReport(store, lockPath, globalIntervalSecs, 1, 1, 1, vec![item])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::autoBackup::domain::model::{OutcomeKind, ScheduleRecord};
    use crate::module::autoBackup::Infru::sqlite::daemonLock::acquireDaemonLock;
    use crate::module::autoBackup::Infru::sqlite::schema;
    use crate::module::Core::applicationService::commandService::generateRepo;
    use crate::module::Core::Infru::mapper::sqliteRuntime;
    use crate::module::Core::Infru::system::appPaths::{appPaths, pathProfile};
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn testFixture() -> (PathBuf, appPaths, AutoBackupStore, CoreGateway, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("lslaNoe-ab-status-{nanos}"));
        let paths = appPaths {
            profile: pathProfile::user,
            dataDir: root.join("data"),
            configDir: root.join("config"),
            stateDir: root.join("state"),
            cacheDir: root.join("cache"),
            runtimeDir: None,
            dbPath: root.join("data").join("lslaNoe.db"),
            configPath: root.join("config").join("config.toml"),
            logDir: root.join("logs"),
            logPath: root.join("logs").join("lslaNoe.log"),
            tempChunkRoot: root.join("cache").join("temp"),
        };
        let runtime = sqliteRuntime::open(&paths).unwrap();
        let store = AutoBackupStore::open(&paths.dbPath).unwrap();
        schema::initialize(store.connection()).unwrap();
        let gateway = CoreGateway::new(&runtime, paths.tempChunkRoot.clone());
        fs::create_dir_all(&paths.stateDir).unwrap();
        let lockPath = paths
            .stateDir
            .join(crate::module::autoBackup::constants::LOCK_FILE_NAME);
        (root, paths, store, gateway, lockPath)
    }

    #[test]
    fn statusQueryIsReadOnlyAndReportsDefaultsAndLock() {
        let (root, paths, store, mut gateway, lockPath) = testFixture();
        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        let repo = generateRepo(&mut gateway.command, &target).unwrap();
        let repoId = repo.getRepoId();

        let report = queryAutoBackupStatus(&store, &gateway, &lockPath, 1, 20).unwrap();
        assert_eq!(report.total, 1);
        assert_eq!(report.globalIntervalSecs, 3600);
        assert_eq!(report.daemonRunning, false);
        assert_eq!(report.daemonPid, None);
        assert_eq!(report.daemonLastBeatAtMs, None);
        assert_eq!(report.items.len(), 1);
        let item = &report.items[0];
        assert_eq!(item.repoId, repoId);
        assert_eq!(item.targetPath.as_deref(), Some(target.as_path()));
        assert_eq!(item.pathStatus, pathStatus::reachable);
        assert!(!item.enabled);
        assert!(!item.pausedBySystem);
        assert_eq!(item.effectiveIntervalSecs, 3600);
        assert!(!item.isIntervalOverride);
        assert_eq!(item.nextRunAtMs, None);
        assert_eq!(item.delayRunAtMs, None);
        assert_eq!(item.lastAttemptAtMs, None);
        assert_eq!(item.lastSuccessAtMs, None);
        assert_eq!(item.lastOutcome, None);
        assert_eq!(item.lastMessage, None);

        store
            .upsertSchedule(&ScheduleRecord {
                repoId,
                intervalOverrideSecs: Some(1200),
                enabled: true,
                pausedBySystem: true,
                resumeSnapshotEnabled: Some(true),
                nextRunAtMs: Some(99),
                delayRunAtMs: Some(100),
                delayScheduledAtMs: None,
                runningSinceMs: None,
                lastAttemptAtMs: Some(50),
                lastSuccessAtMs: Some(40),
                lastOutcome: Some(OutcomeKind::SkippedConflict),
                lastMessage: Some("conflict".to_string()),
            })
            .unwrap();
        store.upsertDaemonHeartbeat(4321, 10, 20).unwrap();
        let before = store.listSchedules().unwrap();

        {
            let _guard = acquireDaemonLock(&lockPath).unwrap();
            let report = queryRepoAutoBackupStatus(&store, &gateway, &lockPath, repoId).unwrap();
            assert_eq!(report.page, 1);
            assert_eq!(report.size, 1);
            assert_eq!(report.total, 1);
            assert_eq!(report.items.len(), 1);
            assert!(report.daemonRunning);
            assert_eq!(report.daemonPid, Some(std::process::id() as i32));
            assert_eq!(report.daemonLastBeatAtMs, Some(20));
            let item = &report.items[0];
            assert!(item.enabled);
            assert!(item.pausedBySystem);
            assert_eq!(item.effectiveIntervalSecs, 1200);
            assert!(item.isIntervalOverride);
            assert_eq!(item.nextRunAtMs, Some(99));
            assert_eq!(item.delayRunAtMs, Some(100));
            assert_eq!(item.lastOutcome, Some(OutcomeKind::SkippedConflict));
            assert_eq!(item.lastMessage.as_deref(), Some("conflict"));
        }
        assert_eq!(store.listSchedules().unwrap(), before);
        assert_eq!(
            queryAutoBackupStatus(&store, &gateway, &lockPath, 1, 20)
                .unwrap()
                .daemonRunning,
            false
        );
        assert!(queryRepoAutoBackupStatus(&store, &gateway, &lockPath, repoId + 999).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn statusQueryValidatesPaginationAndSlicesOutOfRange() {
        let (root, _paths, store, gateway, lockPath) = testFixture();
        assert!(queryAutoBackupStatus(&store, &gateway, &lockPath, 0, 20).is_err());
        assert!(queryAutoBackupStatus(&store, &gateway, &lockPath, 1, 0).is_err());
        assert!(
            queryAutoBackupStatus(&store, &gateway, &lockPath, i32::MAX, i32::MAX)
                .unwrap()
                .items
                .is_empty()
        );
        let _ = fs::remove_dir_all(&root);
    }
}
