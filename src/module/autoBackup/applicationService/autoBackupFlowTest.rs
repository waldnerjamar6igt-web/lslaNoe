use std::cell::Cell;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::error::error;
use crate::error::errorTag;
use crate::module::autoBackup::api::autoCli::{self, AutoCommand};
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::applicationService::daemonRunner;
use crate::module::autoBackup::applicationService::executor::{self, CaptureDecision};
use crate::module::autoBackup::applicationService::scheduleService::{
    clearRepoInterval, disableAutoBackup, enableAutoBackup, ensureRegisteredRepos,
    runPathStatusMaintenance, setGlobalInterval, setRepoInterval,
};
use crate::module::autoBackup::applicationService::statusQuery::{
    queryAutoBackupStatus, queryRepoAutoBackupStatus,
};
use crate::module::autoBackup::constants::{DEFAULT_DELAY_SECS, DEFAULT_GLOBAL_INTERVAL_SECS};
use crate::module::autoBackup::domain::model::{
    OutcomeKind, RunSummary, ScheduleRecord, TriggerKind,
};
use crate::module::autoBackup::domain::rule::validateIntervalSecs;
use crate::module::autoBackup::Infru::sqlite::daemonLock::{
    acquireDaemonLock, resolveDaemonLockPath,
};
use crate::module::autoBackup::Infru::sqlite::schema;
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::applicationService::commandService::generateRepo;
use crate::module::Core::applicationService::queryService;
use crate::module::Core::Infru::mapper::{isConflictError, mapSqliteError, sqliteRuntime};
use crate::module::Core::Infru::system::appPaths::{appPaths, pathProfile};
use crate::module::Core::Infru::system::logging;

static FIXTURE_SEQ: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    paths: appPaths,
    store: AutoBackupStore,
    gateway: CoreGateway,
    lockPath: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = FIXTURE_SEQ.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "lslaNoe-ab-flow-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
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
        fs::create_dir_all(&paths.tempChunkRoot).unwrap();
        let runtime = sqliteRuntime::open(&paths).unwrap();
        let store = AutoBackupStore::open(&paths.dbPath).unwrap();
        schema::initialize(store.connection()).unwrap();
        let gateway = CoreGateway::new(&runtime, paths.tempChunkRoot.clone());
        let lockPath = resolveDaemonLockPath(&paths).unwrap();
        Self {
            root,
            paths,
            store,
            gateway,
            lockPath,
        }
    }

    fn nowMs() -> i64 {
        Utc::now().timestamp_millis()
    }

    fn targetPath(&self, name: &str) -> PathBuf {
        self.root.join(format!("src_{name}"))
    }

    fn createTarget(&self, name: &str) {
        let target = self.targetPath(name);
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("a.txt"), b"hello").unwrap();
    }

    fn createRepo(&mut self, name: &str) -> i64 {
        self.createTarget(name);
        let target = self.targetPath(name);
        generateRepo(&mut self.gateway.command, &target).unwrap()
    }

    fn versionCount(&self, repoId: i64) -> i64 {
        queryService::getRepo(&self.gateway.queryMapper, repoId)
            .unwrap()
            .versionCount as i64
    }

    fn schedule(&self, repoId: i64) -> ScheduleRecord {
        self.store.getSchedule(repoId).unwrap().unwrap()
    }

    fn runs(&self, repoId: i64) -> Vec<RunSummary> {
        self.store.listRunsByRepo(repoId).unwrap()
    }

    fn patchSchedule(
        &self,
        repoId: i64,
        nextRunAtMs: Option<i64>,
        delayRunAtMs: Option<i64>,
        delayScheduledAtMs: Option<i64>,
        runningSinceMs: Option<i64>,
    ) {
        self.store
            .connection()
            .execute(
                "UPDATE ab_schedule SET next_run_at_ms = ?1, delay_run_at_ms = ?2,
                 delay_scheduled_at_ms = ?3, running_since_ms = ?4 WHERE repo_id = ?5",
                params![
                    nextRunAtMs,
                    delayRunAtMs,
                    delayScheduledAtMs,
                    runningSinceMs,
                    repoId
                ],
            )
            .unwrap();
    }
}

