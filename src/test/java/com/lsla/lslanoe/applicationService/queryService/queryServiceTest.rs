#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证 QueryService 的**编排** : 排序 , 分页 , 汇总 , 取舍 , 以及"取不到时怎么办" .
//    引擎由本文件的假件充任 —— 这里要测的不是"怎么读库" ,
//    而是"拿到数据之后排成什么" .
//
// 一致性 :
//    单线程 ; 不快照 , 不涉及并发 .
//
// 职责实现 :
//        验证 listRepos 按 repoId 升序 , 且版本数取自 repo 自己的 id 列表 ( 不装载版本 ) .
//
//
// 职责实现 :
//        验证分页 : 新到旧 , 页大小与总页数正确 , 各页不重叠 .
//
//
// 职责实现 :
//        验证分页只装载本页 : 不该为了列一页而把全库版本都取一遍 .
//
//
// 接口职责 :
//        这是本层"显式装载"的兑现之处 —— 列表只付一页的内存 .
//
//
// 职责实现 :
//        验证取不到的版本被跳过 , 而不是让整页失败 .
//
//
// 接口职责 :
//        取 id 与取身份之间有版本刚被删 , 那不是错误 :
//        若这里抛异常 , 用户会以为整个查询坏了 .
//
//
// 101 不存在 : 模拟刚被删
//
// 职责实现 :
//        验证版本详情 : 文件按路径排序 , 目录树递归 , 总字节求和 , 单文件型无目录树 .
//
//
// 职责实现 :
//        验证仓库统计 : 逻辑量求和 , 最大单版 , 多版重叠路径 , 以及跳过已删版本 .
//
//
// 接口职责 :
//        这些数字必须能被解释 : 逻辑量不是磁盘实占 ——
//        测试只锁定"它们怎么算" , 语义限度写在接口注释里 .
//
//
// 102 不存在
//
// 职责实现 :
//        验证不存在的仓库 / 版本会明确报错 , 而不是悄悄给空 .
//
//
// 职责实现 :
//        验证非法分页参数被拦下 .
//
//
// 职责实现 :
//        验证仓库详情只取两端的身份 , 且自动备份取不到时如实为空 .
//
//
// 职责实现 :
//        验证取得到自动备份设置时如实透出 .
//
//
// 职责实现 :
//        验证格式化器不写终端 , 只返回行 ; 且统计结果里必须带上"非磁盘实占"的说明 .
//
//
// 接口职责 :
//        把"这是逻辑量"写进给人看的输出里 ——
//        否则用户会把它当成磁盘占用 , 那是错误的引导 .
//
//
// 职责实现 :
//        验证引擎交回**档位不够**的版本时 , 本层当场说清楚缺什么 .
//
//
// 接口职责 :
//        若放任它往下走 , Version.getFiles() 会抛"需要 META_INFO 档" ——
//        那会把"引擎给错了东西"误报成"这个版本坏了" ,
//        调用方会去查数据损坏 , 查到的却是别处一个接线失误 .
//
//
// 只装到 IDENTITY 档 , 却出现在 metaInfo 的口子上 —— 典型的接线失误 .
//
// 职责实现 :
//        验证**对比用例的次序**: 先验同仓 , 再各取快照 ( 前 → 后 ) , 最后比对 .
//
//
// 接口职责 :
//        次序错了会有两种后果 :
//        先取快照再验同仓 , 跨仓时白付两份全量快照的内存 ;
//        取快照的顺序颠倒 , 呈现里"新增/删除"的方向就整个翻过来 .
//
//
// 职责实现 :
//        验证跨仓时**在取快照之前**就抛出 —— 一份快照也不该取 .
//
//
// ------------------------------------------------------------------
//
// 假件
//
// ------------------------------------------------------------------
//
// 只实现 QueryService 用到的那几个读方法 .
//
// 对比前置 : 同仓校验 ( 这里只看 repoId ) .
//
// 对比快照 : 交一份预先备好的 VO .

