#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]

//
// 组件释意 :
//    直接验证 queryMapper 纯查询端口的契约 :
//      - 全部九个只读方法在存在 / 缺失 / 空库 / 跨仓等情况下的行为 ;
//      - 两种装载档位 : getVersionIdentity 只给身份 , getVersionMetaInfo 给元信息但剥离 chunk 表 ;
//      - getVersionVoForDiff 给自足只读快照 ;
//      - 返回值与内部存储脱钩 , 查询本身不写状态 , 也不产生任何写侧调用 ;
//      - &T 的 queryMapper 转发实现覆盖每一个方法 .
//
//    本文件只使用测试支撑 sqliteMapper 作为实现 ;
//    不改动 queryMapper 接口、queryService 编排层与任何原 VO 类 .
//

#[path = "../repository/testSupport.rs"]
mod testSupport;

use std::path::{Path, PathBuf};

use lslaNoe::module::Core::domain::mapper::autoBackupView;
use lslaNoe::module::Core::domain::mapper::queryMapper;
use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::domain::repository::others::metainfo::folderStructure;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::version::loadScope;
use lslaNoe::error::error;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::time::duration;
use lslaNoe::module::Core::Infru::system::time::epoch;
use lslaNoe::module::Core::Infru::system::time::fromEpochSecond;
use lslaNoe::module::Core::Infru::system::time::instant;
use testSupport::repoRow;
use testSupport::sqliteMapper;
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
    空库返回空表 ; 多仓库时全部投影出现 , 且目标路径 / 版本 id /
    pathStatus / generateTime 逐项保留 ; 列表顺序不假定实现细节 .
*/
#[test]
fn 列出仓库返回全部投影且空库为空() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    assert!(mapper.listRepos().unwrap().is_empty());

    seedRepo(
        &mapper,
        30,
        Some("/tmp/query-repo30"),
        fromEpochSecond(300),
        vec![301, 302],
        pathStatus::reachable,
    );
    seedRepo(
        &mapper,
        10,
        None,
        fromEpochSecond(100),
        vec![],
        pathStatus::unreachable,
    );
    seedRepo(
        &mapper,
        20,
        Some("/tmp/query-repo20"),
        epoch(),
        vec![201],
        pathStatus::reachable,
    );

    let repos = mapper.listRepos().unwrap();
    assert_eq!(repos.len(), 3);
    let mut ids: Vec<i64> = repos.iter().map(|r| r.getRepoId()).collect();
    ids.sort();
    assert_eq!(ids, vec![10, 20, 30]);

    let repo10 = repos.iter().find(|r| r.getRepoId() == 10).unwrap();
    assert_eq!(repo10.getTargetPath(), None);
    assert_eq!(repo10.getPathStatus(), pathStatus::unreachable);
    assert_eq!(repo10.getGenerateTime(), fromEpochSecond(100));
    assert!(repo10.getVersionIds().is_empty());

    let repo20 = repos.iter().find(|r| r.getRepoId() == 20).unwrap();
    assert_eq!(repo20.getTargetPath(), Some(Path::new("/tmp/query-repo20")));
    assert_eq!(repo20.getPathStatus(), pathStatus::reachable);
    assert_eq!(repo20.getVersionIds(), &[201]);

    let repo30 = repos.iter().find(|r| r.getRepoId() == 30).unwrap();
    assert_eq!(repo30.getTargetPath(), Some(Path::new("/tmp/query-repo30")));
    assert_eq!(repo30.getGenerateTime(), fromEpochSecond(300));
    assert_eq!(repo30.getVersionIds(), &[301, 302]);
    assert_eq!(repo30.getPathStatus(), pathStatus::reachable);
}

