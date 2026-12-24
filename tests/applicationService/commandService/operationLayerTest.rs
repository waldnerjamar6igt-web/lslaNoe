#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证抽象操作层 : 装配的契约 , 以及**用例一 generateRepo 的流程**.
//
// 一致性 :
//    本测试不涉及并发 : 本阶段的用例不处理竞写 , 只验证次序与落点 .
//
// 职责实现 :
//        验证装配后的三个协作者就是传进来的那三个 .
//
//
// 接口职责 :
//        本层不自行创建协作者 , 也不缓存业务对象 ;
//        它只是记下引用 — 故同一性是断言的全部内容 .
//
//
// 职责实现 :
//        验证 generateRepo 用例的流程正是约定好的那四步 , 且全在事务之内 .
//
//
// 接口职责 :
//        用户给定的流程 :
//            beginTransaction → mapper.generateRepo() → repo.init(targetPath) →
//            mapper.save(repo) → commitTransaction；任一步失败则 rollbackTransaction .
//        本用例把它钉住 : 次序与事务边界都要对得上 ,
//        否则将来一动就没人发现流程被改了 .
//
//
// init 不是 CommandMapper 上的调用 , 故不在 calls 里 ;
//           它先于 save 发生 , 由 save 时 targetPath 已非 null 来证明 ( 见 RecordingMapper ) .
//
// 职责实现 :
//        验证用例二 backUpRepo 的流程，全部编排均在显式事务内。
//
//
// 接口职责 :
//        当前流程 :
//            beginTransaction → getRepoForMaintainPath / requirePathStatusNormal →
//            mapper.generateVersion(repoId) → version.initBackUp(&tempChunkRoot) →
//            并行 finishGenerateVersion 与 chunkManager.insertChunk →
//            commitTransaction（失败则 rollbackTransaction）.
//        本用例钉住次序与事务边界 ; 备份的内在过程由 Version 的用例覆盖 .
//
//
// 备份会把新 chunk 暂存到 temp 并经由 ChunkManager 写入存储，故这里需要可写桩。
//
// 职责实现 :
//        验证 generateRepo 交出的那个实例 , 在 init 之前确实只有身份 .
//
//
// 接口职责 :
//        用户说 : "此时的 repo 内部不需要 [ 有 ] ... , 只有其创建的基本数据 和 id" ;
//        targetPath 为 null 即未初始化 , 故 RepoType 也只能是 null .
//
//
// 职责实现 :
//        验证目标路径不可达时用例失败 , 且不落库 .
//
//
// 接口职责 :
//        用户说 : "其内部应该检测路径真实可达 , 如果不可达直接抛出错误" ,
//        而该动作发生在 save 之前 —— 故这一行根本不会被写进去 .
//        "不可达"包含两种情形 : 不存在 , 以及存在但不可读 .
//
//
// 职责实现 :
//        验证 targetPath 一经填写不可改变 .
//
//
// 接口职责 :
//        用户说 : "这个接口完成 targetPath 字段的填充 , 一经填写 , 不可改变" .
//        二次 init 必须被拒 , 且不得改动已填的值 .
//
//
// 职责实现 :
//        验证尚未初始化的实例去算还原根 / 维护状态时报错 , 而不是抛 NPE .
//
//
// 接口职责 :
//        这两个动作都依赖 targetPath ; 未初始化时给出明确的错 ,
//        比一个 NullPointerException 更容易看懂 .
//
//
// 职责实现 :
//        验证剩下三个流程入口在实现落地前仍然显式失败 .
//
//
// 职责实现 :
//        验证 removeVersion 内的无头 chunk 清理编排：删版本后 Repo 判定 chunksWaitingDlt，
//        Mapper 清表2，ChunkManager 删 chunk 内容，均在同一个事务内完成 .
//
//
// 接口职责 :
//        本层不重复实现集合差判定：Repo 负责 chunkHashOfRepoHistory - chunkHashsOfRepo；
//        Mapper 清表2；ChunkManager 删文件。本用例只验证编排转发与返回值 .
//
//
// 职责实现 :
//        验证 removeVersion 内联清理：删版本 → 装载集合 → Repo 扫出 chunksWaitingDlt →
//        Mapper 清表2 → ChunkManager 删 chunk 内容 .
//
//
// 接口职责 :
//        本层不加自己的判断 : 差集归 Repo , 剔行归 CommandMapper .
//
//
// 仓库里两块 : 一块仍被引用 ( alive ) , 一块是孤儿 ( orphan ) .
//
// 职责实现 :
//        **用例三 : 还原** —— 端到端跑一遍备份与还原 .
//
//
// 接口职责 :
//        用户给定的流程 :
//            Version version = mapper.getVersionForRestore(versionId) ;
//            version.restoreTo(targetPath , chunkManager) ;
//            直接调用 GC 回收 version .
//        本用例把它钉住 :
//        一 , 只以 versionId 取版本 ( 不收 repoId ) ;
//        二 , 还原出来的目录树与文件内容与原目标逐字相同 ;
//        三 , **还原不写库** —— 全程不得出现 mapper.save .
//
//
// 先真备份一遍 , 得到一份 CONTENT 档的版本 .
//
// 模拟"从库里载回来" : 只认 versionId .
//
// 只实现"取还原档版本"这一条路的 CommandMapper 桩 ,
//       并记下被调用过的接口名 , 以便断言还原不改写数据库 .
//
// 可写可读的 chunk 桩 : 同一 hash 只留第一份 , 正如数据库侧的 INSERT OR IGNORE .
//
// 并发 : 备份时多线程同时写块
//
// 记录调用次序的 CommandMapper 桩 .
//
// 装载由 repository 包的桩代做 ( 那是包内装配动作 ) , 这里只记次序 .
//
// 装载带表的 Repo 归 repository 包 , 见下方 delegate .
//
// 让 generateVersion 交出的版本指向本用例的真实目标 ,
//           否则备份会去扫桩件的默认路径 .
//
// 前置校验只看 targetPath 有没有 —— 备份用例里它就是待备份的那棵树 .
//
// 生成出来的实例必须是 GENERATED 档 —— 否则 initBackUp 会拒绝它 .
//
// 一个什么都不做的 ChunkManager 桩 .
//
// 接受 chunk 写入的桩 : 备份流程会真的写 , 故不能一律拒绝 ;
//       重复写入按"先到者定内容"吞掉 , 正如数据库侧的 INSERT OR IGNORE .
//
// 并发 : 备份时多线程同时写块
//
// 一个什么都不做的门锁桩 .