#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use lslaNoe::module::Core::applicationService::queryService::page;
use lslaNoe::module::Core::applicationService::queryService::queryFormatter;
use lslaNoe::module::Core::applicationService::queryService::queryService;
use lslaNoe::module::Core::applicationService::queryService::repoStats;
use lslaNoe::module::Core::applicationService::queryService::versionSummary;
use lslaNoe::module::Core::applicationService::queryService::versionVO;
use lslaNoe::module::Core::domain::mapper::autoBackupView;
use lslaNoe::module::Core::domain::mapper::queryMapper;
use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::domain::repository::others::metainfo::folderStructure;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::repo::repo;
use lslaNoe::module::Core::domain::repository::version::version;
use lslaNoe::module::Core::domain::repository::version::versionFactory;
use lslaNoe::module::Core::domain::versionDiffEngine::others::fileOperation;
use lslaNoe::error::error;
use lslaNoe::error::result;
use lslaNoe::module::Core::Infru::mapper::sqliteMapper;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::time::duration;
use lslaNoe::module::Core::Infru::system::time::epoch;
use lslaNoe::module::Core::Infru::system::time::fromEpochSecond;
use lslaNoe::module::Core::Infru::system::time::instant;

#[derive(Default)]
struct recordingState {
    identityCalls: Vec<i64>,
    sameRepoChecks: Vec<String>,
    snapshotsRequested: Vec<i64>,
}

#[derive(Clone)]
struct recordingEngine {
    inner: sqliteMapper,
    calls: Rc<RefCell<recordingState>>,
    shallowMetaInfo: Option<i64>,
}

impl recordingEngine {
    fn new(prefix: &str) -> Self {
        Self {
            inner: testSupport::newSqliteMapper(prefix),
            calls: Rc::new(RefCell::new(recordingState::default())),
            shallowMetaInfo: None,
        }
    }

    fn withShallowMetaInfo(mut self, versionId: i64) -> Self {
        self.shallowMetaInfo = Some(versionId);
        self
    }

    fn mapper(&self) -> &sqliteMapper {
        &self.inner
    }
}

impl queryMapper for recordingEngine {
    fn listRepos(&self) -> result<Vec<repo>> {
        self.inner.listRepos()
    }

    fn getRepo(&self, repoId: i64) -> result<Option<repo>> {
        self.inner.getRepo(repoId)
    }

    fn listVersionIds(&self, repoId: i64) -> result<Vec<i64>> {
        self.inner.listVersionIds(repoId)
    }

    fn getVersionIdentity(&self, versionId: i64) -> result<Option<version>> {
        self.calls.borrow_mut().identityCalls.push(versionId);
        self.inner.getVersionIdentity(versionId)
    }

    fn getVersionMetaInfo(&self, versionId: i64) -> result<Option<version>> {
        if self.shallowMetaInfo == Some(versionId) {
            return Ok(Some(versionFactory::newVersion(
                1,
                versionId,
                epoch(),
                PathBuf::from("/tmp/repo1"),
            )));
        }
        self.inner.getVersionMetaInfo(versionId)
    }

    fn requireFromSameRepo(&self, versionId1: i64, versionId2: i64) -> result<()> {
        self.calls
            .borrow_mut()
            .sameRepoChecks
            .push(format!("{versionId1}:{versionId2}"));
        self.inner.requireFromSameRepo(versionId1, versionId2)
    }

    fn getVersionVoForDiff(&self, versionId: i64) -> result<versionVO> {
        self.calls.borrow_mut().snapshotsRequested.push(versionId);
        self.inner.getVersionVoForDiff(versionId)
    }

    fn getAutoBackup(&self, repoId: i64) -> result<Option<autoBackupView>> {
        self.inner.getAutoBackup(repoId)
    }

    fn getRepoIdForVersion(&self, versionId: i64) -> result<i64> {
        self.inner.getRepoIdForVersion(versionId)
    }
}

/* 职责实现 :
    验证 listRepos 按 repoId 升序，且版本数取自 repo 自己的 id 列表（不装载版本）。
*/
#[test]
fn 列仓库按id升序且不装载版本() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 30, &[1000, 1001, 1002]);
    seedRepoRecord(&engine, 10, &[1000]);
    seedRepoRecord(&engine, 20, &[]);
    let out = queryService::new(engine.clone()).listRepos().unwrap();

    let ids: Vec<i64> = out.iter().map(|r| r.repoId).collect();
    let counts: Vec<i32> = out.iter().map(|r| r.versionCount).collect();
    assert_eq!(ids, vec![10, 20, 30]);
    assert_eq!(counts, vec![1, 0, 3]);
    assert!(engine.calls.borrow().identityCalls.is_empty());
}

