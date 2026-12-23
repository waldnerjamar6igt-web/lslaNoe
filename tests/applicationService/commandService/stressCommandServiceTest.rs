#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]

/* 全场景压力模拟测试：
   使用线程安全的 stressSupport（共享 SQLite 数据库 / 单写事务门 + 真实 repoLockManager），
   每个线程创建独立 commandService 实例，但共享同一份 SQLite 数据库与真实门锁表。
   覆盖：
   - 同仓多备份可并行通过 backUp 门锁；
   - 同仓多删版本可并行通过 removeVersion 门锁；
   - 备份持锁时删版本、删仓库在门锁处阻塞；
   - 还原持锁时保护对应版本/仓库，同时异版本删除与备份可继续；
   - 备份/清理失败在事务中回滚并释放锁；
   - 多线程混合压力（备份、删版本、还原、维护、删仓库、失败注入）后的数据一致性。
*/

#[path = "stressSupport.rs"]
mod stressSupport;
#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Barrier};
use std::thread;
use std::time::Duration;

use lslaNoe::error::error;
use lslaNoe::error::result;
use lslaNoe::module::Core::applicationService::commandService;
use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::repository::repo::repo;
use stressSupport::{stressChunkManager, stressEnvironment};
use testSupport::{tempDir, writeRandom};

enum stressThreadOutcome {
    backups(Vec<i64>),
    removes(Vec<result<()>>),
    restores(Vec<result<()>>),
    maintains(Vec<result<lslaNoe::module::Core::domain::repository::repo::pathStatusChange>>),
    removeRepo(result<()>),
    failingBackup(result<i64>),
    failingClean(result<()>),
}

fn createRepo(env: &stressEnvironment, prefix: &str) -> (PathBuf, PathBuf, i64) {
    let root = tempDir(prefix);
    let target = root.join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("base.bin"), b"base-content").unwrap();
    let mut layer = env.newLayer();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    (root, target, repo.getRepoId())
}

fn backupWithContent(
    env: &stressEnvironment,
    repoId: i64,
    target: &Path,
    dataContent: &str,
) -> i64 {
    fs::write(target.join("data.bin"), dataContent.as_bytes()).unwrap();
    let mut layer = env.newLayer();
    commandService::backUpRepo(&mut layer, repoId).unwrap()
}

fn joinResult<t>(handle: thread::JoinHandle<result<t>>, label: &str) -> result<t> {
    match handle.join() {
        Ok(value) => value,
        Err(_) => panic!("线程异常: {label}"),
    }
}

/* 可注入失败的 chunkManager 包装：失败点同时覆盖写入后返回错误，以验证事务回滚与锁释放。 */
struct failingChunkManager {
    inner: stressChunkManager,
    failInsert: bool,
    failClean: bool,
    panicRead: bool,
}

impl failingChunkManager {
    fn new(inner: stressChunkManager, failInsert: bool, failClean: bool) -> Self {
        Self {
            inner,
            failInsert,
            failClean,
            panicRead: false,
        }
    }

    fn panicking(inner: stressChunkManager) -> Self {
        Self {
            inner,
            failInsert: false,
            failClean: false,
            panicRead: true,
        }
    }
}

impl chunkManager for failingChunkManager {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        if self.panicRead {
            panic!("注入 readChunk panic");
        }
        self.inner.readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        self.inner.insertChunk(repoId, tempChunkFolderPath)?;
        if self.failInsert {
            Err(error::illegalStateOf("注入 insertChunk 失败"))
        } else {
            Ok(())
        }
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        self.inner.saveForCleanHeadLessChunk(repo)?;
        if self.failClean {
            Err(error::illegalStateOf("注入 saveForCleanHeadLessChunk 失败"))
        } else {
            Ok(())
        }
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        self.inner.removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<std::collections::HashMap<String, Vec<u8>>> {
        self.inner.bytesOfRepo(repoId)
    }
}