#[test]
fn intervalValidationAndOverridePriority() {
    for secs in [-1, 0, 1199, 2_592_001] {
        assert!(validateIntervalSecs(secs).is_err());
    }
    for secs in [1200, 3600, 2_592_000] {
        assert!(validateIntervalSecs(secs).is_ok());
    }

    let mut fx = Fixture::new();
    let r1 = fx.createRepo("one");
    let r2 = fx.createRepo("two");
    let r3 = fx.createRepo("three");
    ensureRegisteredRepos(&fx.store, &mut fx.gateway, 0).unwrap();

    let now = Fixture::nowMs();
    let next1 = enableAutoBackup(&fx.store, &mut fx.gateway, r1, now).unwrap();
    assert_eq!(next1, now + DEFAULT_GLOBAL_INTERVAL_SECS * 1000);
    let next2 = enableAutoBackup(&fx.store, &mut fx.gateway, r2, now).unwrap();
    assert_eq!(next2, next1);

    let t2 = now + 1000;
    setRepoInterval(&fx.store, &mut fx.gateway, r2, 1200, t2).unwrap();
    assert_eq!(fx.schedule(r2).intervalOverrideSecs, Some(1200));
    assert_eq!(fx.schedule(r2).nextRunAtMs, Some(t2 + 1200 * 1000));

    let t3 = t2 + 1000;
    setGlobalInterval(&fx.store, 1800, t3).unwrap();
    assert_eq!(fx.store.getGlobalIntervalSecs().unwrap(), 1800);
    assert_eq!(fx.schedule(r1).nextRunAtMs, Some(t3 + 1800 * 1000));
    assert_eq!(fx.schedule(r2).nextRunAtMs, Some(t2 + 1200 * 1000));

    let t4 = t3 + 1000;
    setRepoInterval(&fx.store, &mut fx.gateway, r3, 1200, t4).unwrap();
    assert_eq!(fx.schedule(r3).intervalOverrideSecs, Some(1200));
    assert!(!fx.schedule(r3).enabled);
    assert_eq!(fx.schedule(r3).nextRunAtMs, None);

    let t5 = t4 + 1000;
    clearRepoInterval(&fx.store, &mut fx.gateway, r2, t5).unwrap();
    assert_eq!(fx.schedule(r2).intervalOverrideSecs, None);
    assert_eq!(fx.schedule(r2).nextRunAtMs, Some(t5 + 1800 * 1000));
}

#[test]
fn enableDisableAndUnreachableConstraint() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    ensureRegisteredRepos(&fx.store, &mut fx.gateway, 0).unwrap();
    fs::remove_dir_all(fx.targetPath("one")).unwrap();

    let now = Fixture::nowMs();
    let err = enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap_err();
    assert!(matches!(err, error::backupPathUnreachable(_)));
    assert!(!fx.schedule(repoId).enabled);
    disableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    assert!(!fx.schedule(repoId).enabled);
    assert_eq!(fx.schedule(repoId).nextRunAtMs, None);

    fx.createTarget("one");
    let t2 = Fixture::nowMs();
    let next = enableAutoBackup(&fx.store, &mut fx.gateway, repoId, t2).unwrap();
    assert_eq!(next, t2 + DEFAULT_GLOBAL_INTERVAL_SECS * 1000);
    assert!(fx.schedule(repoId).enabled);
    let t3 = t2 + 5000;
    assert_eq!(
        enableAutoBackup(&fx.store, &mut fx.gateway, repoId, t3).unwrap(),
        next
    );

    fs::remove_dir_all(fx.targetPath("one")).unwrap();
    disableAutoBackup(&fx.store, &mut fx.gateway, repoId, t3).unwrap();
    assert!(!fx.schedule(repoId).enabled);
    assert_eq!(fx.schedule(repoId).nextRunAtMs, None);
}

#[test]
fn unreachableSnapshotAndManualDisablePreventAutoResume() {
    let mut fx = Fixture::new();
    let r1 = fx.createRepo("one");
    let r2 = fx.createRepo("two");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, r1, now).unwrap();
    enableAutoBackup(&fx.store, &mut fx.gateway, r2, now).unwrap();

    fs::remove_dir_all(fx.targetPath("one")).unwrap();
    fs::remove_dir_all(fx.targetPath("two")).unwrap();
    let t2 = now + 1000;
    runPathStatusMaintenance(&fx.store, &mut fx.gateway, t2).unwrap();
    for repoId in [r1, r2] {
        let record = fx.schedule(repoId);
        assert!(!record.enabled);
        assert!(record.pausedBySystem);
        assert_eq!(record.resumeSnapshotEnabled, Some(true));
        assert_eq!(record.nextRunAtMs, None);
    }

    disableAutoBackup(&fx.store, &mut fx.gateway, r1, now + 2000).unwrap();
    assert_eq!(fx.schedule(r1).resumeSnapshotEnabled, Some(false));

    let t3 = now + 3000;
    fx.createTarget("one");
    fx.createTarget("two");
    runPathStatusMaintenance(&fx.store, &mut fx.gateway, t3).unwrap();

    let s1 = fx.schedule(r1);
    assert!(!s1.enabled);
    assert!(!s1.pausedBySystem);
    assert_eq!(s1.resumeSnapshotEnabled, None);
    assert_eq!(s1.nextRunAtMs, None);

    let s2 = fx.schedule(r2);
    assert!(s2.enabled);
    assert!(!s2.pausedBySystem);
    assert_eq!(s2.resumeSnapshotEnabled, None);
    assert_eq!(
        s2.nextRunAtMs,
        Some(t3 + DEFAULT_GLOBAL_INTERVAL_SECS * 1000)
    );
    assert_eq!(
        fx.gateway.getRepoPathStatus(r2).unwrap(),
        Some(crate::module::Core::domain::repository::repo::pathStatus::reachable)
    );
}