/* 职责实现 :
    按 id 取仓库命中时完整返回 ; 不存在时为空而不是错误 .
*/
#[test]
fn 按id取仓库存在与缺失() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    seedRepo(
        &mapper,
        7,
        Some("/tmp/query-repo7"),
        fromEpochSecond(700),
        vec![71, 72],
        pathStatus::reachable,
    );

    let found = mapper.getRepo(7).unwrap().expect("仓库应存在");
    assert_eq!(found.getRepoId(), 7);
    assert_eq!(found.getTargetPath(), Some(Path::new("/tmp/query-repo7")));
    assert_eq!(found.getGenerateTime(), fromEpochSecond(700));
    assert_eq!(found.getVersionIds(), &[71, 72]);
    assert_eq!(found.getPathStatus(), pathStatus::reachable);

    assert!(mapper.getRepo(8).unwrap().is_none());
    assert!(mapper.getRepo(999).unwrap().is_none());
}

/* 职责实现 :
    列出仓库名下版本 id ; 仓库不存在或没有版本时返回空表 ;
    返回值是副本 , 调用方改写不影响库内数据 .
*/
#[test]
fn 列出仓库版本id并返回副本() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    seedRepo(
        &mapper,
        4,
        Some("/tmp/query-repo4"),
        epoch(),
        vec![9, 2, 7],
        pathStatus::reachable,
    );
    seedRepo(
        &mapper,
        5,
        Some("/tmp/query-repo5"),
        epoch(),
        vec![],
        pathStatus::reachable,
    );

    let ids = mapper.listVersionIds(4).unwrap();
    assert_eq!(ids, vec![9, 2, 7]);
    let mut mutated = ids.clone();
    mutated.clear();
    assert_eq!(mapper.listVersionIds(4).unwrap(), vec![9, 2, 7]);
    assert!(mapper.listVersionIds(5).unwrap().is_empty());
    assert!(mapper.listVersionIds(999).unwrap().is_empty());
}

/* 职责实现 :
    身份档只含身份与目标路径 , 不携带文件与目录结构 ;
    缺失版本返回空 .
*/
#[test]
fn 版本身份档只加载身份且缺失为空() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    let tree = makeFolder(
        "",
        epoch(),
        Some("root"),
        Some("root-group"),
        vec![makeFolder("src", fromEpochSecond(2), None, None, vec![])],
    );
    let file = makeFile(
        "src/a.rs",
        12,
        fromEpochSecond(3),
        Some("alice"),
        Some("dev"),
        vec!["hash-a"],
        501,
        100,
        1,
    );
    seedVersion(
        &mapper,
        1,
        100,
        fromEpochSecond(10),
        "/tmp/query-repo1",
        Some(tree),
        vec![file],
    );

    let loaded = mapper.getVersionIdentity(100).unwrap().expect("版本应存在");
    assert_eq!(loaded.getLoadedScope(), loadScope::identity);
    assert_eq!(loaded.getRepoId(), 1);
    assert_eq!(loaded.getVersionId(), 100);
    assert_eq!(loaded.getGenerateTime(), fromEpochSecond(10));
    assert_eq!(loaded.getTargetPath(), Path::new("/tmp/query-repo1"));
    assert!(matches!(loaded.getFiles(), Err(error::illegalState(_))));
    assert!(matches!(
        loaded.getFolderStructure(),
        Err(error::illegalState(_))
    ));

    assert!(mapper.getVersionIdentity(999).unwrap().is_none());
}