/* 职责实现 :
    验证分页：新到旧，页大小与总页数正确，各页不重叠。
*/
#[test]
fn 列版本分页且由新到旧() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[101, 102, 103, 104, 105]);
    for id in 101..=105i64 {
        seedIdentityRecord(&engine, 1, id, fromEpochSecond(id));
    }
    let layer = queryService::new(engine.clone());

    let first = layer.listVersions(1, 1, 2).unwrap();
    let second = layer.listVersions(1, 2, 2).unwrap();
    let third = layer.listVersions(1, 3, 2).unwrap();

    let ids =
        |p: &page<versionSummary>| -> Vec<i64> { p.items.iter().map(|v| v.versionId).collect() };
    assert_eq!(ids(&first), vec![105, 104]);
    assert_eq!(ids(&second), vec![103, 102]);
    assert_eq!(ids(&third), vec![101]);
    assert_eq!(first.total, 5);
    assert_eq!(first.totalPages(), 3);
    let empty: page<versionSummary> = page::new(1, 10, 0, vec![]);
    assert_eq!(empty.totalPages(), 0);
}

/* 职责实现 :
    验证分页只装载本页：不该为了列一页而把全库版本都取一遍。
*/
#[test]
fn 分页只装载本页版本() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[101, 102, 103, 104, 105]);
    for id in 101..=105i64 {
        seedIdentityRecord(&engine, 1, id, fromEpochSecond(id));
    }
    queryService::new(engine.clone())
        .listVersions(1, 2, 2)
        .unwrap();
    assert_eq!(engine.calls.borrow().identityCalls, vec![103, 102]);
}

/* 职责实现 :
    验证取不到的版本被跳过，而不是让整页失败。
*/
#[test]
fn 取不到的版本如实跳过() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[101, 102]);
    seedIdentityRecord(&engine, 1, 102, epoch());
    let page = queryService::new(engine.clone())
        .listVersions(1, 1, 10)
        .unwrap();
    let ids: Vec<i64> = page.items.iter().map(|v| v.versionId).collect();
    assert_eq!(ids, vec![102]);
    assert_eq!(page.total, 2);
}

/* 职责实现 :
    验证版本详情：文件按路径排序，目录树递归，总字节求和，单文件型无目录树。
*/
#[test]
fn 版本详情排成树与文件表() {
    let engine = recordingEngine::new("queryService");
    let root = folder("", vec![folder("src", vec![folder("src/a", vec![])])]);
    let big = file("b.txt", 300);
    let small = file("a.txt", 100);
    seedRepoRecord(&engine, 1, &[100, 101]);
    seedMetaRecord(&engine, 100, Some(root), vec![big, small]);

    let detail = queryService::new(engine.clone()).getVersion(100).unwrap();
    let paths: Vec<String> = detail
        .files
        .iter()
        .map(|f| f.relativePath.clone())
        .collect();
    assert_eq!(paths, vec!["a.txt", "b.txt"]);
    assert_eq!(detail.totalBytes, 400);
    let tree = detail.folderTree.as_ref().unwrap();
    assert_eq!(tree.relativePath, "");
    let children: Vec<String> = tree
        .children
        .iter()
        .map(|c| c.relativePath.clone())
        .collect();
    assert_eq!(children, vec!["src"]);
    assert_eq!(tree.children[0].children[0].relativePath, "src/a");

    seedMetaRecord(&engine, 101, None, vec![file("", 7)]);
    let single = queryService::new(engine.clone()).getVersion(101).unwrap();
    assert!(single.folderTree.is_none());
    assert_eq!(single.totalBytes, 7);
}

/* 职责实现 :
    验证仓库统计：逻辑量求和，最大单版，多版重叠路径，以及跳过已删版本。
*/
#[test]
fn 仓库统计按逻辑量求和() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[100, 101, 102]);
    seedMetaRecord(&engine, 100, None, vec![file("x", 100), file("y", 50)]);
    seedMetaRecord(&engine, 101, None, vec![file("x", 100)]);
    let stats = queryService::new(engine.clone()).getRepoStats(1).unwrap();
    assert_eq!(stats.versionCount, 2);
    assert_eq!(stats.fileCount, 3);
    assert_eq!(stats.logicalBytes, 250);
    assert_eq!(stats.largestVersionBytes, 150);
    assert_eq!(stats.multiVersionPaths, 1);
}