/* 职责实现 :
    验证同一 repo 多个 backUp 并发：第一个持有 backUp 锁时，
    第二个仍能通过门锁进入事务入口（beginTransaction），不被 backUp-backUp 互斥阻塞。
*/
#[test]
fn 同仓多备份可并行通过门锁() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-parallel-backup");

    env.control.armPause("insertChunk");
    let envA = env.clone();
    let handleA = thread::spawn(move || {
        let mut layer = envA.newLayer();
        commandService::backUpRepo(&mut layer, repoId)
    });
    assert!(
        env.control
            .waitEnteredWithin("insertChunk", Duration::from_secs(2)),
        "第一个备份未进入暂停点"
    );
    let beginBefore = env.control.eventCount("beginTransaction");

    let envB = env.clone();
    let handleB = thread::spawn(move || {
        let mut layer = envB.newLayer();
        commandService::backUpRepo(&mut layer, repoId)
    });
    assert!(
        env.control
            .waitForEventWithin("beginTransaction", beginBefore + 1, Duration::from_secs(2)),
        "第二个备份未通过 backUp 门锁进入事务入口"
    );

    env.control.releasePause("insertChunk");
    let versionA = joinResult(handleA, "backupA").unwrap();
    let versionB = joinResult(handleB, "backupB").unwrap();
    assert_ne!(versionA, versionB);
    assert_eq!(
        env.repoVersionIds(repoId)
            .unwrap()
            .into_iter()
            .collect::<HashSet<_>>(),
        HashSet::from([versionA, versionB])
    );
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    验证同一 repo 多个 removeVersion 并发：一个删除持锁停在清理步骤时，
    另一个删除仍能通过 removeVersion 门锁进入事务入口，最终二者都完成。
*/
#[test]
fn 同仓多删版本可并行通过门锁() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-parallel-remove");
    let versionA = backupWithContent(&env, repoId, &target, "A");
    let versionB = backupWithContent(&env, repoId, &target, "B");

    env.control.armPause("saveForCleanHeadLessChunk");
    let envA = env.clone();
    let handleA = thread::spawn(move || {
        let mut layer = envA.newLayer();
        commandService::removeVersion(&mut layer, versionA)
    });
    if !env
        .control
        .waitEnteredWithin("saveForCleanHeadLessChunk", Duration::from_secs(2))
    {
        panic!(
            "第一个删版本未进入暂停点; events={:?}",
            env.control.events()
        );
    }
    let beginBefore = env.control.eventCount("beginTransaction");

    let envB = env.clone();
    let handleB = thread::spawn(move || {
        let mut layer = envB.newLayer();
        commandService::removeVersion(&mut layer, versionB)
    });
    assert!(
        env.control
            .waitForEventWithin("beginTransaction", beginBefore + 1, Duration::from_secs(2)),
        "第二个删版本未通过 removeVersion 门锁进入事务入口"
    );

    env.control.releasePause("saveForCleanHeadLessChunk");
    joinResult(handleA, "removeA").unwrap();
    joinResult(handleB, "removeB").unwrap();
    assert!(env.repoVersionIds(repoId).unwrap().is_empty());
    assert!(env.chunkHashes(repoId).is_empty());
    assert!(env.table2OwnerHashes(repoId).is_empty());
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    验证备份持锁期间：同 repo 的 removeVersion 与 removeRepo 均被挡在门锁处，
    不会进入事务入口；备份提交释放锁后二者可继续并最终完成。