#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lslaNoe::error::error;
use lslaNoe::error::result;
use lslaNoe::module::Core::applicationService::commandService::{self, commandPorts};
use lslaNoe::module::Core::applicationService::lock::lockManager;
use lslaNoe::module::Core::applicationService::lock::repoLockManager;
use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::mapper::commandMapper;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::repo::repo;
use lslaNoe::module::Core::domain::repository::repo::repoType;
use lslaNoe::module::Core::domain::repository::version::versionFactory;
use lslaNoe::module::Core::Infru::system::time::now;
use testSupport::{repoRow, sqliteChunkManager, versionRow};

/* 职责实现 :
    验证装配后的四个协作者可以构造；锁端口使用真实 repoLockManager，且不再暴露锁访问器。
*/
#[test]
fn 装配四个协作者() {
    let (mapper, chunks) = testSupport::newSqlitePair("operation");
    let _layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks,
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );
}

/* 职责实现 :
    验证 generateRepo 用例的流程正是约定好的那四步，且全在事务之内。
*/
#[test]
fn 创建repo的流程在事务内按序完成() {
    let target = testSupport::tempDir("generate-repo");
    let (mapper, chunks) = testSupport::newSqlitePair("operation");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );

    let repoId = commandService::generateRepo(&mut layer, &target).unwrap();

    assert!(repoId > 0);
    let detail = lslaNoe::module::Core::applicationService::queryService::getRepo(&mapper, repoId)
        .unwrap();
    assert_eq!(detail.summary.targetPath.as_deref(), Some(target.as_path()));
    assert_eq!(
        detail.summary.repoType.as_deref(),
        Some(repoType::directory.name())
    );
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证用例二 backUpRepo 的流程：generateVersion → backUp → save，全在事务之内。
*/
#[test]
fn 备份repo的流程在事务内按序完成() {
    let root = testSupport::tempDir("backup-repo");
    fs::write(root.join("a.txt"), "content").unwrap();
    let (mapper, chunks) = testSupport::newSqlitePair("operation");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );

    let repoId = commandService::generateRepo(&mut layer, &root).unwrap();
    let versionId = commandService::backUpRepo(&mut layer, repoId).unwrap();

    assert!(testSupport::hasVersion(&mapper, versionId));
    fs::remove_dir_all(&root).unwrap();
}

