#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]

// 组件释意：
//    验证版本备份签名与加载范围：
//    - Version.initBackUp(tempChunkRoot) 不接收 chunkManager；
//    - File.initBackUp 仅把仓库尚无的 chunk 写入传入的 temp/<versionId>；
//    - ChunkManager.insertChunk 将临时目录写入存储；
//    - 覆盖目录型/单文件型目标，以及 GENERATED / IDENTITY / META / CONTENT 档位边界。
// 一致性：单线程测试。

#[path = "testSupport.rs"]
mod testSupport;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::repo::repo;
use lslaNoe::module::Core::domain::repository::repo::repoFactory;
use lslaNoe::module::Core::domain::repository::repo::repoType;
use lslaNoe::module::Core::domain::repository::version::loadScope;
use lslaNoe::module::Core::domain::repository::version::version;
use lslaNoe::module::Core::domain::repository::version::versionFactory;
use lslaNoe::error::error;
use lslaNoe::error::result;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::time::now;

/* 职责实现 :
    验证版本备份：Version.initBackUp(tempChunkRoot) 由调用方注入临时根目录，File 将仓库未知 chunk 写入 temp/<versionId>，ChunkManager.insertChunk 写入存储。
*/
#[test]
fn 备份把未知chunk写入临时目录并经insertChunk入库() {
    let root = testSupport::tempDir("backup-dir");
    fs::write(root.join("a.txt"), "hello").unwrap();
    fs::create_dir(root.join("sub")).unwrap();
    fs::write(root.join("sub/b.txt"), "world!").unwrap();

    let chunkManager = testSupport::newSqliteChunkManager("backup-sign");
    let versionId = testSupport::uniqueVersionId();
    let chunkRoot = testSupport::tempDir("backup-chunks");
    let mut version = versionFactory::newVersionForGenerate(
        1,
        versionId,
        now(),
        root.clone(),
        HashSet::new(),
        HashMap::new(),
    );

    version.initBackUp(&chunkRoot).unwrap();
    let tempChunkFolderPath = version.getTempChunkFolderPath();
    assert!(tempChunkFolderPath.is_dir());
    assert!(fs::read_dir(&tempChunkFolderPath).unwrap().next().is_some());
    chunkManager.insertChunk(1, &tempChunkFolderPath).unwrap();

    assert!(version.getFolderStructure().unwrap().is_some());
    let files = version.getFiles().unwrap();
    assert_eq!(files.len(), 2);
    for file in files {
        assert!(!file.getChunkHashList().is_empty());
        assert!(file.getIntnlFileId().is_some());
    }
    assert_eq!(
        contentOf(&chunkManager, 1, files, "a.txt"),
        b"hello".to_vec()
    );
    assert_eq!(
        contentOf(&chunkManager, 1, files, "sub/b.txt"),
        b"world!".to_vec()
    );
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&chunkRoot).unwrap();
}

fn contentOf(
    chunkManager: &testSupport::sqliteChunkManager,
    repoId: i64,
    files: &[file],
    relative: &str,
) -> Vec<u8> {
    let file = files
        .iter()
        .find(|f| f.getRelativePath() == Path::new(relative))
        .unwrap();
    let mut out = Vec::new();
    for hash in file.getChunkHashList() {
        out.extend_from_slice(&chunkManager.readChunk(repoId, hash).unwrap());
    }
    out
}

/* 职责实现 :
    验证空壳版本只装到身份档，且不许被当成装了内容。
*/
#[test]
fn 空壳版本只装到身份档() {
    let version = versionFactory::newVersion(1, 100, now(), PathBuf::from("/tmp/target"));
    assert_eq!(version.getLoadedScope(), loadScope::identity);
    assert!(matches!(
        version.getFolderStructure(),
        Err(error::illegalState(_))
    ));
    assert!(matches!(version.getFiles(), Err(error::illegalState(_))));
}