*/
#[test]
fn 备份持锁时删版本与删仓库都被阻塞() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-backup-block");
    let version = backupWithContent(&env, repoId, &target, "initial");

    env.control.armPause("insertChunk");
    let envBackup = env.clone();
    let backupHandle = thread::spawn(move || {
        let mut layer = envBackup.newLayer();
        commandService::backUpRepo(&mut layer, repoId)
    });
    assert!(
        env.control
            .waitEnteredWithin("insertChunk", Duration::from_secs(2)),
        "备份未进入暂停点"
    );

    let beginBefore = env.control.eventCount("beginTransaction");
    let envRemoveVersion = env.clone();
    let (removeVersionDone, removeVersionResult) = mpsc::channel();
    let removeVersionHandle = thread::spawn(move || {
        let mut layer = envRemoveVersion.newLayer();
        let outcome = commandService::removeVersion(&mut layer, version);
        let _ = removeVersionDone.send(());
        outcome
    });
    assert!(
        env.control
            .waitForEventWithin("getRepoIdForVersion", 1, Duration::from_secs(2)),
        "删版本未完成取锁键查询"
    );
    assert!(
        !env.control.waitForEventWithin(
            "beginTransaction",
            beginBefore + 1,
            Duration::from_millis(150)
        ),
        "备份持锁时删版本错误地进入了事务入口"
    );

    let envRemoveRepo = env.clone();
    let (removeRepoDone, removeRepoResult) = mpsc::channel();
    let removeRepoHandle = thread::spawn(move || {
        let mut layer = envRemoveRepo.newLayer();
        let outcome = commandService::removeRepo(&mut layer, repoId);
        let _ = removeRepoDone.send(());
        outcome
    });
    assert!(
        !env.control.waitForEventWithin(
            "beginTransaction",
            beginBefore + 1,
            Duration::from_millis(150)
        ),
        "备份持锁时删仓库错误地进入了事务入口"
    );
    assert!(removeVersionResult.try_recv().is_err());
    assert!(removeRepoResult.try_recv().is_err());

    env.control.releasePause("insertChunk");
    joinResult(backupHandle, "backup").unwrap();
    joinResult(removeRepoHandle, "removeRepo").unwrap();
    match joinResult(removeVersionHandle, "removeVersion") {
        Ok(()) => {}
        Err(error::illegalState(_)) => {}
        Err(other) => panic!("删版本返回了非预期错误: {other:?}"),
    }
    assert!(env.repoVersionIds(repoId).is_none());
    assert!(env.versionIds().is_empty());
    assert!(env.chunkHashes(repoId).is_empty());
    assert!(env.table2OwnerHashes(repoId).is_empty());
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    验证还原持锁期间：
      - 同库异版本 removeVersion(vB) 被阻塞；
      - removeRepo 被阻塞；
      - backUpRepo 可完成；
      - 释放还原锁后还原成功，等待中的删除最终完成且数据一致。
*/
#[test]
fn 还原持锁阻断同库异版删除与删仓库但允许备份() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-restore-protect");
    let versionA = backupWithContent(&env, repoId, &target, "restore-A");
    let versionB = backupWithContent(&env, repoId, &target, "restore-B");

    env.control.armPause("getVersionForRestore");
    let restoreOut = tempDir("stress-restore-out");
    let envRestore = env.clone();
    let restoreOutForThread = restoreOut.clone();
    let restoreHandle = thread::spawn(move || {
        let mut layer = envRestore.newLayer();
        let outcome = commandService::restoreVersionTo(&mut layer, versionA, &restoreOutForThread);
        (outcome, restoreOutForThread)
    });
    assert!(
        env.control
            .waitEnteredWithin("getVersionForRestore", Duration::from_secs(2)),
        "还原未进入暂停点"
    );

    /* 备份应与还原兼容，可完成。 */
    let envBackup = env.clone();
    let (backupDone, backupResult) = mpsc::channel();
    let backupHandle = thread::spawn(move || {
        let mut layer = envBackup.newLayer();
        let outcome = commandService::backUpRepo(&mut layer, repoId);
        let _ = backupDone.send(());
        outcome
    });
    assert!(
        backupResult.recv_timeout(Duration::from_secs(5)).is_ok(),
        "还原持锁时备份被错误阻塞"
    );
    joinResult(backupHandle, "backupWhileRestore").unwrap();

    /* 同库异版本删除与删仓库都必须等待还原释放。 */
    let beginBefore = env.control.eventCount("beginTransaction");
    let envRemoveB = env.clone();
    let (removeBDone, removeBResult) = mpsc::channel();
    let removeBHandle = thread::spawn(move || {
        let mut layer = envRemoveB.newLayer();
        let outcome = commandService::removeVersion(&mut layer, versionB);
        let _ = removeBDone.send(());
        outcome
    });
    let envRemoveRepo = env.clone();
    let (removeRepoDone, removeRepoResult) = mpsc::channel();
    let removeRepoHandle = thread::spawn(move || {
        let mut layer = envRemoveRepo.newLayer();
        let outcome = commandService::removeRepo(&mut layer, repoId);
        let _ = removeRepoDone.send(());
        outcome
    });
    assert!(
        env.control
            .waitForEventWithin("getRepoIdForVersion", 1, Duration::from_secs(2)),
        "异版本删除未完成取锁键查询"
    );
    assert!(
        !env.control.waitForEventWithin(
            "beginTransaction",
            beginBefore + 1,
            Duration::from_millis(200)
        ),
        "还原持锁时同库异版本删除或删仓库错误地进入了事务入口"
    );
    assert!(removeBResult.try_recv().is_err());
    assert!(removeRepoResult.try_recv().is_err());

    env.control.releasePause("getVersionForRestore");
    let (restoreResult, restoredOut) = match restoreHandle.join() {
        Ok(value) => value,
        Err(_) => panic!("还原线程异常"),
    };
    restoreResult.unwrap();
    assert_eq!(
        fs::read(restoredOut.join("data.bin")).unwrap(),
        b"restore-A"
    );

    joinResult(removeRepoHandle, "removeRepo").unwrap();
    match joinResult(removeBHandle, "removeB") {
        Ok(()) => {}
        Err(error::illegalState(_)) => {}
        Err(other) => panic!("异版本删除返回了非预期错误: {other:?}"),
    }
    assert!(env.repoVersionIds(repoId).is_none());
    assert!(env.versionIds().is_empty());
    assert!(env.chunkHashes(repoId).is_empty());

    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&restoredOut).unwrap();
}