#[test]
fn dueTriggerProducesVersionWithoutContentChange() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    fx.patchSchedule(repoId, Some(now - 1000), None, None, None);

    let first = executor::executeDueOnce(&fx.store, &mut fx.gateway, now)
        .unwrap()
        .unwrap();
    assert_eq!(first.triggerKind, TriggerKind::Regular);
    assert_eq!(first.outcome, OutcomeKind::Success);
    assert!(first.versionId.is_some());
    assert_eq!(fx.versionCount(repoId), 1);
    assert!(fx.schedule(repoId).nextRunAtMs.unwrap() > now);
    assert_eq!(fx.runs(repoId)[0].versionId, first.versionId);

    let secondNow = Fixture::nowMs();
    fx.patchSchedule(repoId, Some(secondNow - 1000), None, None, None);
    let second = executor::executeDueOnce(&fx.store, &mut fx.gateway, secondNow)
        .unwrap()
        .unwrap();
    assert_eq!(second.outcome, OutcomeKind::Success);
    assert_ne!(second.versionId, first.versionId);
    assert_eq!(fx.versionCount(repoId), 2);
    assert!(fx.schedule(repoId).nextRunAtMs.unwrap() > secondNow);
    assert_eq!(fx.runs(repoId).len(), 2);
}

#[test]
fn missedCyclesCatchUpOnceAndCrashPlaceholderDoesNotRepeat() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    let intervalMs = DEFAULT_GLOBAL_INTERVAL_SECS * 1000;
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    fx.patchSchedule(repoId, Some(now - 10 * intervalMs), None, None, None);

    let first = executor::executeDueOnce(&fx.store, &mut fx.gateway, now)
        .unwrap()
        .unwrap();
    assert_eq!(first.triggerKind, TriggerKind::CatchUp);
    assert_eq!(first.outcome, OutcomeKind::Success);
    assert_eq!(fx.versionCount(repoId), 1);
    let scheduledAfter = fx.schedule(repoId).nextRunAtMs.unwrap();
    assert!(scheduledAfter > now);
    assert_eq!(
        executor::executeDueOnce(&fx.store, &mut fx.gateway, now).unwrap(),
        None
    );
    assert_eq!(fx.versionCount(repoId), 1);

    fx.patchSchedule(repoId, Some(scheduledAfter), None, None, Some(now));
    fx.store.clearAllRunningSince().unwrap();
    assert_eq!(
        executor::executeDueOnce(&fx.store, &mut fx.gateway, now + 1000).unwrap(),
        None
    );
    assert_eq!(fx.versionCount(repoId), 1);
    assert_eq!(
        executor::executeDueOnce(&fx.store, &mut fx.gateway, scheduledAfter - 1).unwrap(),
        None
    );
}

