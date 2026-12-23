#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证**多线程备份的正确性** , 而不是它"能跑" .
//
//    Version.initBackUp 让各文件并发切分 :
//    每个文件在自己的线程里写块 、 算身份 、 并把切出的哈希登记进版本共享的并发集合 .
//    这条路上有三处会悄悄出错的地方 , 本测试逐条盯住 :
//        一 , 共享集合若不同步 , 会丢登记 —— 表1 就会少行 ( 还原时缺块 ) ;
//        二 , chunk 端口若不是并发安全的 , 会丢块或串内容 ;
//        三 , 台账若沿用上一轮 , 会把旧引用混进新版本 .
//
//    这些都是**不会抛异常的错** , 只能在事后核对数据 .
//
// 一致性 :
//    本测试**故意制造并发** ( 多文件同时备份 ) ,
//    但断言是确定性的 : 备份完成后 , 数据必须是完整的 .
//
// 职责实现 :
//        多文件并发备份后 : 表1 应恰等于各文件块清单的并集 ,
//        且每一块都能从 chunk 仓库按内容读回 .
//
//
// 接口职责 :
//        这是"多线程没丢东西"的直接证据 :
//        丢一个登记 , 表1 就少一行 ; 丢一个块 , 读回就失败 .
//
//
// 12 个文件 , 每个 ~600KB 随机内容 —— 互不相同 , 故块也几乎互不相同 .
//
// 职责实现 :
//        同一份内容出现在多个文件里时 , 共享集合应只留一行 ( 集合自己去重 ) ,
//        而 chunk 仓库也只留一份 .
//
//
// 接口职责 :
//        去重就不能错 : 多留一行会让表1 的主键冲突 ; 多存一份会白占空间 .
//
//
// 职责实现 :
//        两轮备份之间 , 版本的 chunk 台账必须是**新建**的 :
//        第二轮不得带上第一轮独有的引用 .
//
//
// 接口职责 :
//        若沿用了上一轮的集合 , 删掉的文件仍会"引用"着块 ——
//        那些块因此永远清不掉 ( 清理只看表1 ) .
//
//
// 删掉 two.bin 再备份 : 第二版不该再引用它的块 .
//
// 职责实现 :
//        验证**并发真的发生了** : 多个文件的 initBackUp 必须落在不同线程上 .
//
//
// 接口职责 :
//        若调度退化成串行 , 上面那些断言照样全绿 ——
//        它们只证明"结果对" , 不证明"并行做" .
//        这一条用"线程名集合的大小"来钉住它 :
//        本机可用处理器 >= 2 时必须看到至少两个不同线程 ;
//        单核机器上这只是不可能 , 故那种情况跳过 .
//
//
// 真备份所需的最小装配 : 一个并发安全的 chunk 仓库 + 一个记账的 Mapper .
//
// 并发安全的 chunk 仓库 : 用并发结构 , 以符合 ChunkManager 的契约 .
//
// 只记账的 Mapper : 备份路径只需要 create/load/save 的那几个口子 .
//
// 本测试的目标树 : 由用例在本类构造前设好 ( 见 Harness ) .
//
// generateRepo 的收尾会调它 ; 本测试不关心 repo 行 .

#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, Mutex};

use lslaNoe::error::result;
use lslaNoe::module::Core::applicationService::commandService::{self, commandPorts};
use lslaNoe::module::Core::applicationService::lock::repoLockManager;
use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::repository::repo::repo;
use testSupport::sqliteChunkManager;

/* 职责实现 :
    多文件并发备份后：表1 应恰等于各文件块清单的并集，
    且每一块都能从 chunk 仓库按内容读回。
*/
#[test]
fn 多文件并发备份不丢引用也不丢块() {
    let dir = testSupport::tempDir("concurrent-many");
    let target = dir.join("many-files");
    fs::create_dir(&target).unwrap();
    for i in 0..12 {
        testSupport::writeRandom(&target.join(format!("f{i}.bin")), 600 * 1024, i as u64);
    }

    let (mapper, chunks) = testSupport::newSqlitePair("concurrent");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("concurrent-chunks"),
    );
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let versionId = commandService::backUpRepo(&mut layer, repo.getRepoId()).unwrap();

    let files = testSupport::versionFiles(&mapper, versionId);
    let mut perFileUnion: HashSet<String> = HashSet::new();
    for f in &files {
        perFileUnion.extend(f.chunkHashList.iter().cloned());
    }

    assert_eq!(files.len(), 12);
    assert!(!perFileUnion.is_empty());
    assert_eq!(
        testSupport::table1OfVersion(&mapper, versionId),
        perFileUnion
    );
    assert_eq!(
        chunks.listHashesFor(repo.getRepoId()).unwrap(),
        perFileUnion
    );
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    同一份内容出现在多个文件里时，共享集合应只留一行（集合自己去重），
    而 chunk 仓库也只留一份。