/* 职责实现 :
    验证失败注入下的回滚与锁释放：
      - 备份在 insertChunk 写入后失败：事务回滚，版本/表/chunk 复原，backUp 锁释放；
      - 后续正常删版本可以获取锁并完成。
*/
#[test]
fn 备份失败在事务中回滚并释放锁() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-fail-backup");
    let initial = backupWithContent(&env, repoId, &target, "initial");

    let failing = failingChunkManager::new(env.chunks.clone(), true, false);
    let mut failingLayer = env.newLayerWithChunks(failing);
    let failure = commandService::backUpRepo(&mut failingLayer, repoId);
    assert!(matches!(failure, Err(error::illegalState(_))));

    assert_eq!(env.repoVersionIds(repoId).unwrap(), vec![initial]);
    assert_eq!(env.table1Keys(), HashSet::from([initial]));

    let mut normalLayer = env.newLayer();
    commandService::removeVersion(&mut normalLayer, initial).unwrap();
    assert!(env.repoVersionIds(repoId).unwrap().is_empty());
    assert!(env.versionIds().is_empty());
    assert!(env.chunkHashes(repoId).is_empty());
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    验证清理失败注入下的回滚与锁释放：
      - removeVersion 在 chunk 清理后返回错误：版本/表2/chunk 一并回滚，removeVersion 锁释放；
      - 后续正常删版本可以获取锁并完成。
*/
#[test]
fn 清理失败在事务中回滚并释放锁() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-fail-clean");
    let version = backupWithContent(&env, repoId, &target, "clean-fail");

    let failing = failingChunkManager::new(env.chunks.clone(), false, true);
    let mut failingLayer = env.newLayerWithChunks(failing);
    let failure = commandService::removeVersion(&mut failingLayer, version);
    assert!(matches!(failure, Err(error::illegalState(_))));

    assert_eq!(env.repoVersionIds(repoId).unwrap(), vec![version]);
    assert!(env.table1Keys().contains(&version));
    assert!(!env.chunkHashes(repoId).is_empty());

    let mut normalLayer = env.newLayer();
    commandService::removeVersion(&mut normalLayer, version).unwrap();
    assert!(env.repoVersionIds(repoId).unwrap().is_empty());
    assert!(env.chunkHashes(repoId).is_empty());
    assert!(env.table2OwnerHashes(repoId).is_empty());
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    验证 lockGuard 的异常兜底释放：还原持锁期间读 chunk 发生 panic，
    栈展开后门锁必须自动释放，后续同版本删除可以立即进入事务并完成。