#[test]
fn writeConflictProbeAndDelayOnceWithoutDisturbingRegular() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    let regularAtMs = enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    assert_eq!(fx.versionCount(repoId), 0);

    let external = Connection::open(&fx.paths.dbPath).unwrap();
    external.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(fx.store.probeWriteConflict().unwrap());
    let conflictDecision = CaptureDecision::Conflict { finishedAtMs: now };
    external.execute_batch("ROLLBACK").unwrap();
    assert!(!fx.store.probeWriteConflict().unwrap());

    let summary = executor::writeback(
        &fx.store,
        repoId,
        TriggerKind::Regular,
        now,
        conflictDecision,
        Some(regularAtMs),
    )
    .unwrap();
    assert_eq!(summary.outcome, OutcomeKind::SkippedConflict);
    assert_eq!(fx.versionCount(repoId), 0);
    let record = fx.schedule(repoId);
    assert_eq!(record.nextRunAtMs, Some(regularAtMs));
    assert_eq!(record.delayScheduledAtMs, Some(now));
    let expectedDelay = now + DEFAULT_DELAY_SECS * 1000;
    assert!(record.delayRunAtMs.unwrap() >= expectedDelay);
    assert!(record.delayRunAtMs.unwrap() <= expectedDelay + 5000);
    assert_eq!(record.lastOutcome, Some(OutcomeKind::SkippedConflict));

    let now2 = Fixture::nowMs();
    fx.patchSchedule(
        repoId,
        Some(regularAtMs),
        Some(now2 - 1000),
        Some(now),
        None,
    );
    let second = executor::writeback(
        &fx.store,
        repoId,
        TriggerKind::Delay,
        now2,
        CaptureDecision::Conflict { finishedAtMs: now2 },
        Some(regularAtMs),
    )
    .unwrap();
    assert_eq!(second.outcome, OutcomeKind::SkippedConflict);
    assert_eq!(fx.versionCount(repoId), 0);
    let record = fx.schedule(repoId);
    assert_eq!(record.delayRunAtMs, None);
    assert_eq!(record.delayScheduledAtMs, None);
    assert_eq!(record.nextRunAtMs, Some(regularAtMs));
    assert_eq!(fx.runs(repoId).len(), 2);

    let now3 = Fixture::nowMs();
    fx.patchSchedule(
        repoId,
        Some(regularAtMs),
        Some(now3 - 1000),
        Some(now3 - 10_000),
        None,
    );
    let third = executor::executeDueOnce(&fx.store, &mut fx.gateway, now3)
        .unwrap()
        .unwrap();
    assert_eq!(third.triggerKind, TriggerKind::Delay);
    assert_eq!(third.outcome, OutcomeKind::Success);
    assert!(third.versionId.is_some());
    assert_eq!(fx.versionCount(repoId), 1);
    assert_eq!(fx.schedule(repoId).nextRunAtMs, Some(regularAtMs));
    assert_eq!(fx.schedule(repoId).delayRunAtMs, None);
    assert_eq!(fx.schedule(repoId).lastOutcome, Some(OutcomeKind::Success));
}

#[test]
fn delayMergedWhenManualBackupOccursInWindow() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    let regularAtMs = enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    let delayScheduledAtMs = now - 10_000;
    fx.patchSchedule(
        repoId,
        Some(regularAtMs),
        Some(now + DEFAULT_DELAY_SECS * 1000),
        Some(delayScheduledAtMs),
        None,
    );

    let manualVersion = fx.gateway.backUpRepo(repoId).unwrap();
    assert!(manualVersion > 0);
    assert_eq!(fx.versionCount(repoId), 1);
    assert!(fx.gateway.latestVersionTimeMs(repoId).unwrap().unwrap() > delayScheduledAtMs);

    let dueMs = Fixture::nowMs();
    fx.patchSchedule(
        repoId,
        Some(regularAtMs),
        Some(dueMs - 1000),
        Some(delayScheduledAtMs),
        None,
    );
    let summary = executor::executeDueOnce(&fx.store, &mut fx.gateway, dueMs)
        .unwrap()
        .unwrap();
    assert_eq!(summary.triggerKind, TriggerKind::Delay);
    assert_eq!(summary.outcome, OutcomeKind::SkippedDelayMerged);
    assert_eq!(summary.versionId, None);
    assert_eq!(fx.versionCount(repoId), 1);
    assert_eq!(fx.schedule(repoId).nextRunAtMs, Some(regularAtMs));
    assert_eq!(fx.schedule(repoId).delayRunAtMs, None);
    assert_eq!(
        fx.schedule(repoId).lastOutcome,
        Some(OutcomeKind::SkippedDelayMerged)
    );
    let runs = fx.runs(repoId);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].triggerKind, TriggerKind::Delay);
    assert_eq!(runs[0].outcome, OutcomeKind::SkippedDelayMerged);
}

#[test]
fn disableDuringRunningDoesNotReviveSchedule() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    let regularAtMs = enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    fx.patchSchedule(
        repoId,
        Some(regularAtMs),
        Some(now + DEFAULT_DELAY_SECS * 1000),
        Some(now),
        Some(now - 1000),
    );

    disableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    let disabled = fx.schedule(repoId);
    assert!(!disabled.enabled);
    assert_eq!(disabled.nextRunAtMs, None);
    assert_eq!(disabled.delayRunAtMs, None);
    assert_eq!(disabled.delayScheduledAtMs, None);
    assert!(disabled.runningSinceMs.is_some());

    let versionId = fx.gateway.backUpRepo(repoId).unwrap();
    let finishedAtMs = Fixture::nowMs();
    let summary = executor::writeback(
        &fx.store,
        repoId,
        TriggerKind::Regular,
        now,
        CaptureDecision::Success {
            versionId,
            finishedAtMs,
        },
        Some(regularAtMs),
    )
    .unwrap();
    assert_eq!(summary.outcome, OutcomeKind::Success);
    assert_eq!(summary.versionId, Some(versionId));
    let after = fx.schedule(repoId);
    assert!(!after.enabled);
    assert_eq!(after.nextRunAtMs, None);
    assert_eq!(after.delayRunAtMs, None);
    assert_eq!(after.runningSinceMs, None);
    assert_eq!(after.lastOutcome, Some(OutcomeKind::Success));
    assert_eq!(after.lastSuccessAtMs, Some(finishedAtMs));
    assert_eq!(fx.versionCount(repoId), 1);
    let runs = fx.runs(repoId);
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].versionId, Some(versionId));
    assert_eq!(
        executor::executeDueOnce(
            &fx.store,
            &mut fx.gateway,
            Fixture::nowMs() + 2 * DEFAULT_GLOBAL_INTERVAL_SECS * 1000
        )
        .unwrap(),
        None
    );
}

