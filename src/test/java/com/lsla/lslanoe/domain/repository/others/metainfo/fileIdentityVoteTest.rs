#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证**弹标判据本身** : "某个历史身份命中的块数 , 严格超过本文件块总数的一半" .
//    判错的后果很具体 :
//        判宽了 , 两个不相干的文件会被认成"同一文件的演进" , 历史身份失去意义 ;
//        判严了 , 同一文件的每次小改都会被当成新文件 , 身份识别永远接不上 .
//
//    **本测试只通过 initBackUp 验证** :
//    投票函数与切分函数都是 File 的内部实现 , 已被收为私有 ——
//    外部若还能直接调它们 , 就说明接口又漏了出来 .
//
// 一致性 :
//    单线程 ; 不涉及并发 .
//
// 职责实现 :
//        验证"块数多数命中同一旧身份"时 , 沿用该身份 —— 演进被认出的正例 .
//
//
// 职责实现 :
//        验证阈值是**严格大于 50%** : 恰好一半不足以认出演进 .
//
//
// 接口职责 :
//        原话写的是 "> 50 %" , 不是 ">= 50 %" .
//        半个文件像、半个文件不像 , 不该被判成同一文件的演进 .
//
//
// 职责实现 :
//        验证在多个候选身份之间取票数最高者 .
//
//
// 让 most 命中 3/4 , minor 命中 1/4 .
//
// 职责实现 :
//        验证一块也没命中时 , 取自身的 fileId —— 全新文件 .
//
//
// 职责实现 :
//        验证空文件无票可投 , 取自身 fileId .
//
//
// 一个必然切出多块的文件 ( ~12MB , 目标块长 256KB ) .
//
// 以空历史真备份一次 , 拿到真实块清单 ( 生产路径 , 不碰私有函数 ) .
//
// 把每块都指向同一个身份 .
//
// 带指定历史表真备份一次 , 交回判定出的内部身份 .
//
// 接受写入的 chunk 桩 : 备份会真的写块 , 故不能一律拒绝 .

#[path = "../../testSupport.rs"]
mod testSupport;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::time::epoch;

const fileId: i64 = 900;
const repoId: i64 = 1;
const oldIdentity: i64 = 42;

/* 一个必然切出多块的文件（内容定义切分，目标块长 256KB）。 */
fn multiChunkFile(dir: &Path) -> PathBuf {
    let mut body = String::new();
    for i in 0..180_000 {
        body.push_str(&format!("line-{i}-{}\n", "x".repeat(40)));
    }
    let file = dir.join("multi.bin");
    fs::write(&file, body).unwrap();
    file
}

fn chunksOf(file: &Path) -> Vec<String> {
    let chunkRoot = testSupport::tempDir("vote-chunks");
    let mut probe = newFile(file);
    probe
        .initBackUp(file, &HashSet::new(), &HashMap::new(), &chunkRoot)
        .unwrap();
    let hashes = probe.getChunkHashList().to_vec();
    fs::remove_dir_all(&chunkRoot).unwrap();
    hashes
}

fn tableForAllChunks(file: &Path, identity: i64) -> HashMap<String, HashSet<i64>> {
    let mut table = HashMap::new();
    for h in chunksOf(file) {
        table.insert(h, HashSet::from([identity]));
    }
    table
}

fn identityAfterBackup(file: &Path, table: &HashMap<String, HashSet<i64>>) -> i64 {
    let chunkRoot = testSupport::tempDir("vote-chunks");
    let mut target = newFile(file);
    target
        .initBackUp(file, &HashSet::new(), table, &chunkRoot)
        .unwrap();
    let identity = target.getIntnlFileId().unwrap();
    fs::remove_dir_all(&chunkRoot).unwrap();
    identity
}

fn newFile(file: &Path) -> file {
    file::new(
        PathBuf::from("multi.bin"),
        fs::metadata(file).unwrap().len() as i64,
        epoch(),
        permissionSet::new(),
        Some("o".to_string()),
        Some("g".to_string()),
        Vec::new(),
        fileId,
        testSupport::uniqueVersionId(),
        repoId,
    )
}

/* 职责实现 :
    验证"块数多数命中同一旧身份"时，沿用该身份 —— 演进被认出的正例。
*/
#[test]
fn 多数块命中旧身份时沿用旧身份() {
    let dir = testSupport::tempDir("vote-most");
    let file = multiChunkFile(&dir);
    assert_eq!(
        identityAfterBackup(&file, &tableForAllChunks(&file, oldIdentity)),
        oldIdentity
    );
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    验证阈值是**严格大于 50%**：恰好一半不足以认出演进。
*/
#[test]
fn 恰好一半时不为旧身份() {
    let dir = testSupport::tempDir("vote-half");
    let file = multiChunkFile(&dir);
    let chunks = chunksOf(&file);
    assert!(chunks.len() >= 4, "本机切分应给出不少于 4 块");

    let mut table = HashMap::new();
    for h in &chunks[..chunks.len() / 2] {
        table.insert(h.clone(), HashSet::from([oldIdentity]));
    }
    assert_eq!(table.len(), chunks.len() / 2);
    assert_eq!(identityAfterBackup(&file, &table), fileId);
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    验证在多个候选身份之间取票数最高者。
*/
#[test]
fn 多候选时取最高票() {
    let dir = testSupport::tempDir("vote-multi");
    let file = multiChunkFile(&dir);
    let chunks = chunksOf(&file);
    let other = 77;
    let mut table = HashMap::new();
    let most = chunks.len() * 3 / 4;
    for h in &chunks[..most] {
        table.insert(h.clone(), HashSet::from([oldIdentity]));
    }
    table.insert(chunks[chunks.len() - 1].clone(), HashSet::from([other]));
    assert_eq!(identityAfterBackup(&file, &table), oldIdentity);
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    验证一块也没命中时，取自身的 fileId —— 全新文件。
*/
#[test]
fn 无命中则为全新文件() {
    let dir = testSupport::tempDir("vote-none");
    let file = multiChunkFile(&dir);
    assert_eq!(identityAfterBackup(&file, &HashMap::new()), fileId);
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    验证空文件无票可投，取自身 fileId。
*/
#[test]
fn 空文件取自身身份() {
    let dir = testSupport::tempDir("vote-empty");
    let file = dir.join("empty.bin");
    fs::write(&file, b"").unwrap();
    let mut table = HashMap::new();
    table.insert("whatever".to_string(), HashSet::from([oldIdentity]));
    assert_eq!(identityAfterBackup(&file, &table), fileId);
    fs::remove_dir_all(&dir).unwrap();
}