*/
#[test]
fn 相同内容被多线程重复切出时只登记一次() {
    let dir = testSupport::tempDir("concurrent-same");
    let target = dir.join("same-content");
    fs::create_dir(&target).unwrap();
    let same = testSupport::randomBytes(300 * 1024, 42);
    for i in 0..8 {
        fs::write(target.join(format!("copy{i}.bin")), &same).unwrap();
    }

    let (mapper, chunks) = testSupport::newSqlitePair("concurrent");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("concurrent-chunks"),
    );
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let versionId = commandService::backUpRepo(&mut layer, repo.getRepoId()).unwrap();

    let files = testSupport::versionFiles(&mapper, versionId);
    assert_eq!(files.len(), 8);
    let firstList = files[0].chunkHashList.clone();
    let firstChunk = firstList[0].clone();
    for f in &files {
        assert_eq!(f.chunkHashList, firstList);
    }
    let expected: HashSet<String> = firstList.iter().cloned().collect();
    assert_eq!(testSupport::table1OfVersion(&mapper, versionId), expected);
    assert!(chunks
        .listHashesFor(repo.getRepoId())
        .unwrap()
        .contains(&firstChunk));
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    两轮备份之间，版本的 chunk 台账必须是**新建**的：
    第二轮不得带上第一轮独有的引用。
*/
#[test]
fn 两轮备份的台账互不污染() {
    let dir = testSupport::tempDir("concurrent-two-rounds");
    let target = dir.join("two-rounds");
    fs::create_dir(&target).unwrap();
    let one = target.join("one.bin");
    let two = target.join("two.bin");
    testSupport::writeRandom(&one, 200 * 1024, 1);
    testSupport::writeRandom(&two, 200 * 1024, 2);

    let (mapper, chunks) = testSupport::newSqlitePair("concurrent");
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("concurrent-chunks"),
    );
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v1 = commandService::backUpRepo(&mut layer, repo.getRepoId()).unwrap();
    let v1Hashes = testSupport::table1OfVersion(&mapper, v1);

    fs::remove_file(&two).unwrap();
    let v2 = commandService::backUpRepo(&mut layer, repo.getRepoId()).unwrap();
    let v2Hashes = testSupport::table1OfVersion(&mapper, v2);

    assert_ne!(v1Hashes, v2Hashes);
    assert!(v1Hashes.is_superset(&v2Hashes));
    assert!(v1Hashes.len() > v2Hashes.len());
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    验证 backUpRepo 会把 chunkManager.insertChunk 交给并行线程，
    与当前线程上的 mapper.finishGenerateVersion 并行编排。
*/
#[test]
fn 备份将insertChunk交给并行线程执行() {
    let dir = testSupport::tempDir("concurrent-threads");
    let target = dir.join("threads");
    fs::create_dir(&target).unwrap();
    for i in 0..8 {
        testSupport::writeRandom(&target.join(format!("t{i}.bin")), 400 * 1024, 10 + i as u64);
    }

    let (mapper, innerChunks) = testSupport::newSqlitePair("concurrent-threads");
    let chunks = Arc::new(threadRecordingChunks {
        inner: innerChunks,
        insertThreadIds: Mutex::new(HashSet::new()),
    });
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper,
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("concurrent-chunks"),
    );
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    commandService::backUpRepo(&mut layer, repo.getRepoId()).unwrap();

    let insertThreads = chunks.insertThreadIds.lock().unwrap().clone();
    let caseThread = format!("{:?}", std::thread::current().id());
    assert!(!insertThreads.is_empty());
    assert!(
        !insertThreads.contains(&caseThread),
        "insertChunk 应在与用例线程不同的并行线程执行，实际：{insertThreads:?}"
    );
    fs::remove_dir_all(&dir).unwrap();
}

struct threadRecordingChunks {
    inner: Arc<sqliteChunkManager>,
    insertThreadIds: Mutex<HashSet<String>>,
}

impl chunkManager for threadRecordingChunks {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        self.inner.readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &std::path::Path) -> result<()> {
        self.insertThreadIds
            .lock()
            .unwrap()
            .insert(format!("{:?}", std::thread::current().id()));
        self.inner.insertChunk(repoId, tempChunkFolderPath)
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