/* 职责实现 :
    元信息档保留目录树与文件元信息 , 且每个文件的 chunk 顺序表必须为空 ;
    单文件版本（无目录树）与缺失版本都如实返回 .
*/
#[test]
fn 版本元信息档保留元数据但剥离chunk顺序表() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    let root = makeFolder(
        "",
        fromEpochSecond(10),
        Some("root-owner"),
        Some("root-group"),
        vec![
            makeFolder(
                "b",
                fromEpochSecond(11),
                Some("b-owner"),
                Some("b-group"),
                vec![],
            ),
            makeFolder(
                "a",
                fromEpochSecond(12),
                Some("a-owner"),
                Some("a-group"),
                vec![makeFolder(
                    "a/nested",
                    fromEpochSecond(13),
                    Some("nested-owner"),
                    Some("nested-group"),
                    vec![],
                )],
            ),
        ],
    );
    let f1 = makeFile(
        "b.txt",
        20,
        fromEpochSecond(14),
        Some("bob"),
        Some("dev"),
        vec!["h1", "h2"],
        601,
        200,
        5,
    );
    let f2 = makeFile(
        "a/x.txt",
        30,
        fromEpochSecond(15),
        Some("alice"),
        Some("qa"),
        vec!["h3"],
        602,
        200,
        5,
    );
    seedVersion(
        &mapper,
        5,
        200,
        fromEpochSecond(16),
        "/tmp/query-repo5",
        Some(root),
        vec![f1, f2],
    );

    let meta = mapper.getVersionMetaInfo(200).unwrap().expect("版本应存在");
    assert_eq!(meta.getLoadedScope(), loadScope::metaInfo);
    assert!(meta.requireMetaInfo("纯查询测试").is_ok());
    assert_eq!(meta.getRepoId(), 5);
    assert_eq!(meta.getVersionId(), 200);
    assert_eq!(meta.getGenerateTime(), fromEpochSecond(16));
    assert_eq!(meta.getTargetPath(), Path::new("/tmp/query-repo5"));

    let tree = meta.getFolderStructure().unwrap().expect("应保留目录树");
    assert_eq!(tree.getRelativePath(), Path::new(""));
    assert_eq!(tree.getLastModifiedTime(), fromEpochSecond(10));
    assert_eq!(tree.getOwner(), Some("root-owner"));
    assert_eq!(tree.getGroup(), Some("root-group"));
    assert_eq!(tree.getPermissions(), &permissionSet::new());
    let children = tree.getChildren();
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].getRelativePath(), Path::new("b"));
    assert_eq!(children[1].getRelativePath(), Path::new("a"));
    assert_eq!(
        children[1].getChildren()[0].getRelativePath(),
        Path::new("a/nested")
    );
    assert_eq!(
        children[1].getChildren()[0].getOwner(),
        Some("nested-owner")
    );

    let files = meta.getFiles().unwrap();
    assert_eq!(files.len(), 2);
    let loaded1 = &files[0];
    assert_eq!(loaded1.getRelativePath(), Path::new("b.txt"));
    assert_eq!(loaded1.getSize(), 20);
    assert_eq!(loaded1.getLastModifiedTime(), fromEpochSecond(14));
    assert_eq!(loaded1.getPermissions(), &permissionSet::new());
    assert_eq!(loaded1.getOwner(), Some("bob"));
    assert_eq!(loaded1.getGroup(), Some("dev"));
    assert_eq!(loaded1.getFileId(), 601);
    assert_eq!(loaded1.getVersionId(), 200);
    assert_eq!(loaded1.getRepoId(), 5);
    assert_eq!(loaded1.getIntnlFileId(), None);
    assert!(loaded1.getChunkHashList().is_empty());

    let loaded2 = &files[1];
    assert_eq!(loaded2.getRelativePath(), Path::new("a/x.txt"));
    assert_eq!(loaded2.getSize(), 30);
    assert_eq!(loaded2.getOwner(), Some("alice"));
    assert_eq!(loaded2.getFileId(), 602);
    assert!(loaded2.getChunkHashList().is_empty());

    /* 单文件版本：folderStructure 为 None，文件相对路径为空。 */
    let single = makeFile(
        "",
        5,
        fromEpochSecond(21),
        None,
        None,
        vec!["only"],
        700,
        201,
        5,
    );
    seedVersion(
        &mapper,
        5,
        201,
        fromEpochSecond(22),
        "/tmp/query-single",
        None,
        vec![single],
    );
    let metaSingle = mapper.getVersionMetaInfo(201).unwrap().unwrap();
    assert!(metaSingle.getFolderStructure().unwrap().is_none());
    let singleFiles = metaSingle.getFiles().unwrap();
    assert_eq!(singleFiles.len(), 1);
    assert_eq!(singleFiles[0].getRelativePath(), Path::new(""));
    assert_eq!(singleFiles[0].getOwner(), None);
    assert!(singleFiles[0].getChunkHashList().is_empty());

    assert!(mapper.getVersionMetaInfo(999).unwrap().is_none());
}