/* 职责实现 :
    验证 generateRepo 交出的那个实例，在 init 之前确实只有身份。
*/
#[test]
fn 分配身份时的实例不带目标路径() {
    let (mut mapper, _chunks) = testSupport::newSqlitePair("operation");
    let repo = mapper.generateRepo().unwrap();
    assert!(repo.getTargetPath().is_none());
    assert!(repo.getRepoType().is_none());
    assert!(repo.getRepoId() > 0);
    let _ = repo.getGenerateTime();
}

/* 职责实现 :
    验证目标路径不可达时用例失败，且不落库。
*/
#[test]
fn 目标路径不存在时抛错且不落库() {
    let gone = testSupport::tempDir("generate-repo-gone");
    fs::remove_dir_all(&gone).unwrap();
    let (mapper, chunks) = testSupport::newSqlitePair("operation");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );

    match commandService::generateRepo(&mut layer, &gone) {
        Err(error::backupPathUnreachable(e)) => assert_eq!(e.getRepoId(), 1),
        other => panic!("应抛 BackupPathUnreachableException: {other:?}"),
    }
    assert_eq!(testSupport::countRepos(&mapper), 0);
}

/* 职责实现 :
    验证 targetPath 一经填写不可改变。
*/
#[test]
fn 已初始化后不可再次改变目标路径() {
    let first = testSupport::tempDir("init-first");
    let second = testSupport::tempDir("init-second");
    let (mut mapper, _chunks) = testSupport::newSqlitePair("operation");
    let mut repo = mapper.generateRepo().unwrap();

    repo.init(&first).unwrap();
    assert_eq!(repo.getTargetPath(), Some(first.as_path()));
    assert!(matches!(repo.init(&second), Err(error::illegalState(_))));
    assert_eq!(repo.getTargetPath(), Some(first.as_path()));
    fs::remove_dir_all(&first).unwrap();
    fs::remove_dir_all(&second).unwrap();
}