#[test]
fn legacyReposRegisterDisabledByDefault() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    assert!(fx.store.getSchedule(repoId).unwrap().is_none());

    let now = Fixture::nowMs();
    ensureRegisteredRepos(&fx.store, &mut fx.gateway, now).unwrap();
    let record = fx.schedule(repoId);
    assert!(!record.enabled);
    assert_eq!(record.nextRunAtMs, None);
    assert_eq!(
        executor::executeDueOnce(
            &fx.store,
            &mut fx.gateway,
            now + DEFAULT_GLOBAL_INTERVAL_SECS * 1000
        )
        .unwrap(),
        None
    );
    assert_eq!(fx.versionCount(repoId), 0);
}

#[test]
fn statusQueryIsReadOnlyAndDetectsDaemonLock() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    setRepoInterval(&fx.store, &mut fx.gateway, repoId, 1200, now + 1000).unwrap();
    let before = fx.store.listSchedules().unwrap();

    let report = queryAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, 1, 20).unwrap();
    assert!(!report.daemonRunning);
    assert_eq!(report.daemonPid, None);
    assert_eq!(report.globalIntervalSecs, DEFAULT_GLOBAL_INTERVAL_SECS);
    assert_eq!(report.total, 1);
    assert_eq!(report.items[0].repoId, repoId);
    assert!(report.items[0].isIntervalOverride);
    assert_eq!(report.items[0].nextRunAtMs, Some(now + 1000 + 1200 * 1000));
    let single = queryRepoAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, repoId).unwrap();
    assert_eq!(single.items[0].repoId, repoId);
    assert!(!single.daemonRunning);
    assert_eq!(fx.store.listSchedules().unwrap(), before);

    {
        let _guard = acquireDaemonLock(&fx.lockPath).unwrap();
        let report = queryAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, 1, 20).unwrap();
        assert!(report.daemonRunning);
        assert_eq!(report.daemonPid, Some(std::process::id() as i32));
        let single =
            queryRepoAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, repoId).unwrap();
        assert!(single.daemonRunning);
        assert_eq!(single.daemonPid, Some(std::process::id() as i32));
        assert!(acquireDaemonLock(&fx.lockPath).is_err());
    }
    assert_eq!(
        queryAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, 1, 20)
            .unwrap()
            .daemonRunning,
        false
    );
    assert!(queryAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, 0, 20).is_err());
    assert!(queryAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, 1, 0).is_err());
    assert!(matches!(
        queryRepoAutoBackupStatus(&fx.store, &fx.gateway, &fx.lockPath, repoId + 999),
        Err(error::illegalArgument(_))
    ));
    assert_eq!(fx.store.listSchedules().unwrap(), before);
    assert_eq!(fx.store.getDaemonHeartbeat().unwrap(), None);
}

#[test]
fn conflictWritebackAfterClaimSchedulesDelayAgainstFutureRegularRun() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    let placeholderNextRunAtMs = now + DEFAULT_GLOBAL_INTERVAL_SECS * 1000;
    fx.patchSchedule(repoId, Some(placeholderNextRunAtMs), None, None, Some(now));
    let summary = executor::writeback(
        &fx.store,
        repoId,
        TriggerKind::Regular,
        now,
        CaptureDecision::Conflict { finishedAtMs: now },
        Some(now - 10_000),
    )
    .unwrap();
    assert_eq!(summary.outcome, OutcomeKind::SkippedConflict);
    let record = fx.schedule(repoId);
    assert_eq!(record.nextRunAtMs, Some(placeholderNextRunAtMs));
    assert_eq!(record.delayRunAtMs, Some(now + DEFAULT_DELAY_SECS * 1000));
    assert_eq!(record.delayScheduledAtMs, Some(now));
    assert_eq!(record.runningSinceMs, None);
}