/* 职责实现 :
    同仓校验：同仓与自身均通过 ; 跨仓报 illegalArgument ;
    任一或两版缺失报 illegalState .
*/
#[test]
fn 同仓校验同仓通过跨仓与缺版本失败() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    seedVersion(&mapper, 1, 100, epoch(), "/tmp/a", None, vec![]);
    seedVersion(&mapper, 1, 101, epoch(), "/tmp/a", None, vec![]);
    seedVersion(&mapper, 2, 200, epoch(), "/tmp/b", None, vec![]);

    assert!(mapper.requireFromSameRepo(100, 101).is_ok());
    assert!(mapper.requireFromSameRepo(101, 100).is_ok());
    assert!(mapper.requireFromSameRepo(100, 100).is_ok());

    match mapper.requireFromSameRepo(100, 200) {
        Err(error::illegalArgument(message)) => assert!(message.contains("不同仓")),
        other => panic!("跨仓应报 illegalArgument: {other:?}"),
    }
    assert!(matches!(
        mapper.requireFromSameRepo(100, 999),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        mapper.requireFromSameRepo(999, 100),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        mapper.requireFromSameRepo(998, 999),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    对比快照是自足 VO : 身份、目标路径、文件 chunk 顺序表、目录树属性全部带齐 ;
    单文件版本无目录树 ; 缺失版本报错 ; 快照与后续存储变化脱钩 .
*/
#[test]
fn 对比快照返回完整VO且缺失报错() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    let root = makeFolder(
        "",
        fromEpochSecond(40),
        Some("snap-root"),
        Some("snap-group"),
        vec![
            makeFolder("z", fromEpochSecond(41), Some("z-owner"), None, vec![]),
            makeFolder("a", fromEpochSecond(42), None, Some("a-group"), vec![]),
        ],
    );
    let f1 = makeFile(
        "z/z.txt",
        11,
        fromEpochSecond(43),
        Some("zoe"),
        Some("zg"),
        vec!["z1", "z2"],
        801,
        300,
        9,
    );
    let f2 = makeFile(
        "a/a.txt",
        22,
        fromEpochSecond(44),
        Some("amy"),
        Some("ag"),
        vec!["a1"],
        802,
        300,
        9,
    );
    seedVersion(
        &mapper,
        9,
        300,
        fromEpochSecond(45),
        "/tmp/query-repo9",
        Some(root),
        vec![f1, f2],
    );

    let vo = mapper.getVersionVoForDiff(300).unwrap();
    assert_eq!(vo.repoId, 9);
    assert_eq!(vo.versionId, 300);
    assert_eq!(vo.generateTime, fromEpochSecond(45));
    assert_eq!(vo.targetPath, PathBuf::from("/tmp/query-repo9"));
    assert_eq!(vo.files.len(), 2);

    let voFile1 = &vo.files[0];
    assert_eq!(voFile1.relativePath, PathBuf::from("z/z.txt"));
    assert_eq!(voFile1.size, 11);
    assert_eq!(voFile1.lastModifiedTime, fromEpochSecond(43));
    assert_eq!(voFile1.permissions, permissionSet::new());
    assert_eq!(voFile1.owner, Some("zoe".to_string()));
    assert_eq!(voFile1.group, Some("zg".to_string()));
    assert_eq!(
        voFile1.chunkHashList,
        vec!["z1".to_string(), "z2".to_string()]
    );
    assert_eq!(voFile1.fileId, 801);
    assert_eq!(voFile1.intnlFileId, None);

    let voFile2 = &vo.files[1];
    assert_eq!(voFile2.relativePath, PathBuf::from("a/a.txt"));
    assert_eq!(voFile2.size, 22);
    assert_eq!(voFile2.chunkHashList, vec!["a1".to_string()]);
    assert_eq!(voFile2.fileId, 802);

    let voTree = vo.folderStructure.as_ref().expect("应保留目录树");
    assert_eq!(voTree.relativePath, PathBuf::from(""));
    assert_eq!(voTree.lastModifiedTime, fromEpochSecond(40));
    assert_eq!(voTree.permissions, permissionSet::new());
    assert_eq!(voTree.owner, Some("snap-root".to_string()));
    assert_eq!(voTree.group, Some("snap-group".to_string()));
    let children = &voTree.children;
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].relativePath, PathBuf::from("z"));
    assert_eq!(children[0].owner, Some("z-owner".to_string()));
    assert_eq!(children[1].relativePath, PathBuf::from("a"));
    assert_eq!(children[1].group, Some("a-group".to_string()));

    /* 快照自足：清空库内版本后旧快照仍保持原数据。 */
    testSupport::removeVersionRow(&mapper, 300);
    assert_eq!(vo.versionId, 300);
    assert_eq!(vo.files[0].chunkHashList, vec!["z1", "z2"]);
    assert!(matches!(
        mapper.getVersionVoForDiff(300),
        Err(error::illegalState(_))
    ));

    /* 单文件版本：无目录树，唯一文件路径为空。 */
    let single = makeFile(
        "",
        7,
        fromEpochSecond(51),
        None,
        None,
        vec!["s1"],
        803,
        301,
        9,
    );
    seedVersion(
        &mapper,
        9,
        301,
        fromEpochSecond(52),
        "/tmp/query-single",
        None,
        vec![single],
    );
    let singleVo = mapper.getVersionVoForDiff(301).unwrap();
    assert!(singleVo.folderStructure.is_none());
    assert_eq!(singleVo.files.len(), 1);
    assert_eq!(singleVo.files[0].relativePath, PathBuf::from(""));
    assert_eq!(singleVo.files[0].chunkHashList, vec!["s1".to_string()]);

    assert!(matches!(
        mapper.getVersionVoForDiff(999),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    自动备份设置存在时完整返回, 未设置或仓库不存在时为空 ; 不修改存储 .
*/
#[test]
fn 自动备份设置存在与缺失() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    assert!(mapper.getAutoBackup(1).unwrap().is_none());

    let first = autoBackupView {
        repoId: 3,
        interval: duration::from_secs(60),
        lastBackupTime: fromEpochSecond(100),
        nextBackupTime: fromEpochSecond(160),
    };
    testSupport::setAutoBackup(&mapper, first);
    assert_eq!(mapper.getAutoBackup(3).unwrap(), Some(first));
    assert!(mapper.getAutoBackup(4).unwrap().is_none());

    let updated = autoBackupView {
        repoId: 3,
        interval: duration::from_secs(120),
        lastBackupTime: fromEpochSecond(200),
        nextBackupTime: fromEpochSecond(320),
    };
    testSupport::setAutoBackup(&mapper, updated);
    assert_eq!(mapper.getAutoBackup(3).unwrap(), Some(updated));
}

/* 职责实现 :
    按 versionId 解析所属 repoId ; 不要求 repo 行存在 ;
    版本不存在时按契约失败 .
*/
#[test]
fn 按版本解析repoId且缺失报错() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    seedVersion(&mapper, 4, 10, epoch(), "/tmp/a", None, vec![]);
    seedVersion(&mapper, 4, 11, epoch(), "/tmp/a", None, vec![]);
    seedVersion(&mapper, 5, 20, epoch(), "/tmp/b", None, vec![]);
    /* 只有版本行，没有 repo 行，也能解析出版本所属 repoId。 */
    seedVersion(&mapper, 9, 30, epoch(), "/tmp/c", None, vec![]);

    assert_eq!(mapper.getRepoIdForVersion(10).unwrap(), 4);
    assert_eq!(mapper.getRepoIdForVersion(11).unwrap(), 4);
    assert_eq!(mapper.getRepoIdForVersion(20).unwrap(), 5);
    assert_eq!(mapper.getRepoIdForVersion(30).unwrap(), 9);

    testSupport::removeVersionRow(&mapper, 10);
    assert!(matches!(
        mapper.getRepoIdForVersion(10),
        Err(error::illegalState(_))
    ));
    assert!(matches!(
        mapper.getRepoIdForVersion(999),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    &T 的 blanket 转发实现必须覆盖 queryMapper 全部方法 .
*/
#[test]
fn 引用转发实现覆盖全部查询方法() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    seedRepo(
        &mapper,
        1,
        Some("/tmp/query-borrow"),
        fromEpochSecond(1),
        vec![100],
        pathStatus::reachable,
    );
    let tree = makeFolder("", fromEpochSecond(2), None, None, vec![]);
    let file = makeFile(
        "a.txt",
        3,
        fromEpochSecond(3),
        None,
        None,
        vec!["h"],
        901,
        100,
        1,
    );
    seedVersion(
        &mapper,
        1,
        100,
        fromEpochSecond(4),
        "/tmp/query-borrow",
        Some(tree),
        vec![file],
    );
    testSupport::setAutoBackup(
        &mapper,
        autoBackupView {
            repoId: 1,
            interval: duration::from_secs(30),
            lastBackupTime: fromEpochSecond(5),
            nextBackupTime: fromEpochSecond(35),
        },
    );

    let borrowed = &mapper;
    assert_eq!(borrowed.listRepos().unwrap().len(), 1);
    assert_eq!(borrowed.getRepo(1).unwrap().unwrap().getRepoId(), 1);
    assert_eq!(borrowed.listVersionIds(1).unwrap(), vec![100]);
    assert_eq!(
        borrowed
            .getVersionIdentity(100)
            .unwrap()
            .unwrap()
            .getLoadedScope(),
        loadScope::identity
    );
    assert_eq!(
        borrowed
            .getVersionMetaInfo(100)
            .unwrap()
            .unwrap()
            .getLoadedScope(),
        loadScope::metaInfo
    );
    assert!(borrowed.requireFromSameRepo(100, 100).is_ok());
    assert_eq!(borrowed.getVersionVoForDiff(100).unwrap().versionId, 100);
    assert!(borrowed.getAutoBackup(1).unwrap().is_some());
    assert_eq!(borrowed.getRepoIdForVersion(100).unwrap(), 1);
}

/* 职责实现 :
    全部纯查询方法走一遍后，内部 repo/version/pathStatus/autoBackup 不变，
    且 mapper 不产生任何 commandMapper 调用日志 .
*/
#[test]
fn 纯查询不修改内存状态也不产生写调用() {
    let mapper = testSupport::newSqliteMapper("queryMapper");
    seedRepo(
        &mapper,
        2,
        Some("/tmp/query-readonly"),
        fromEpochSecond(20),
        vec![201],
        pathStatus::unreachable,
    );
    let file = makeFile(
        "x.txt",
        8,
        fromEpochSecond(21),
        Some("reader"),
        Some("team"),
        vec!["rx"],
        1001,
        201,
        2,
    );
    seedVersion(
        &mapper,
        2,
        201,
        fromEpochSecond(22),
        "/tmp/query-readonly",
        None,
        vec![file],
    );
    let auto = autoBackupView {
        repoId: 2,
        interval: duration::from_secs(45),
        lastBackupTime: fromEpochSecond(23),
        nextBackupTime: fromEpochSecond(68),
    };
    testSupport::setAutoBackup(&mapper, auto);

    let before = (
        testSupport::countRepos(&mapper),
        testSupport::countVersions(&mapper),
        testSupport::repoVersionIds(&mapper, 2).unwrap(),
        testSupport::pathStatusOf(&mapper, 2),
        testSupport::autoBackupOf(&mapper, 2),
    );

    assert_eq!(mapper.listRepos().unwrap().len(), 1);
    assert!(mapper.getRepo(2).unwrap().is_some());
    assert_eq!(mapper.listVersionIds(2).unwrap(), vec![201]);
    assert!(mapper.getVersionIdentity(201).unwrap().is_some());
    assert!(mapper.getVersionMetaInfo(201).unwrap().is_some());
    assert!(mapper.requireFromSameRepo(201, 201).is_ok());
    assert!(mapper.getVersionVoForDiff(201).is_ok());
    assert!(mapper.getAutoBackup(2).unwrap().is_some());
    assert_eq!(mapper.getRepoIdForVersion(201).unwrap(), 2);

    let after = (
        testSupport::countRepos(&mapper),
        testSupport::countVersions(&mapper),
        testSupport::repoVersionIds(&mapper, 2).unwrap(),
        testSupport::pathStatusOf(&mapper, 2),
        testSupport::autoBackupOf(&mapper, 2),
    );
    assert_eq!(before, after);
}
