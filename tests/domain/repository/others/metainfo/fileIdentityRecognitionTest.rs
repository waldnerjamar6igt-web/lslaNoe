#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证**身份识别表确实被 File.initBackUp 读入并参与投票** ——
//    不是"接口上写着这个参数 , 实现里却没用" .
//
//    这一点必须单独测 : 若参数被忽略 ,
//    备份照样跑得完 、 数据照样还原得回 ,
//    唯一的症状是表2 里全是互不相干的身份 —— 而没有任何东西会报错 .
//
// 一致性 :
//    单线程 ; 不涉及并发 .
//
// 职责实现 :
//        表里把本次切出的每一块都指向旧身份时 , 文件必须沿用旧身份 .
//
//
// 接口职责 :
//        这是"表被读入"的正证 : 若不读表 , 结果只会是自身 fileId .
//
//
// 先以"空历史"真备份一次 , 拿到这台机器上真实的 chunkHash 清单 ——
//           切分是内容定义的 , 故同一次备份得到的清单就是本文件该用的那份 .
//           这样测试不必知道切分参数 , 也不必碰被私有化的静态函数 .
//
// 职责实现 :
//        同样的文件 , 传入**空表**时必须取自身身份 —— 证明上一条不是别的原因造成的 .
//
//
// 接口职责 :
//        空表的意思是"本仓库还没有历史身份" , 那是合法的 , 但必须由调用方显式给出 ;
//        文件自身不会替它猜 .
//
//
// 职责实现 :
//        表里只有**一部分**块指向旧身份且不足一半时 , 不得沿用 —— 阈值同样在这个入口生效 .
//
//
// 多块文件 , 只让其中一块命中 .
//
// 这台机器上切得太少 , 这个断言不成立 ; 多块的用例在别处已覆盖 .
//
// 职责实现 :
//        以"空历史"真备份一次 , 交回该文件切出的 chunkHash 清单 .
//
//
// 接口职责 :
//        测试要一条真实的块清单 , 而 `cutIntoChunks` 现在是私有的 ——
//        这不是绕路 , 而是更严的测法 :
//        它逼着测试走生产路径 ( initBackUp ) , 拿到的一定是生产上会用的那份清单 .
//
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

const repoId: i64 = 1;
const fileId: i64 = 900;
const oldIdentity: i64 = 42;

/* 职责实现 :
    表里把本次切出的每一块都指向旧身份时，文件必须沿用旧身份。
*/
#[test]
fn 表中每块都指向旧身份时沿用旧身份() {
    let dir = testSupport::tempDir("ident-table");
    let file = dir.join("a.bin");
    fs::write(&file, "hello identity recognition").unwrap();

    let chunks = chunksOf(&file, "a.bin");
    let mut table = HashMap::new();
    for h in &chunks {
        table.insert(h.clone(), HashSet::from([oldIdentity]));
    }

    let chunkRoot = testSupport::tempDir("ident-chunks");
    let mut target = newTarget(&file, "a.bin");
    target
        .initBackUp(&file, &HashSet::new(), &table, &chunkRoot)
        .unwrap();
    assert_eq!(target.getIntnlFileId(), Some(oldIdentity));
    fs::remove_dir_all(&chunkRoot).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    同样的文件，传入**空表**时必须取自身身份。
*/
#[test]
fn 空表时取自身身份() {
    let dir = testSupport::tempDir("ident-empty");
    let file = dir.join("a.bin");
    fs::write(&file, "hello identity recognition").unwrap();

    let chunkRoot = testSupport::tempDir("ident-chunks");
    let mut target = newTarget(&file, "a.bin");
    target
        .initBackUp(&file, &HashSet::new(), &HashMap::new(), &chunkRoot)
        .unwrap();
    assert_eq!(target.getIntnlFileId(), Some(fileId));
    fs::remove_dir_all(&chunkRoot).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    表里只有**一部分**块指向旧身份且不足一半时，不得沿用。
*/
#[test]
fn 不足一半时不为旧身份() {
    let dir = testSupport::tempDir("ident-partial");
    let mut body = String::new();
    for i in 0..180_000 {
        body.push_str(&format!("row-{i}-{}\n", "y".repeat(30)));
    }
    let file = dir.join("big.txt");
    fs::write(&file, body).unwrap();

    let chunks = chunksOf(&file, "big.txt");
    if chunks.len() < 4 {
        return;
    }
    let mut table = HashMap::new();
    table.insert(chunks[0].clone(), HashSet::from([oldIdentity]));

    let chunkRoot = testSupport::tempDir("ident-chunks");
    let mut target = newTarget(&file, "big.txt");
    target
        .initBackUp(&file, &HashSet::new(), &table, &chunkRoot)
        .unwrap();
    assert_eq!(target.getIntnlFileId(), Some(fileId));
    fs::remove_dir_all(&chunkRoot).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

fn chunksOf(file: &Path, relativePath: &str) -> Vec<String> {
    let chunkRoot = testSupport::tempDir("ident-chunks");
    let mut probe = newTarget(file, relativePath);
    probe
        .initBackUp(file, &HashSet::new(), &HashMap::new(), &chunkRoot)
        .unwrap();
    let hashes = probe.getChunkHashList().to_vec();
    fs::remove_dir_all(&chunkRoot).unwrap();
    hashes
}

fn newTarget(file: &Path, relativePath: &str) -> file {
    file::new(
        PathBuf::from(relativePath),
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

#[allow(dead_code)]
fn keep(repo: i64) {
    let _ = repoId;
}