/* 职责实现 :
    验证不存在的仓库 / 版本会明确报错，而不是悄悄给空。
*/
#[test]
fn 不存在的仓库与版本明确报错() {
    let layer = queryService::new(recordingEngine::new("queryService"));
    assert!(matches!(layer.getRepo(9), Err(error::illegalArgument(_))));
    assert!(matches!(
        layer.getVersion(9),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        layer.getRepoStats(9),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        layer.listVersions(9, 1, 10),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    验证非法分页参数被拦下。
*/
#[test]
fn 非法分页参数被拦下() {
    let layer = queryService::new(recordingEngine::new("queryService"));
    assert!(matches!(
        layer.listVersions(1, 0, 10),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        layer.listVersions(1, 1, 0),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    验证仓库详情只取两端的身份，且自动备份取不到时如实为空。
*/
#[test]
fn 仓库详情只碰两端版本且自动备份可为空() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[101, 102, 103]);
    seedIdentityRecord(&engine, 1, 101, fromEpochSecond(100));
    seedIdentityRecord(&engine, 1, 103, fromEpochSecond(300));
    let detail = queryService::new(engine.clone()).getRepo(1).unwrap();

    assert_eq!(detail.latestVersionTime, Some(fromEpochSecond(300)));
    assert_eq!(detail.earliestVersionTime, Some(fromEpochSecond(100)));
    let calls = &engine.calls.borrow().identityCalls;
    assert_eq!(calls.len(), 2);
    assert!(calls.contains(&101) && calls.contains(&103));
    assert!(detail.autoBackupInterval.is_none());
    assert!(detail.nextAutoBackupTime.is_none());
}

/* 职责实现 :
    验证取得到自动备份设置时如实透出。
*/
#[test]
fn 自动备份设置透出() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[101]);
    seedIdentityRecord(&engine, 1, 101, epoch());
    testSupport::setAutoBackup(
        engine.mapper(),
        autoBackupView {
            repoId: 1,
            interval: duration::from_secs(30 * 60),
            lastBackupTime: fromEpochSecond(10),
            nextBackupTime: fromEpochSecond(1810),
        },
    );
    let detail = queryService::new(engine.clone()).getRepo(1).unwrap();
    assert_eq!(
        detail.autoBackupInterval,
        Some(duration::from_secs(30 * 60))
    );
    assert_eq!(detail.nextAutoBackupTime, Some(fromEpochSecond(1810)));
}

/* 职责实现 :
    验证格式化器不写终端，只返回行；且统计结果里必须带上"非磁盘实占"的说明。
*/
#[test]
fn 格式化只返回行且声明逻辑量() {
    let stats = repoStats {
        repoId: 1,
        versionCount: 2,
        fileCount: 3,
        logicalBytes: 250,
        largestVersionBytes: 150,
        multiVersionPaths: 1,
    };
    let lines = queryFormatter::formatRepoStats(&stats);
    assert!(!lines.is_empty());
    assert!(lines.iter().any(|l| l.contains("逻辑量")));
    assert!(lines.iter().any(|l| l.contains("chunk")));

    let empty: page<versionSummary> = page::new(1, 10, 0, vec![]);
    assert!(queryFormatter::formatVersions(&empty)
        .iter()
        .any(|l| l.contains("没有版本")));
}

/* 职责实现 :
    验证引擎交回**档位不够**的版本时，本层当场说清楚缺什么。
*/
#[test]
fn 引擎交回档位不够的版本时当场说清() {
    let engine = recordingEngine::new("queryService").withShallowMetaInfo(100);
    seedRepoRecord(&engine, 1, &[100]);
    seedIdentityRecord(&engine, 1, 100, epoch());
    let layer = queryService::new(engine.clone());
    match layer.getVersion(100) {
        Err(error::illegalState(msg)) => {
            assert!(msg.contains("META_INFO"));
            assert!(msg.contains("QueryMapper.getVersionMetaInfo"));
        }
        other => panic!("应报档位错误: {other:?}"),
    }
    assert!(matches!(layer.getRepoStats(1), Err(error::illegalState(_))));
}

/* 职责实现 :
    验证**对比用例的次序**：先验同仓，再各取快照（前 → 后），最后比对。
*/
#[test]
fn 对比先验同仓再按前后次序取快照() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[100, 101]);
    for (id, content) in [(100i64, "old"), (101i64, "new")] {
        testSupport::seedVersion(
            engine.mapper(),
            testSupport::versionRow {
                repoId: 1,
                versionId: id,
                generateTime: epoch(),
                targetPath: PathBuf::from("/tmp/repo1"),
                folderStructure: None,
                files: vec![fileWithChunks(
                    "a.txt",
                    content.len() as i64,
                    vec![content.to_string()],
                )],
            },
        );
    }
    let diff = queryService::new(engine.clone())
        .cmpVersionDiff(100, 101)
        .unwrap();

    assert_eq!(engine.calls.borrow().sameRepoChecks, vec!["100:101"]);
    assert_eq!(engine.calls.borrow().snapshotsRequested, vec![100, 101]);
    assert!(diff
        .files
        .iter()
        .any(|d| d.operation == fileOperation::contentChanged));
}