#[test]
fn externalWriteLockDefersDueRunWithoutBlockingOrError() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    let dueAtMs = now - 1000;
    fx.patchSchedule(repoId, Some(dueAtMs), None, None, None);

    let external = Connection::open(&fx.paths.dbPath).unwrap();
    external.execute_batch("BEGIN IMMEDIATE").unwrap();
    let started = std::time::Instant::now();
    assert_eq!(
        executor::executeDueOnce(&fx.store, &mut fx.gateway, now).unwrap(),
        None
    );
    assert!(started.elapsed().as_millis() < 1500);
    assert_eq!(fx.versionCount(repoId), 0);
    assert_eq!(fx.schedule(repoId).nextRunAtMs, Some(dueAtMs));
    external.execute_batch("ROLLBACK").unwrap();

    let summary = executor::executeDueOnce(&fx.store, &mut fx.gateway, now)
        .unwrap()
        .unwrap();
    assert_eq!(summary.outcome, OutcomeKind::Success);
    assert_eq!(fx.versionCount(repoId), 1);
    assert_eq!(fx.schedule(repoId).lastOutcome, Some(OutcomeKind::Success));
}

#[test]
fn autoCliStatusIsReadOnlyAndWriteCommandsRegisterSchedule() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("one");
    let lockPath = fx.lockPath.clone();
    assert!(fx.store.getSchedule(repoId).unwrap().is_none());

    let statusLines = autoCli::runAutoCommand(
        AutoCommand::Status {
            repoId: None,
            page: 1,
            size: 20,
        },
        &fx.store,
        &mut fx.gateway,
        &lockPath,
    )
    .unwrap();
    assert!(statusLines.join("\n").contains(&format!("repoId={repoId}")));
    assert!(fx.store.getSchedule(repoId).unwrap().is_none());

    let err = autoCli::runAutoCommand(
        AutoCommand::SetGlobalInterval { minutes: i64::MAX },
        &fx.store,
        &mut fx.gateway,
        &lockPath,
    )
    .unwrap_err();
    assert!(matches!(err, error::illegalArgument(_)));
    assert!(fx.store.getSchedule(repoId).unwrap().is_none());
    let err = autoCli::runAutoCommand(
        AutoCommand::Status {
            repoId: Some(repoId),
            page: 2,
            size: 20,
        },
        &fx.store,
        &mut fx.gateway,
        &lockPath,
    )
    .unwrap_err();
    assert!(matches!(err, error::illegalArgument(_)));
    assert!(fx.store.getSchedule(repoId).unwrap().is_none());

    let enabledLines = autoCli::runAutoCommand(
        AutoCommand::Enable { repoId },
        &fx.store,
        &mut fx.gateway,
        &lockPath,
    )
    .unwrap();
    assert!(enabledLines.join("\n").contains("自动备份已启用"));
    assert!(fx.schedule(repoId).enabled);
}

fn testLogPath() -> PathBuf {
    std::env::temp_dir()
        .join("lslaNoe-test-logs")
        .join(std::process::id().to_string())
        .join("test.log")
}

fn currentLogOffset() -> u64 {
    fs::metadata(testLogPath())
        .map(|meta| meta.len())
        .unwrap_or(0)
}