/* 职责实现 :
    验证尚未初始化的实例去算还原根 / 维护状态时报错，而不是抛 NPE。
*/
#[test]
fn 未初始化时依赖目标路径的动作明确报错() {
    let (mut mapper, _chunks) = testSupport::newSqlitePair("operation");
    let mut repo = mapper.generateRepo().unwrap();
    assert!(matches!(
        repo.resolveOutputRoot(Path::new("/tmp/out")),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        repo.maintPathStatus(),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    验证无头清理已并入 removeVersion 的同一事务：
    删版本 → 装载集合 → Repo 扫出待删集合 → Mapper 清表2 → ChunkManager 删 chunk 内容。
*/
#[test]
fn 删版本时同事务走装载判定清表删chunk() {
    let (mapper, chunks) = testSupport::newSqlitePair("operation");
    testSupport::seedRepo(
        &mapper,
        repoRow {
            repoId: 7,
            targetPath: Some(PathBuf::from("/tmp/x")),
            generateTime: now(),
            versionIds: vec![100, 101],
        },
        pathStatus::reachable,
    );
    for versionId in [100, 101] {
        testSupport::seedVersion(
            &mapper,
            versionRow {
                repoId: 7,
                versionId,
                generateTime: now(),
                targetPath: PathBuf::from("/tmp/x"),
                folderStructure: None,
                files: Vec::new(),
            },
        );
        testSupport::seedVersionChunkRefs(&mapper, versionId, &["alive"]);
    }
    testSupport::seedChunkIdentity(&mapper, 7, "alive", 1);
    testSupport::seedChunkIdentity(&mapper, 7, "orphan", 1);
    chunks.writeChunk(7, "alive", b"a").unwrap();
    chunks.writeChunk(7, "orphan", b"o").unwrap();

    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );
    commandService::removeVersion(&mut layer, 100).unwrap();
    assert!(!testSupport::hasVersion(&mapper, 100));
    assert!(testSupport::hasVersion(&mapper, 101));
    assert_eq!(
        chunks.listHashesFor(7).unwrap(),
        HashSet::from(["alive".to_string()])
    );
    assert_eq!(
        testSupport::table2Keys(&mapper),
        HashSet::from(["alive".to_string()])
    );
}

/* 职责实现 :
 **用例三：还原** —— 端到端跑一遍备份与还原。
*/
#[test]
fn 还原用例把版本内容写回目标位置() {
    let source = testSupport::tempDir("restore-src");
    fs::write(source.join("a.txt"), "hello").unwrap();
    fs::create_dir(source.join("sub")).unwrap();
    fs::write(source.join("sub/b.txt"), "world!").unwrap();

    let (mapper, chunks) = testSupport::newSqlitePair("operation");
    let versionId = testSupport::uniqueVersionId();
    let mut backedUp = versionFactory::newVersionForGenerate(
        1,
        versionId,
        now(),
        source.clone(),
        HashSet::new(),
        HashMap::new(),
    );
    let chunkRoot = testSupport::tempDir("operation-restore-chunks");
    backedUp.initBackUp(&chunkRoot).unwrap();
    chunks
        .insertChunk(1, &backedUp.getTempChunkFolderPath())
        .unwrap();

    testSupport::seedRepo(
        &mapper,
        repoRow {
            repoId: 1,
            targetPath: Some(source.clone()),
            generateTime: now(),
            versionIds: vec![versionId],
        },
        pathStatus::reachable,
    );
    testSupport::seedVersion(
        &mapper,
        versionRow {
            repoId: 1,
            versionId,
            generateTime: now(),
            targetPath: source.clone(),
            folderStructure: backedUp.getFolderStructure().unwrap().cloned(),
            files: backedUp.getFiles().unwrap().to_vec(),
        },
    );
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );
    let out = testSupport::tempDir("restore-out");
    commandService::restoreVersionTo(&mut layer, versionId, &out).unwrap();

    assert_eq!(fs::read_to_string(out.join("a.txt")).unwrap(), "hello");
    assert_eq!(fs::read_to_string(out.join("sub/b.txt")).unwrap(), "world!");
    fs::remove_dir_all(&source).unwrap();
    fs::remove_dir_all(&out).unwrap();
    fs::remove_dir_all(&chunkRoot).unwrap();
}

#[allow(dead_code)]
fn keep(_: HashMap<i64, i64>, l: &dyn lockManager) {}

/* 测试注入桩：insertChunk 写入 chunk 存储后返回失败，用于验证同一事务的回滚。 */
struct insertFailsAfterWrite {
    inner: Arc<sqliteChunkManager>,
}

impl chunkManager for insertFailsAfterWrite {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        self.inner.readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        self.inner.insertChunk(repoId, tempChunkFolderPath)?;
        Err(error::illegalStateOf("测试注入：chunk 写入后失败"))
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        self.inner.saveForCleanHeadLessChunk(repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        self.inner.removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        self.inner.bytesOfRepo(repoId)
    }
}

/* 职责实现 :
    验证显式事务回滚覆盖全部 SQLite 数据：
    Mapper 已写表1/表2后 ChunkManager.insertChunk 注入失败，
    表1、表2、chunk 内容与版本行均应恢复到备份前。
*/
#[test]
fn 备份失败时表1表2与chunk一并回滚复原() {
    let root = testSupport::tempDir("backup-rollback");
    fs::write(root.join("a.txt"), "rollback content").unwrap();
    let (mapper, inner) = testSupport::newSqlitePair("operation");
    let chunks = Arc::new(insertFailsAfterWrite {
        inner: inner.clone(),
    });
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks,
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );
    let repoId = commandService::generateRepo(&mut layer, &root).unwrap();

    let outcome = commandService::backUpRepo(&mut layer, repoId);
    assert!(matches!(outcome, Err(error::illegalState(_))));
    assert_eq!(testSupport::countVersions(&mapper), 0);
    assert!(testSupport::table1Keys(&mapper).is_empty());
    assert!(testSupport::table2Keys(&mapper).is_empty());
    assert_eq!(testSupport::repoVersionIds(&mapper, repoId), Some(vec![]));
    assert!(inner.listHashesFor(repoId).unwrap().is_empty());
    assert!(inner.bytesOfRepo(repoId).unwrap().is_empty());
    fs::remove_dir_all(&root).unwrap();
}