/* 职责实现 :
    验证跨仓时**在取快照之前**就抛出 —— 一份快照也不该取。
*/
#[test]
fn 跨仓对比在取快照之前就被拦下() {
    let engine = recordingEngine::new("queryService");
    seedRepoRecord(&engine, 1, &[100]);
    seedRepoRecord(&engine, 2, &[200]);
    seedIdentityRecord(&engine, 1, 100, epoch());
    seedIdentityRecord(&engine, 2, 200, epoch());
    let layer = queryService::new(engine.clone());
    assert!(matches!(
        layer.cmpVersionDiff(100, 200),
        Err(error::illegalArgument(_))
    ));
    assert!(engine.calls.borrow().snapshotsRequested.is_empty());
}

fn seedRepoRecord(engine: &recordingEngine, repoId: i64, versionIds: &[i64]) {
    testSupport::seedRepo(
        engine.mapper(),
        testSupport::repoRow {
            repoId,
            targetPath: Some(PathBuf::from(format!("/tmp/repo{repoId}"))),
            generateTime: epoch(),
            versionIds: versionIds.to_vec(),
        },
        pathStatus::reachable,
    );
}

fn seedIdentityRecord(
    engine: &recordingEngine,
    repoId: i64,
    versionId: i64,
    generateTime: instant,
) {
    testSupport::seedVersion(
        engine.mapper(),
        testSupport::versionRow {
            repoId,
            versionId,
            generateTime,
            targetPath: PathBuf::from(format!("/tmp/repo{repoId}")),
            folderStructure: None,
            files: Vec::new(),
        },
    );
}

fn seedMetaRecord(
    engine: &recordingEngine,
    versionId: i64,
    tree: Option<folderStructure>,
    files: Vec<file>,
) {
    testSupport::seedVersion(
        engine.mapper(),
        testSupport::versionRow {
            repoId: 1,
            versionId,
            generateTime: epoch(),
            targetPath: PathBuf::from("/tmp/repo1"),
            folderStructure: tree,
            files,
        },
    );
}

fn fileWithChunks(relativePath: &str, size: i64, chunks: Vec<String>) -> file {
    file::new(
        PathBuf::from(relativePath),
        size,
        epoch(),
        permissionSet::new(),
        Some("o".to_string()),
        Some("g".to_string()),
        chunks,
        1,
        1,
        1,
    )
}

fn folder(relativePath: &str, children: Vec<folderStructure>) -> folderStructure {
    folderStructure::new(
        PathBuf::from(relativePath),
        epoch(),
        permissionSet::new(),
        Some("o".to_string()),
        Some("g".to_string()),
        children,
    )
}

fn file(relativePath: &str, size: i64) -> file {
    file::new(
        PathBuf::from(relativePath),
        size,
        epoch(),
        permissionSet::new(),
        Some("o".to_string()),
        Some("g".to_string()),
        Vec::new(),
        1,
        1,
        1,
    )
}

#[allow(dead_code)]
fn keep(_: &Path) {}
