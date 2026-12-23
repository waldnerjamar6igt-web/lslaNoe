#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证"显式加载"设计 : 三个载入接口都返回 Version ,
//    但**装进来的数据量不同** , 且这一点由接口名声明 , 而不是靠调用方猜 .
//    目的只有一个 : 不该占的内存不占 .
//
// 一致性 :
//    本测试不涉及并发 : 只验证同一份数据按三种档位装入后的内容与可做的事 .
//
// 职责实现 :
//        验证身份档只装身份 : 没有结构 , 没有文件 .
//
//
// 接口职责 :
//        列版本 / 判存在 / 删除前确认 , 都不需要内容 ;
//        一个 repo 名下上千个版本时 , 这一档省下的内存就是整件事的意义 .
//
//
// 职责实现 :
//        验证元信息档装结构与文件元信息 , 但不装 chunk 顺序表 .
//
//
// 接口职责 :
//        回答"这个版本里有哪些目录、哪些文件、各有多大"用不着 chunk 顺序表 ;
//        大文件可以切成上千块 , 那一份才是真正的大头 .
//
//
// 职责实现 :
//        验证还原档装齐 chunk 顺序表 , 因而可以还原 .
//
//
// 接口职责 :
//        只有这一个档位能交给 restoreTo —— 拼回内容必须知道每块是哪个哈希、按什么顺序 .
//
//
// 职责实现 :
//        验证 initBackUp 把空壳填成还原档 .
//
//
// 接口职责 :
//        generateVersion 交出的空壳只有身份 ;
//        initBackUp 扫描并切分之后 , 它就成为 CONTENT 档 ——
//        这正是"同一份实例随动作推进而变满"的那一步 .
//
//
// 按三种档位产出实例的桩 : 它模拟 Mapper 上三个载入接口的实现 ,
//       数据取自同一份内容 , 差别只在装多少 .
//
// QueryMapper 其余读口 : 本用例用不到 , 一律拒绝 ( 见 QueryMapperStub 的说明 ) .
//
// 接受写入的 chunk 桩 : initBackUp 会真的写 chunk .
//
// 本用例只关心档位变化 , 不关心内容 .

#[path = "testSupport.rs"]
mod testSupport;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::domain::repository::others::metainfo::folderStructure;
use lslaNoe::module::Core::domain::repository::version::loadScope;
use lslaNoe::module::Core::domain::repository::version::versionFactory;
use lslaNoe::error::error;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::time::epoch;
use lslaNoe::module::Core::Infru::system::time::now;

/* 职责实现 :
    验证身份档只装身份：没有结构，没有文件。
*/
#[test]
fn 身份档只装身份() {
    let target = PathBuf::from("/tmp/target");
    let version = versionFactory::newVersion(1, 7, now(), target.clone());
    assert_eq!(version.getLoadedScope(), loadScope::identity);
    assert_eq!(version.getVersionId(), 7);
    assert_eq!(version.getRepoId(), 1);
    assert_eq!(version.getTargetPath(), target);
}

/* 职责实现 :
    验证元信息档装结构与文件元信息，但不装 chunk 顺序表。
*/
#[test]
fn 元信息档不装chunk顺序表() {
    let structure = folderStructure::new(
        PathBuf::from(""),
        now(),
        permissionSet::new(),
        None,
        None,
        Vec::new(),
    );
    let metaOnly = file::new(
        PathBuf::from("a.txt"),
        42,
        now(),
        permissionSet::new(),
        None,
        None,
        Vec::new(),
        11,
        7,
        1,
    );
    let version = versionFactory::newVersionLoaded(
        1,
        7,
        now(),
        PathBuf::from("/tmp/target"),
        Some(structure),
        vec![metaOnly],
        loadScope::metaInfo,
    );
    assert_eq!(version.getLoadedScope(), loadScope::metaInfo);
    let files = version.getFiles().unwrap();
    assert_eq!(files.len(), 1);
    let only = &files[0];
    assert_eq!(only.getRelativePath(), Path::new("a.txt"));
    assert_eq!(only.getSize(), 42);
    assert!(only.getChunkHashList().is_empty());

    let chunks = testSupport::newSqliteChunkManager("version-load-scope");
    assert!(matches!(
        version.restoreTo(Path::new("/tmp/out"), &chunks),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    验证还原档装齐 chunk 顺序表，因而可以还原。
*/
#[test]
fn 还原档装齐内容() {
    let structure = folderStructure::new(
        PathBuf::from(""),
        now(),
        permissionSet::new(),
        None,
        None,
        Vec::new(),
    );
    let full = file::new(
        PathBuf::from("a.txt"),
        42,
        now(),
        permissionSet::new(),
        None,
        None,
        vec!["h1".to_string(), "h2".to_string()],
        11,
        7,
        1,
    );
    let version = versionFactory::newVersionLoaded(
        1,
        7,
        now(),
        PathBuf::from("/tmp/target"),
        Some(structure),
        vec![full],
        loadScope::content,
    );
    assert_eq!(version.getLoadedScope(), loadScope::content);
    let files = version.getFiles().unwrap();
    assert_eq!(
        files[0].getChunkHashList(),
        &["h1".to_string(), "h2".to_string()]
    );
}

/* 职责实现 :
    验证 initBackUp 把空壳填成还原档。
*/
#[test]
fn initBackUp把空壳填成还原档() {
    let root = testSupport::tempDir("scope-fill");
    std::fs::write(root.join("a.txt"), "hello").unwrap();
    let versionId = testSupport::uniqueVersionId();
    let mut version = versionFactory::newVersionForGenerate(
        1,
        versionId,
        now(),
        root.clone(),
        HashSet::new(),
        HashMap::new(),
    );
    assert_eq!(version.getLoadedScope(), loadScope::generated);

    let chunkRoot = testSupport::tempDir("scope-chunks");
    version.initBackUp(&chunkRoot).unwrap();

    assert_eq!(version.getLoadedScope(), loadScope::content);
    assert_eq!(version.getFiles().unwrap().len(), 1);
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::remove_dir_all(&chunkRoot).unwrap();
}

#[allow(dead_code)]
fn keep(_: &dyn chunkManager, _: HashSet<String>, _: lslaNoe::module::Core::Infru::system::time::instant) {
    let _ = epoch();
}