*/
#[test]
fn 还原异常panic时门锁守卫自动释放锁() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-panic-restore");
    let version = backupWithContent(&env, repoId, &target, "panic-restore");
    let out = tempDir("stress-panic-restore-out");
    let panicking = failingChunkManager::panicking(env.chunks.clone());
    let mut layer = env.newLayerWithChunks(panicking);

    let panicResult = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        commandService::restoreVersionTo(&mut layer, version, &out)
    }));
    assert!(panicResult.is_err(), "预期还原过程中发生 panic");

    let envRemove = env.clone();
    let (done, result) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut layer = envRemove.newLayer();
        let outcome = commandService::removeVersion(&mut layer, version);
        let _ = done.send(());
        outcome
    });
    assert!(
        result.recv_timeout(Duration::from_secs(2)).is_ok(),
        "panic 后门锁未通过 Drop 自动释放"
    );
    joinResult(handle, "removeAfterPanic").unwrap();
    assert!(env.repoVersionIds(repoId).unwrap().is_empty());
    assert!(env.chunkHashes(repoId).is_empty());

    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&out);
}

/* 职责实现 :
    多轮并发“备份 → 删版本”循环：备份线程每次写入不同内容后备份，
    删除线程收到新版本 id 后立即删除；锁应保证两路交替推进且无死锁，
    循环结束后只剩基准版本，所有无头 chunk 被清理，表1/表2/chunk 收敛一致。
*/
#[test]
fn 多轮并发备份删版本循环收敛一致() {
    let env = stressEnvironment::new();
    let (root, target, repoId) = createRepo(&env, "stress-rolling-cycle");
    let keepVersion = backupWithContent(&env, repoId, &target, "keep");
    let iterations = 30usize;
    let barrier = Arc::new(Barrier::new(2));
    let (versionSender, versionReceiver) = mpsc::channel();

    let envBackup = env.clone();
    let barrierBackup = barrier.clone();
    let targetBackup = target.clone();
    let backupHandle = thread::spawn(move || {
        barrierBackup.wait();
        let mut created = Vec::new();
        for index in 0..iterations {
            fs::write(
                targetBackup.join("rolling.bin"),
                format!("rolling-content-{index}"),
            )
            .unwrap();
            let mut layer = envBackup.newLayer();
            let versionId = commandService::backUpRepo(&mut layer, repoId).unwrap();
            created.push(versionId);
            versionSender.send(versionId).unwrap();
        }
        created
    });

    let envRemove = env.clone();
    let barrierRemove = barrier.clone();
    let removeHandle = thread::spawn(move || {
        barrierRemove.wait();
        let mut outcomes = Vec::new();
        for _ in 0..iterations {
            let versionId = versionReceiver
                .recv_timeout(Duration::from_secs(5))
                .expect("等待备份版本超时");
            let mut layer = envRemove.newLayer();
            outcomes.push(commandService::removeVersion(&mut layer, versionId));
        }
        outcomes
    });

    let created = backupHandle.join().expect("滚动备份线程异常");
    let outcomes = removeHandle.join().expect("滚动删除线程异常");
    assert_eq!(created.len(), iterations);
    assert_eq!(
        created.iter().copied().collect::<HashSet<_>>().len(),
        iterations
    );
    for outcome in outcomes {
        assert!(outcome.is_ok(), "滚动删除失败: {outcome:?}");
    }

    assert_eq!(env.repoVersionIds(repoId).unwrap(), vec![keepVersion]);
    assert_eq!(env.versionIds(), HashSet::from([keepVersion]));
    assert_eq!(env.table1Keys(), HashSet::from([keepVersion]));
    let keepRefs = env.unionTable1Hashes(&[keepVersion]);
    assert!(!keepRefs.is_empty());
    assert_eq!(env.table2OwnerHashes(repoId), keepRefs);
    assert_eq!(env.chunkHashes(repoId), keepRefs);
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    多线程混合压力：
      4 个备份线程 × 20 次、3 个删版本线程、2 个还原线程 × 10 次、
      维护线程、删仓库线程、备份失败注入线程、清理失败注入线程；
    验证无线程异常/死锁，且结束后元数据、表1、表2、chunk 字节保持一致。
*/
#[test]
fn 多线程全场景压力下数据一致且无死锁() {
    let env = stressEnvironment::new();

    /* repo1：基础内容 + 8 个初始版本（各自 data.bin 内容不同，覆盖无头清理路径）。 */
    let (root1, target1, repo1Id) = createRepo(&env, "stress-mix-repo1");
    let mut initialIds: Vec<i64> = Vec::new();
    for index in 0..8 {
        initialIds.push(backupWithContent(
            &env,
            repo1Id,
            &target1,
            &format!("initial-content-{index}"),
        ));
    }
    assert_eq!(initialIds.len(), 8);
    let keepVersion = initialIds[0];
    let failCleanVersion = initialIds[1];
    let removeVersions: Vec<i64> = initialIds[2..].to_vec();

    /* 压力期间备份扫描的稳定新文件（只写入一次，不制造扫描与写入竞态）。 */
    writeRandom(&target1.join("extra-a.bin"), 2048, 101);
    writeRandom(&target1.join("extra-b.bin"), 2048, 202);
    writeRandom(&target1.join("extra-c.bin"), 2048, 303);

    /* repo2：独立内容，压力期间被删仓库。 */
    let (root2, target2, repo2Id) = createRepo(&env, "stress-mix-repo2");
    writeRandom(&target2.join("other.bin"), 2048, 999);
    let _ = commandService::backUpRepo(&mut env.newLayer(), repo2Id).unwrap();

    let backupThreadCount = 4usize;
    let backupPerThread = 20usize;
    let removeThreadCount = 3usize;
    let restoreThreadCount = 2usize;
    let restorePerThread = 10usize;
    let totalThreads = backupThreadCount + removeThreadCount + restoreThreadCount + 1 + 1 + 1 + 1;
    let barrier = Arc::new(Barrier::new(totalThreads));
    let mut handles: Vec<(&'static str, thread::JoinHandle<stressThreadOutcome>)> = Vec::new();

    for _ in 0..backupThreadCount {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "backup",
            thread::spawn(move || {
                barrierThread.wait();
                let mut created = Vec::new();
                for _ in 0..backupPerThread {
                    let mut layer = envThread.newLayer();
                    let versionId = commandService::backUpRepo(&mut layer, repo1Id).unwrap();
                    created.push(versionId);
                }
                stressThreadOutcome::backups(created)
            }),
        ));
    }

    let removeChunks: Vec<Vec<i64>> = {
        let mut chunks: Vec<Vec<i64>> = vec![Vec::new(); removeThreadCount];
        for (index, versionId) in removeVersions.iter().enumerate() {
            chunks[index % removeThreadCount].push(*versionId);
        }
        chunks
    };
    for chunk in removeChunks {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "removeVersion",
            thread::spawn(move || {
                barrierThread.wait();
                let mut outcomes = Vec::new();
                for versionId in chunk {
                    let mut layer = envThread.newLayer();
                    outcomes.push(commandService::removeVersion(&mut layer, versionId));
                }
                stressThreadOutcome::removes(outcomes)
            }),
        ));
    }

    for _ in 0..restoreThreadCount {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "restore",
            thread::spawn(move || {
                barrierThread.wait();
                let mut outcomes = Vec::new();
                for _ in 0..restorePerThread {
                    let out = tempDir("stress-mix-restore");
                    let mut layer = envThread.newLayer();
                    outcomes.push(commandService::restoreVersionTo(
                        &mut layer,
                        keepVersion,
                        &out,
                    ));
                    let _ = fs::remove_dir_all(&out);
                }
                stressThreadOutcome::restores(outcomes)
            }),
        ));
    }

    {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "maintain",
            thread::spawn(move || {
                barrierThread.wait();
                let mut outcomes = Vec::new();
                for _ in 0..20 {
                    let mut layer = envThread.newLayer();
                    outcomes.push(commandService::maintainRepoPathStatus(&mut layer, repo1Id));
                }
                stressThreadOutcome::maintains(outcomes)
            }),
        ));
    }

    {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "removeRepo",
            thread::spawn(move || {
                barrierThread.wait();
                let mut layer = envThread.newLayer();
                stressThreadOutcome::removeRepo(commandService::removeRepo(&mut layer, repo2Id))
            }),
        ));
    }

    {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "failingBackup",
            thread::spawn(move || {
                barrierThread.wait();
                let failing = failingChunkManager::new(envThread.chunks.clone(), true, false);
                let mut layer = envThread.newLayerWithChunks(failing);
                stressThreadOutcome::failingBackup(commandService::backUpRepo(&mut layer, repo1Id))
            }),
        ));
    }

    {
        let envThread = env.clone();
        let barrierThread = barrier.clone();
        handles.push((
            "failingClean",
            thread::spawn(move || {
                barrierThread.wait();
                let failing = failingChunkManager::new(envThread.chunks.clone(), false, true);
                let mut layer = envThread.newLayerWithChunks(failing);
                stressThreadOutcome::failingClean(commandService::removeVersion(
                    &mut layer,
                    failCleanVersion,
                ))
            }),
        ));
    }

    let mut newVersionIds: Vec<i64> = Vec::new();
    for (label, handle) in handles {
        let outcome = match handle.join() {
            Ok(value) => value,
            Err(_) => panic!("线程异常: {label}"),
        };
        match outcome {
            stressThreadOutcome::backups(created) => newVersionIds.extend(created),
            stressThreadOutcome::removes(outcomes) | stressThreadOutcome::restores(outcomes) => {
                for outcome in outcomes {
                    assert!(outcome.is_ok(), "线程用例失败({label}): {outcome:?}");
                }
            }
            stressThreadOutcome::maintains(outcomes) => {
                for outcome in outcomes {
                    assert!(outcome.is_ok(), "维护失败: {outcome:?}");
                }
            }
            stressThreadOutcome::removeRepo(outcome) => {
                assert!(outcome.is_ok(), "删仓库失败: {outcome:?}");
            }
            stressThreadOutcome::failingBackup(outcome) => {
                assert!(
                    matches!(outcome, Err(error::illegalState(_))),
                    "备份失败注入未返回预期错误: {outcome:?}"
                );
            }
            stressThreadOutcome::failingClean(outcome) => {
                assert!(
                    matches!(outcome, Err(error::illegalState(_))),
                    "清理失败注入未返回预期错误: {outcome:?}"
                );
            }
        }
    }

    assert_eq!(newVersionIds.len(), backupThreadCount * backupPerThread);
    let uniqueNew: HashSet<i64> = newVersionIds.iter().copied().collect();
    assert_eq!(uniqueNew.len(), newVersionIds.len());

    let mut expectedVersions: HashSet<i64> = HashSet::from([keepVersion, failCleanVersion]);
    expectedVersions.extend(newVersionIds.iter().copied());
    let actualVersionIds = env.versionIds();
    assert_eq!(actualVersionIds, expectedVersions);
    assert_eq!(
        env.repoVersionIds(repo1Id)
            .unwrap()
            .into_iter()
            .collect::<HashSet<_>>(),
        expectedVersions
    );
    assert_eq!(env.table1Keys(), expectedVersions);
    for removed in &removeVersions {
        assert!(!actualVersionIds.contains(removed));
        assert!(!env.table1Keys().contains(removed));
    }

    let unionRefs = env.unionTable1Hashes(&expectedVersions.iter().copied().collect::<Vec<i64>>());
    assert!(!unionRefs.is_empty());
    assert_eq!(env.table2OwnerHashes(repo1Id), unionRefs);
    assert_eq!(env.chunkHashes(repo1Id), unionRefs);

    /* repo2 应被完整删除，且独立 repo 的 chunk 不被残留。 */
    assert!(env.repoVersionIds(repo2Id).is_none());
    assert!(env.chunkHashes(repo2Id).is_empty());
    assert!(env.table2OwnerHashes(repo2Id).is_empty());

    assert!(!env.repoExists(repo2Id));
    assert!(env.repoExists(repo1Id));

    fs::remove_dir_all(&root1).unwrap();
    fs::remove_dir_all(&root2).unwrap();
}