fn logSliceAfter(offset: u64) -> String {
    let content = fs::read_to_string(testLogPath()).expect("read test log");
    let start = (offset as usize).min(content.len());
    String::from_utf8_lossy(&content.as_bytes()[start..])
        .lines()
        .filter(|line| line.starts_with('{') && line.ends_with('}'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn logSliceForCurrentTest(offset: u64) -> String {
    let current = std::thread::current();
    let threadName = current.name().unwrap_or_default();
    let needle = format!("\"thread\":\"{threadName}\"");
    logSliceAfter(offset)
        .lines()
        .filter(|line| line.contains(&needle))
        .collect::<Vec<_>>()
        .join("\n")
}

fn jsonText(line: &str, key: &str) -> String {
    let prefix = format!("\"{key}\":");
    let start = line
        .find(&prefix)
        .unwrap_or_else(|| panic!("missing {key}"))
        + prefix.len();
    let rest = &line[start..];
    if !rest.starts_with('"') {
        return rest
            .split([',', '}'])
            .next()
            .unwrap_or_default()
            .to_string();
    }
    let mut output = String::new();
    let mut chars = rest[1..].chars();
    while let Some(character) = chars.next() {
        if character == '"' {
            break;
        }
        if character == '\\' {
            if let Some(escaped) = chars.next() {
                output.push(match escaped {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                });
            }
        } else {
            output.push(character);
        }
    }
    output
}

#[test]
fn 类型化冲突识别不误判用户文本() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dbPath = std::env::temp_dir().join(format!(
        "lslaNoe-ab-conflict-classify-{}-{nanos}",
        std::process::id()
    ));
    let conn1 = Connection::open(&dbPath).unwrap();
    conn1.execute_batch("PRAGMA busy_timeout=50").unwrap();
    conn1.execute_batch("BEGIN IMMEDIATE").unwrap();
    let conn2 = Connection::open(&dbPath).unwrap();
    conn2.busy_timeout(Duration::from_millis(50)).unwrap();
    let sqliteErr = conn2.execute_batch("BEGIN IMMEDIATE").unwrap_err();
    let err = mapSqliteError("开启写事务失败", sqliteErr);
    assert!(isConflictError(&err));
    assert!(err.hasTag(errorTag::databaseBusy));
    assert!(err
        .chain()
        .any(|cause| cause.downcast_ref::<rusqlite::Error>().is_some()));
    conn1.execute_batch("ROLLBACK").unwrap();
    drop(conn2);
    drop(conn1);
    let _ = fs::remove_file(&dbPath);

    let userArg = error::illegalArgumentOf("路径 /tmp/busy-dir/locked-file 不合法");
    let userIo = error::io(std::io::Error::other("user busy resource locked"));
    assert!(!isConflictError(&userArg));
    assert!(!isConflictError(&userIo));
}

#[test]
fn 外部写锁让路无ERROR且记为冲突跳过() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("c");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    logging::initialize();
    let offset = currentLogOffset();

    let dbPath = fx.paths.dbPath.clone();
    let (txReady, rxReady) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || -> Result<(), rusqlite::Error> {
        let conn = Connection::open(dbPath)?;
        conn.execute_batch("BEGIN IMMEDIATE")?;
        txReady.send(()).ok();
        std::thread::sleep(Duration::from_millis(5800));
        conn.execute_batch("ROLLBACK")?;
        Ok(())
    });
    rxReady.recv().unwrap();

    let summaryResult = executor::runCaptureAttempt(
        &fx.store,
        &mut fx.gateway,
        repoId,
        TriggerKind::Regular,
        now,
        None,
    );
    handle.join().unwrap().unwrap();

    let summary = summaryResult.unwrap();
    assert_eq!(summary.outcome, OutcomeKind::SkippedConflict);
    let content = logSliceForCurrentTest(offset);
    let errorCount = content
        .lines()
        .filter(|line| line.contains("\"level\":\"ERROR\""))
        .count();
    assert_eq!(errorCount, 0, "日志增量: {content}");
    let deferredCount = content
        .lines()
        .filter(|line| line.contains("\"level\":\"WARN\"") && line.contains("\"message\":\"让路\""))
        .count();
    assert!(deferredCount >= 1, "日志增量: {content}");
    assert!(!fx.store.probeWriteConflict().unwrap());

    let again = executor::runCaptureAttempt(
        &fx.store,
        &mut fx.gateway,
        repoId,
        TriggerKind::Regular,
        Fixture::nowMs(),
        None,
    )
    .unwrap();
    assert_eq!(again.outcome, OutcomeKind::Success);
    assert!(again.versionId.is_some());
    assert!(fx.versionCount(repoId) >= 1);
}

#[test]
fn 真实源文件失败记为失败且仅一条根ERROR() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("s");
    let sub = fx.targetPath("s").join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("b.txt"), b"content").unwrap();
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    assert_eq!(
        fx.gateway.getRepoPathStatus(repoId).unwrap(),
        Some(crate::module::Core::domain::repository::repo::pathStatus::reachable)
    );
    fs::set_permissions(&sub, Permissions::from_mode(0o000)).unwrap();
    logging::initialize();
    let offset = currentLogOffset();
    let res = executor::runCaptureAttempt(
        &fx.store,
        &mut fx.gateway,
        repoId,
        TriggerKind::Regular,
        Fixture::nowMs(),
        None,
    );
    fs::set_permissions(&sub, Permissions::from_mode(0o755)).unwrap();

    let summary = res.unwrap();
    assert_eq!(summary.outcome, OutcomeKind::Failed);
    assert!(summary.versionId.is_none());
    let content = logSliceForCurrentTest(offset);
    let errors: Vec<&str> = content
        .lines()
        .filter(|line| line.contains("\"level\":\"ERROR\""))
        .collect();
    assert_eq!(errors.len(), 1, "日志增量: {content}");
    assert_eq!(jsonText(errors[0], "event"), "useCase.failure");
    assert!(!content.lines().any(|line| {
        line.contains("\"level\":\"WARN\"") && line.contains("\"message\":\"让路\"")
    }));
}