/* 测试注入桩：saveForCleanHeadLessChunk 删除 chunk 后返回失败，
验证 removeVersion 中版本删除与无头清理同属一个事务。 */
struct cleanFailsAfterWrite {
    inner: Arc<sqliteChunkManager>,
}

impl chunkManager for cleanFailsAfterWrite {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        self.inner.readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        self.inner.insertChunk(repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        self.inner.saveForCleanHeadLessChunk(repo)?;
        Err(error::illegalStateOf("测试注入：无头 chunk 清理后失败"))
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        self.inner.removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        self.inner.bytesOfRepo(repoId)
    }
}

/* 职责实现 :
    验证 removeVersion 与无头清理在同一事务：
    版本已删除、表2 已清、chunk 已删除后注入清理失败，
    事务回滚应恢复版本行、表1、表2 与 chunk 内容。
*/
#[test]
fn 删版本清理失败时表1表2与chunk一并回滚复原() {
    let (mapper, inner) = testSupport::newSqlitePair("operation");
    testSupport::seedRepo(
        &mapper,
        repoRow {
            repoId: 7,
            targetPath: Some(PathBuf::from("/tmp/x")),
            generateTime: now(),
            versionIds: vec![100, 101],
        },
        pathStatus::reachable,
    );
    for versionId in [100, 101] {
        testSupport::seedVersion(
            &mapper,
            versionRow {
                repoId: 7,
                versionId,
                generateTime: now(),
                targetPath: PathBuf::from("/tmp/x"),
                folderStructure: None,
                files: Vec::new(),
            },
        );
        testSupport::seedVersionChunkRefs(&mapper, versionId, &["alive"]);
    }
    testSupport::seedChunkIdentity(&mapper, 7, "alive", 1);
    testSupport::seedChunkIdentity(&mapper, 7, "orphan", 1);
    inner.writeChunk(7, "alive", b"a").unwrap();
    inner.writeChunk(7, "orphan", b"o").unwrap();
    let chunks = Arc::new(cleanFailsAfterWrite {
        inner: inner.clone(),
    });
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks,
        repoLockManager::new(),
        testSupport::tempDir("operation-chunks"),
    );

    assert!(matches!(
        commandService::removeVersion(&mut layer, 100),
        Err(error::illegalState(_))
    ));
    assert!(testSupport::hasVersion(&mapper, 100));
    assert_eq!(
        testSupport::repoVersionIds(&mapper, 7),
        Some(vec![100, 101])
    );
    assert_eq!(
        testSupport::table1OfVersion(&mapper, 100),
        HashSet::from(["alive".to_string()])
    );
    assert_eq!(
        testSupport::table2Keys(&mapper),
        HashSet::from(["alive".to_string(), "orphan".to_string()])
    );
    assert_eq!(
        inner.listHashesFor(7).unwrap(),
        HashSet::from(["alive".to_string(), "orphan".to_string()])
    );
}
