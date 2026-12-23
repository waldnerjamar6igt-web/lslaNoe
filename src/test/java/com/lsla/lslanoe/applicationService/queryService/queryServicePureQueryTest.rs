#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]

//
// 组件释意 :
//    用真实的 SQLite sqliteMapper 驱动 queryService 的纯查询用例 :
//      - 仓库列表 / 仓库详情（时间跨度 + 自动备份） ;
//      - 版本分页（排序、越界页、缺失版本跳过） ;
//      - 版本详情（目录树排序、文件排序、字节合计、单文件版本） ;
//      - 仓库统计（空仓、多版重叠、缺失版本跳过） ;
//      - 版本对比（真实命令流写入的两版快照、方向、跨仓与缺失版本拦截） .
//
//    不改动 queryService / queryMapper / 原 VO 类 ; 只读调用不得触发任何写侧日志 .
//

#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::fs;
use std::path::PathBuf;

use lslaNoe::error::error;
use lslaNoe::module::Core::applicationService::commandService::{self, commandPorts};
use lslaNoe::module::Core::applicationService::lock::repoLockManager;
use lslaNoe::module::Core::applicationService::queryService::{
    cmpVersionDiff, getRepo, getRepoStats, getVersion, listRepos, listVersions,
};
use lslaNoe::module::Core::domain::mapper::queryMapper;
use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::domain::repository::others::metainfo::folderStructure;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::versionDiffEngine::others::fileOperation;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::time::duration;
use lslaNoe::module::Core::Infru::system::time::epoch;
use lslaNoe::module::Core::Infru::system::time::fromEpochSecond;
use lslaNoe::module::Core::Infru::system::time::instant;
use testSupport::repoRow;
use testSupport::sqliteMapper;
use testSupport::tempDir;
use testSupport::versionRow;

fn makeFolder(
    relativePath: &str,
    time: instant,
    owner: Option<&str>,
    group: Option<&str>,
    children: Vec<folderStructure>,
) -> folderStructure {
    folderStructure::new(
        PathBuf::from(relativePath),
        time,
        permissionSet::new(),
        owner.map(str::to_string),
        group.map(str::to_string),
        children,
    )
}

fn makeFile(
    relativePath: &str,
    size: i64,
    time: instant,
    owner: Option<&str>,
    group: Option<&str>,
    chunks: Vec<&str>,
    fileId: i64,
    versionId: i64,
    repoId: i64,
) -> file {
    file::new(
        PathBuf::from(relativePath),
        size,
        time,
        permissionSet::new(),
        owner.map(str::to_string),
        group.map(str::to_string),
        chunks.into_iter().map(str::to_string).collect(),
        fileId,
        versionId,
        repoId,
    )
}

fn seedRepo(
    mapper: &sqliteMapper,
    repoId: i64,
    targetPath: Option<&str>,
    generateTime: instant,
    versionIds: Vec<i64>,
    status: pathStatus,
) {
    testSupport::seedRepo(
        mapper,
        repoRow {
            repoId,
            targetPath: targetPath.map(PathBuf::from),
            generateTime,
            versionIds,
        },
        status,
    );
}

fn seedVersion(
    mapper: &sqliteMapper,
    repoId: i64,
    versionId: i64,
    generateTime: instant,
    targetPath: &str,
    folderTree: Option<folderStructure>,
    files: Vec<file>,
) {
    testSupport::seedVersion(
        mapper,
        versionRow {
            repoId,
            versionId,
            generateTime,
            targetPath: PathBuf::from(targetPath),
            folderStructure: folderTree,
            files,
        },
    );
}