/* 职责实现 :
    验证元信息档的版本可以呈现内容，但不能拿去还原。
*/
#[test]
fn 元信息档可以呈现内容但不能还原() {
    let root = testSupport::tempDir("metainfo-scope");
    fs::write(root.join("a.txt"), "hello").unwrap();
    let chunks = testSupport::newSqliteChunkManager("metainfo-scope");
    let versionId = testSupport::uniqueVersionId();
    let chunkRoot = testSupport::tempDir("metainfo-chunks");
    let mut version = versionFactory::newVersionForGenerate(
        1,
        versionId,
        now(),
        root.clone(),
        HashSet::new(),
        HashMap::new(),
    );
    version.initBackUp(&chunkRoot).unwrap();

    let metaOnly: Vec<file> = version
        .getFiles()
        .unwrap()
        .iter()
        .map(|f| {
            file::new(
                f.getRelativePath().to_path_buf(),
                f.getSize(),
                f.getLastModifiedTime(),
                f.getPermissions().clone(),
                f.getOwner().map(|s| s.to_string()),
                f.getGroup().map(|s| s.to_string()),
                Vec::new(),
                f.getFileId(),
                f.getVersionId(),
                f.getRepoId(),
            )
        })
        .collect();
    let downgraded = versionFactory::newVersionLoaded(
        1,
        versionId,
        now(),
        root.clone(),
        version.getFolderStructure().unwrap().cloned(),
        metaOnly,
        loadScope::metaInfo,
    );
    assert_eq!(downgraded.getLoadedScope(), loadScope::metaInfo);
    assert_eq!(downgraded.getFiles().unwrap().len(), 1);
    assert!(downgraded.getFiles().unwrap()[0]
        .getChunkHashList()
        .is_empty());
    assert!(matches!(
        downgraded.restoreTo(&root.join("out"), &chunks),
        Err(error::illegalState(_))
    ));
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&chunkRoot).unwrap();
}

/* 职责实现 :
    验证单文件 repo 的版本能依现有接口还原到指定位置。
*/
#[test]
fn 单文件repo的版本可还原到指定位置() {
    let chunkManager = byteChunkManager;
    let chosen = testSupport::tempDir("single-file-restore");
    let repo = repoFactory::newRepo(
        1,
        Some(PathBuf::from("/a/b/notes.txt")),
        now(),
        Vec::new(),
        pathStatus::reachable,
    );
    assert_eq!(repo.getRepoType(), Some(repoType::file));

    let only = file::new(
        PathBuf::from(""),
        3,
        now(),
        permissionSet::new(),
        None,
        None,
        vec!["h-notes".to_string()],
        7,
        100,
        1,
    );
    let version = versionFactory::newVersionLoaded(
        1,
        100,
        now(),
        PathBuf::from("/tmp/target"),
        None,
        vec![only],
        loadScope::content,
    );
    assert_eq!(version.getFiles().unwrap().len(), 1);

    let outputRoot = repo.resolveOutputRoot(&chosen).unwrap();
    assert_eq!(outputRoot, chosen.join("notes.txt"));

    version.restoreTo(&outputRoot, &chunkManager).unwrap();

    assert!(outputRoot.is_file());
    assert_eq!(fs::read(&outputRoot).unwrap(), b"abc".to_vec());
    assert!(chosen.is_dir());
    let entries: Vec<PathBuf> = fs::read_dir(&chosen)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries, vec![outputRoot]);
    fs::remove_dir_all(&chosen).unwrap();
}

/* 职责实现 :
    一个只认固定内容的 chunk 储存端口。
*/
struct byteChunkManager;

impl chunkManager for byteChunkManager {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        Err(error::unsupportedOf("只读桩不写块"))
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        Ok(b"abc".to_vec())
    }

    fn insertChunk(&self, _repoId: i64, _tempChunkFolderPath: &Path) -> result<()> {
        Err(error::unsupportedOf("只读桩不写块"))
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        Err(error::unsupportedOf(format!(
            "只读桩不删块: {}",
            repo.getRepoId()
        )))
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        Err(error::unsupportedOf(format!("只读桩不删块: {repoId}")))
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        Ok(HashSet::from([format!("fixed-{repoId}")]))
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        Ok(HashMap::from([(
            format!("fixed-{repoId}"),
            b"abc".to_vec(),
        )]))
    }
}

#[allow(dead_code)]
fn keep(_: Arc<Mutex<HashMap<String, Vec<u8>>>>, _: version, _: repo) {}