#[test]
fn daemonTickPanic清理运行中标记退出循环且仅一条根ERROR() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("d");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    logging::initialize();
    let offset = currentLogOffset();
    let calls = Cell::new(0usize);

    let res = daemonRunner::runDaemonLoop(&mut fx.gateway, &fx.store, &fx.lockPath, || {
        let index = calls.get();
        calls.set(index + 1);
        if index == 0 {
            fx.store
                .connection()
                .execute(
                    "UPDATE ab_schedule SET running_since_ms = ?1 WHERE repo_id = ?2",
                    params![Fixture::nowMs(), repoId],
                )
                .unwrap();
            false
        } else {
            panic!("测试注入 tick panic durationMs=999 failedSpan=evil");
        }
    });
    assert!(res.is_err());
    assert_eq!(calls.get(), 2);
    assert_eq!(fx.schedule(repoId).runningSinceMs, None);

    let content = logSliceForCurrentTest(offset);
    let errors: Vec<&str> = content
        .lines()
        .filter(|line| line.contains("\"level\":\"ERROR\""))
        .collect();
    assert_eq!(errors.len(), 1, "日志增量: {content}");
    let errorLine = errors[0];
    assert_eq!(jsonText(errorLine, "event"), "useCase.failure");
    assert_eq!(jsonText(errorLine, "useCase"), "autoBackupTick");
    assert!(!errorLine.contains("\"durationMs\":999"));
    assert!(!jsonText(errorLine, "failedSpan").contains("evil"));
    assert!(jsonText(errorLine, "durationMs").parse::<u64>().is_ok());
}

#[test]
fn 普通执行失败早退后清理运行中标记且仓库可继续调度() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("m1");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();

    let mut record = fx.schedule(repoId);
    record.nextRunAtMs = Some(now + 1_000_000);
    record.delayRunAtMs = Some(now - 1000);
    record.delayScheduledAtMs = Some(now - 500);
    record.runningSinceMs = None;
    fx.store.updateSchedule(&record).unwrap();

    logging::initialize();
    fx.store
        .connection()
        .execute_batch("ALTER TABLE repos RENAME TO repos_err_test_bak")
        .expect("rename repos table");
    let res = executor::executeDueOnce(&fx.store, &mut fx.gateway, now);
    fx.store
        .connection()
        .execute_batch("ALTER TABLE repos_err_test_bak RENAME TO repos")
        .expect("restore repos table");

    let err = match res {
        Ok(_) => panic!("表缺失时 Delay 前置查询应返回 Err"),
        Err(err) => err,
    };
    assert!(!isConflictError(&err));
    assert_ne!(err.code(), crate::error::errorCode::backupPathUnreachable);
    assert_eq!(fx.schedule(repoId).runningSinceMs, None);

    fx.store
        .connection()
        .execute(
            "UPDATE ab_schedule SET delay_run_at_ms = ?1, delay_scheduled_at_ms = ?2 WHERE repo_id = ?3",
            params![Fixture::nowMs() - 1000, now - 500, repoId],
        )
        .unwrap();
    let after = executor::executeDueOnce(&fx.store, &mut fx.gateway, Fixture::nowMs())
        .expect("恢复后再次调度不应报错");
    assert!(after.is_some(), "仓库应可立即被重新调度: {after:?}");
    assert_eq!(after.unwrap().outcome, OutcomeKind::Success);
    assert!(fx.versionCount(repoId) >= 1);
}

#[test]
fn 后台启动遇到写锁冲突时记录让路WARN且无ERROR() {
    let mut fx = Fixture::new();
    let repoId = fx.createRepo("init-busy");
    let now = Fixture::nowMs();
    enableAutoBackup(&fx.store, &mut fx.gateway, repoId, now).unwrap();
    logging::initialize();
    let offset = currentLogOffset();

    let dbPath = fx.paths.dbPath.clone();
    let (txReady, rxReady) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || -> Result<(), rusqlite::Error> {
        let conn = Connection::open(dbPath)?;
        conn.execute_batch("BEGIN IMMEDIATE")?;
        txReady.send(()).ok();
        std::thread::sleep(Duration::from_millis(5500));
        conn.execute_batch("ROLLBACK")?;
        Ok(())
    });
    rxReady.recv().unwrap();

    let res = daemonRunner::runDaemonLoop(&mut fx.gateway, &fx.store, &fx.lockPath, || true);
    handle.join().unwrap().unwrap();

    let content = logSliceForCurrentTest(offset);
    let errorCount = content
        .lines()
        .filter(|line| line.contains("\"level\":\"ERROR\""))
        .count();
    assert_eq!(errorCount, 0, "日志增量: {content}");
    let warnCount = content
        .lines()
        .filter(|line| line.contains("\"level\":\"WARN\""))
        .count();
    assert!(
        warnCount >= 1,
        "应至少有让路或冲突 WARN，日志增量: {content}"
    );
    if let Err(err) = &res {
        assert!(
            isConflictError(err) || err.hasTag(errorTag::databaseBusy),
            "Err 应为冲突/busy: {err}"
        );
    }
}