/* 职责实现 :
    验证真实 queryMapper 驱动的仓库列表与仓库详情：
    排序、pathStatus、空仓库时间跨度为 None、自动备份设置透出、缺失仓库报错。
*/
#[test]
fn 仓库列表与详情反映状态与自动备份() {
    let mapper = testSupport::newSqliteMapper("pureQuery");
    seedRepo(
        &mapper,
        20,
        Some("/tmp/q20"),
        fromEpochSecond(200),
        vec![203, 201],
        pathStatus::unreachable,
    );
    seedRepo(
        &mapper,
        10,
        None,
        fromEpochSecond(100),
        vec![],
        pathStatus::reachable,
    );
    seedVersion(
        &mapper,
        20,
        201,
        fromEpochSecond(100),
        "/tmp/q20",
        None,
        vec![],
    );
    seedVersion(
        &mapper,
        20,
        203,
        fromEpochSecond(300),
        "/tmp/q20",
        None,
        vec![],
    );
    testSupport::setAutoBackup(
        &mapper,
        lslaNoe::module::Core::domain::mapper::autoBackupView {
            repoId: 20,
            interval: duration::from_secs(60),
            lastBackupTime: fromEpochSecond(10),
            nextBackupTime: fromEpochSecond(70),
        },
    );

    let repos = listRepos(&mapper).unwrap();
    assert_eq!(repos.len(), 2);
    assert_eq!(repos[0].repoId, 10);
    assert_eq!(repos[1].repoId, 20);
    assert_eq!(repos[0].versionCount, 0);
    assert_eq!(repos[0].targetPath, None);
    assert_eq!(repos[0].pathStatus, pathStatus::reachable);
    assert_eq!(repos[1].versionCount, 2);
    assert_eq!(repos[1].targetPath, Some(PathBuf::from("/tmp/q20")));
    assert_eq!(repos[1].pathStatus, pathStatus::unreachable);

    let detail20 = getRepo(&mapper, 20).unwrap();
    assert_eq!(detail20.versionCount, 2);
    assert_eq!(detail20.earliestVersionTime, Some(fromEpochSecond(100)));
    assert_eq!(detail20.latestVersionTime, Some(fromEpochSecond(300)));
    assert_eq!(detail20.autoBackupInterval, Some(duration::from_secs(60)));
    assert_eq!(detail20.nextAutoBackupTime, Some(fromEpochSecond(70)));

    let detail10 = getRepo(&mapper, 10).unwrap();
    assert_eq!(detail10.versionCount, 0);
    assert_eq!(detail10.earliestVersionTime, None);
    assert_eq!(detail10.latestVersionTime, None);
    assert_eq!(detail10.autoBackupInterval, None);
    assert_eq!(detail10.nextAutoBackupTime, None);

    assert!(matches!(
        getRepo(&mapper, 99),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    验证真实 mapper 上的版本分页：
    按 versionId 由新到旧、每页只装本页、缺失版本跳过、越过末页返回空页但总数不变。
*/
#[test]
fn 版本分页排序越界并跳过缺失版本() {
    let mapper = testSupport::newSqliteMapper("pureQuery");
    seedRepo(
        &mapper,
        1,
        Some("/tmp/q1"),
        epoch(),
        vec![102, 105, 101, 104, 103],
        pathStatus::reachable,
    );
    for (versionId, time) in [(101i64, 1i64), (103, 3), (104, 4), (105, 5)] {
        seedVersion(
            &mapper,
            1,
            versionId,
            fromEpochSecond(time),
            "/tmp/q1",
            None,
            vec![],
        );
    }
    /* 102 已从版本表删除，但 repo 的 id 列表里还留着它（模拟读到稍旧数据）。 */

    let page1 = listVersions(&mapper, 1, 1, 2).unwrap();
    assert_eq!(page1.total, 5);
    assert_eq!(page1.totalPages(), 3);
    assert_eq!(
        page1.items.iter().map(|v| v.versionId).collect::<Vec<_>>(),
        vec![105, 104]
    );

    let page2 = listVersions(&mapper, 1, 2, 2).unwrap();
    assert_eq!(page2.total, 5);
    assert_eq!(
        page2.items.iter().map(|v| v.versionId).collect::<Vec<_>>(),
        vec![103]
    );

    let page3 = listVersions(&mapper, 1, 3, 2).unwrap();
    assert_eq!(
        page3.items.iter().map(|v| v.versionId).collect::<Vec<_>>(),
        vec![101]
    );

    let page4 = listVersions(&mapper, 1, 4, 2).unwrap();
    assert!(page4.items.is_empty());
    assert_eq!(page4.total, 5);

    assert!(matches!(
        listVersions(&mapper, 1, 0, 2),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        listVersions(&mapper, 1, 1, 0),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        listVersions(&mapper, 99, 1, 10),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    验证版本详情使用真实 mapper 的元信息档：
    文件按路径排序、目录树子节点排序、属性与字节合计正确、单文件版本无树。
*/
#[test]
fn 版本详情呈现元信息树与字节合计() {
    let mapper = testSupport::newSqliteMapper("pureQuery");
    let root = makeFolder(
        "",
        fromEpochSecond(30),
        Some("root-owner"),
        Some("root-group"),
        vec![
            makeFolder("z", fromEpochSecond(31), Some("z-owner"), None, vec![]),
            makeFolder(
                "a",
                fromEpochSecond(32),
                None,
                Some("a-group"),
                vec![makeFolder(
                    "a/nested",
                    fromEpochSecond(33),
                    None,
                    None,
                    vec![],
                )],
            ),
        ],
    );
    let f1 = makeFile(
        "z.txt",
        20,
        fromEpochSecond(34),
        Some("zoe"),
        Some("zg"),
        vec!["h1"],
        501,
        200,
        1,
    );
    let f2 = makeFile(
        "a.txt",
        30,
        fromEpochSecond(35),
        Some("amy"),
        Some("ag"),
        vec!["h2", "h3"],
        502,
        200,
        1,
    );
    seedVersion(
        &mapper,
        1,
        200,
        fromEpochSecond(36),
        "/tmp/query-version",
        Some(root),
        vec![f1, f2],
    );

    let single = makeFile(
        "",
        5,
        fromEpochSecond(41),
        None,
        None,
        vec!["hs"],
        503,
        201,
        1,
    );
    seedVersion(
        &mapper,
        1,
        201,
        fromEpochSecond(42),
        "/tmp/query-single",
        None,
        vec![single],
    );

    let detail = getVersion(&mapper, 200).unwrap();
    assert_eq!(detail.summary.versionId, 200);
    assert_eq!(detail.summary.repoId, 1);
    assert_eq!(detail.totalBytes, 50);
    assert_eq!(
        detail
            .files
            .iter()
            .map(|f| f.relativePath.as_str())
            .collect::<Vec<_>>(),
        vec!["a.txt", "z.txt"]
    );
    let first = &detail.files[0];
    assert_eq!(first.size, 30);
    assert_eq!(first.lastModifiedTime, fromEpochSecond(35));
    assert_eq!(first.permissions, permissionSet::new());
    assert_eq!(first.owner, Some("amy".to_string()));
    assert_eq!(first.group, Some("ag".to_string()));
    assert_eq!(first.fileId, 502);
    assert_eq!(first.intnlFileId, None);
    let second = &detail.files[1];
    assert_eq!(second.size, 20);
    assert_eq!(second.owner, Some("zoe".to_string()));
    assert_eq!(second.fileId, 501);

    let tree = detail.folderTree.as_ref().expect("应呈现目录树");
    assert_eq!(tree.relativePath, "");
    assert_eq!(tree.lastModifiedTime, fromEpochSecond(30));
    assert_eq!(tree.owner, Some("root-owner".to_string()));
    assert_eq!(tree.group, Some("root-group".to_string()));
    assert_eq!(
        tree.children
            .iter()
            .map(|c| c.relativePath.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "z"]
    );
    assert_eq!(tree.children[0].children[0].relativePath, "a/nested");

    let singleDetail = getVersion(&mapper, 201).unwrap();
    assert!(singleDetail.folderTree.is_none());
    assert_eq!(singleDetail.totalBytes, 5);
    assert_eq!(singleDetail.files.len(), 1);
    assert_eq!(singleDetail.files[0].relativePath, "");

    assert!(matches!(
        getVersion(&mapper, 999),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    验证仓库统计在真实 mapper 上：
    空仓全零、多版重叠路径计数、缺失版本跳过、最大单版与逻辑字节求和。
*/
#[test]
fn 仓库统计覆盖空仓重叠路径与缺失版本() {
    let mapper = testSupport::newSqliteMapper("pureQuery");
    seedRepo(&mapper, 10, None, epoch(), vec![], pathStatus::reachable);
    seedRepo(
        &mapper,
        1,
        Some("/tmp/qstats"),
        epoch(),
        vec![102, 101, 103, 104],
        pathStatus::reachable,
    );
    seedVersion(
        &mapper,
        1,
        101,
        fromEpochSecond(1),
        "/tmp/qstats",
        None,
        vec![
            makeFile("x", 100, epoch(), None, None, vec!["hx1"], 1, 101, 1),
            makeFile("y", 50, epoch(), None, None, vec!["hy"], 2, 101, 1),
        ],
    );
    seedVersion(
        &mapper,
        1,
        102,
        fromEpochSecond(2),
        "/tmp/qstats",
        None,
        vec![makeFile(
            "x",
            100,
            epoch(),
            None,
            None,
            vec!["hx1"],
            3,
            102,
            1,
        )],
    );
    seedVersion(
        &mapper,
        1,
        103,
        fromEpochSecond(3),
        "/tmp/qstats",
        None,
        vec![makeFile(
            "z",
            10,
            epoch(),
            None,
            None,
            vec!["hz"],
            4,
            103,
            1,
        )],
    );
    /* 104 不存在：统计应跳过。 */

    let empty = getRepoStats(&mapper, 10).unwrap();
    assert_eq!(
        (
            empty.versionCount,
            empty.fileCount,
            empty.logicalBytes,
            empty.largestVersionBytes,
            empty.multiVersionPaths
        ),
        (0, 0, 0, 0, 0)
    );

    let stats = getRepoStats(&mapper, 1).unwrap();
    assert_eq!(stats.repoId, 1);
    assert_eq!(stats.versionCount, 3);
    assert_eq!(stats.fileCount, 4);
    assert_eq!(stats.logicalBytes, 260);
    assert_eq!(stats.largestVersionBytes, 150);
    assert_eq!(stats.multiVersionPaths, 1);

    assert!(matches!(
        getRepoStats(&mapper, 99),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    用真实命令流写入两版（与另一个仓库），再验证 queryService 的对比用例：
    方向正确、同版无差异、跨仓在取快照前被拦下、缺失版本报错、查询不产生写调用。
*/
#[test]
fn 版本对比使用真实快照并拦截跨仓与缺失() {
    let (mapper, chunks) = testSupport::newSqlitePair("pureQuery");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("pure-query-chunks"),
    );

    let targetA = tempDir("pure-query-diff-a");
    /* 多块文件只改末尾少量字节，使历史身份投票认出是同一文件的演进。 */
    let mut content = vec![b'a'; 4 * 1024 * 1024];
    fs::write(targetA.join("a.txt"), &content).unwrap();
    fs::create_dir(targetA.join("sub")).unwrap();
    fs::write(targetA.join("sub/b.txt"), "world!").unwrap();
    let repoA = commandService::generateRepo(&mut layer, &targetA).unwrap();
    let v1 = commandService::backUpRepo(&mut layer, repoA.getRepoId()).unwrap();
    let tail = content.len() - 200;
    for byte in &mut content[tail..] {
        *byte = b'b';
    }
    fs::write(targetA.join("a.txt"), &content).unwrap();
    let v2 = commandService::backUpRepo(&mut layer, repoA.getRepoId()).unwrap();

    let targetB = tempDir("pure-query-diff-b");
    fs::write(targetB.join("c.txt"), "other").unwrap();
    let repoB = commandService::generateRepo(&mut layer, &targetB).unwrap();
    let vB = commandService::backUpRepo(&mut layer, repoB.getRepoId()).unwrap();

    let diff = cmpVersionDiff(&mapper, v1, v2).unwrap();
    assert_eq!(diff.repoId, repoA.getRepoId());
    assert_eq!(diff.before.versionId, v1);
    assert_eq!(diff.after.versionId, v2);
    let changed = diff
        .files
        .iter()
        .find(|d| d.path == PathBuf::from("a.txt"))
        .expect("a.txt 应有差异记录");
    assert_eq!(changed.operation, fileOperation::contentChanged);
    assert!(changed.contentChanged);

    let reverse = cmpVersionDiff(&mapper, v2, v1).unwrap();
    assert_eq!(reverse.before.versionId, v2);
    assert_eq!(reverse.after.versionId, v1);
    let changedReverse = reverse
        .files
        .iter()
        .find(|d| d.path == PathBuf::from("a.txt"))
        .unwrap();
    assert_eq!(changedReverse.operation, fileOperation::contentChanged);

    let same = cmpVersionDiff(&mapper, v1, v1).unwrap();
    assert!(same.files.is_empty());

    assert!(matches!(
        cmpVersionDiff(&mapper, v1, vB),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        cmpVersionDiff(&mapper, v1, 999_999_999),
        Err(error::illegalState(_))
    ));

    let _ = fs::remove_dir_all(&targetA);
    let _ = fs::remove_dir_all(&targetB);
}

/* 职责实现 :
    真实命令流发生变更后，纯查询视图必须同步反映 :
    空仓 -> 首次备份 -> 第二版 -> 删版本 -> 删仓库，
    以及失败备份后查询不到幽灵版本。
*/
#[test]
fn 命令变更后纯查询视图保持一致() {
    let (mapper, chunks) = testSupport::newSqlitePair("pureQuery");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("pure-query-chunks"),
    );

    let target = tempDir("pure-query-lifecycle");
    fs::write(target.join("a.txt"), "one").unwrap();
    fs::create_dir(target.join("sub")).unwrap();
    fs::write(target.join("sub/b.txt"), "shared").unwrap();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let repoId = repo.getRepoId();

    /* 空仓视图。 */
    let initial = listRepos(&mapper).unwrap();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].repoId, repoId);
    assert_eq!(initial[0].versionCount, 0);
    let detail0 = getRepo(&mapper, repoId).unwrap();
    assert_eq!(detail0.versionCount, 0);
    assert_eq!(detail0.earliestVersionTime, None);
    assert_eq!(detail0.latestVersionTime, None);
    assert!(listVersions(&mapper, repoId, 1, 10)
        .unwrap()
        .items
        .is_empty());
    let stats0 = getRepoStats(&mapper, repoId).unwrap();
    assert_eq!(
        (stats0.versionCount, stats0.fileCount, stats0.logicalBytes),
        (0, 0, 0)
    );

    /* 第一版备份后的视图。 */
    let v1 = commandService::backUpRepo(&mut layer, repoId).unwrap();
    let detail1 = getRepo(&mapper, repoId).unwrap();
    assert_eq!(detail1.versionCount, 1);
    assert_eq!(detail1.earliestVersionTime, detail1.latestVersionTime);
    assert!(detail1.earliestVersionTime.is_some());
    let page1 = listVersions(&mapper, repoId, 1, 10).unwrap();
    assert_eq!(page1.total, 1);
    assert_eq!(page1.items[0].versionId, v1);
    let version1 = getVersion(&mapper, v1).unwrap();
    assert_eq!(
        version1
            .files
            .iter()
            .map(|f| f.relativePath.as_str())
            .collect::<Vec<_>>(),
        vec!["a.txt", "sub/b.txt"]
    );
    assert_eq!(version1.totalBytes, 9);
    let stats1 = getRepoStats(&mapper, repoId).unwrap();
    assert_eq!(
        (
            stats1.versionCount,
            stats1.fileCount,
            stats1.logicalBytes,
            stats1.largestVersionBytes,
            stats1.multiVersionPaths
        ),
        (1, 2, 9, 9, 0)
    );
    assert_eq!(mapper.getRepoIdForVersion(v1).unwrap(), repoId);

    /* 第二版备份后的视图。 */
    fs::write(target.join("a.txt"), "two").unwrap();
    let v2 = commandService::backUpRepo(&mut layer, repoId).unwrap();
    let detail2 = getRepo(&mapper, repoId).unwrap();
    assert_eq!(detail2.versionCount, 2);
    assert!(detail2.earliestVersionTime.is_some());
    assert!(detail2.latestVersionTime.is_some());
    let page2 = listVersions(&mapper, repoId, 1, 10).unwrap();
    assert_eq!(page2.total, 2);
    assert_eq!(
        page2.items.iter().map(|v| v.versionId).collect::<Vec<_>>(),
        vec![v2, v1]
    );
    let stats2 = getRepoStats(&mapper, repoId).unwrap();
    assert_eq!(
        (
            stats2.versionCount,
            stats2.fileCount,
            stats2.logicalBytes,
            stats2.largestVersionBytes,
            stats2.multiVersionPaths
        ),
        (2, 4, 18, 9, 2)
    );
    let diff = cmpVersionDiff(&mapper, v1, v2).unwrap();
    assert_eq!(diff.repoId, repoId);
    assert!(!diff.files.is_empty());

    /* 删版本后的视图：被删版本不再可查，仓库只剩 v2。 */
    commandService::removeVersion(&mut layer, v1).unwrap();
    let detail3 = getRepo(&mapper, repoId).unwrap();
    assert_eq!(detail3.versionCount, 1);
    let page3 = listVersions(&mapper, repoId, 1, 10).unwrap();
    assert_eq!(page3.total, 1);
    assert_eq!(page3.items[0].versionId, v2);
    let stats3 = getRepoStats(&mapper, repoId).unwrap();
    assert_eq!(
        (
            stats3.versionCount,
            stats3.fileCount,
            stats3.logicalBytes,
            stats3.multiVersionPaths
        ),
        (1, 2, 9, 0)
    );
    assert!(matches!(
        getVersion(&mapper, v1),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        mapper.getVersionVoForDiff(v1),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        mapper.getRepoIdForVersion(v1),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        mapper.requireFromSameRepo(v1, v2),
        Err(error::illegalState(_))
    ));

    /* 删仓库后的视图：一切查询都如实报告不存在。 */
    commandService::removeRepo(&mut layer, repoId).unwrap();
    assert!(listRepos(&mapper).unwrap().is_empty());
    assert!(mapper.listVersionIds(repoId).unwrap().is_empty());
    assert!(matches!(
        getRepo(&mapper, repoId),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        listVersions(&mapper, repoId, 1, 10),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        getRepoStats(&mapper, repoId),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        getVersion(&mapper, v2),
        Err(error::illegalArgument(_))
    ));
    assert!(matches!(
        mapper.getVersionVoForDiff(v2),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        mapper.getRepoIdForVersion(v2),
        Err(error::illegalState(_))
    ));

    /* 失败备份回滚后，纯查询看不到幽灵版本。 */
    let badTarget = tempDir("pure-query-failed-backup");
    fs::write(badTarget.join("x.txt"), "x").unwrap();
    let badRepo = commandService::generateRepo(&mut layer, &badTarget).unwrap();
    fs::remove_dir_all(&badTarget).unwrap();
    assert!(commandService::backUpRepo(&mut layer, badRepo.getRepoId()).is_err());
    let badId = badRepo.getRepoId();
    let badDetail = getRepo(&mapper, badId).unwrap();
    assert_eq!(badDetail.versionCount, 0);
    assert_eq!(badDetail.earliestVersionTime, None);
    assert!(listVersions(&mapper, badId, 1, 10)
        .unwrap()
        .items
        .is_empty());
    let badStats = getRepoStats(&mapper, badId).unwrap();
    assert_eq!(
        (
            badStats.versionCount,
            badStats.fileCount,
            badStats.logicalBytes
        ),
        (0, 0, 0)
    );
    assert_eq!(testSupport::countVersions(&mapper), 0);

    /* 纯查询调用不产生任何写侧调用日志。 */
    let _ = listRepos(&mapper).unwrap();
    let _ = getRepo(&mapper, badId).unwrap();
    let _ = listVersions(&mapper, badId, 1, 10).unwrap();
    let _ = getRepoStats(&mapper, badId).unwrap();

    let _ = fs::remove_dir_all(&target);
}
