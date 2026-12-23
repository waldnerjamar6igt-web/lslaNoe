#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证 cmpDiff 的口径 :
//        一 , **intnlFileId 相同 = 同一个文件** , 路径只是它的属性 ;
//        二 , 因此四类操作 : 移动 ( 改名 / 换目录 ) , 内容改变 , 删除消失 , 新增 ;
//        三 , **文件身份不同 , 哪怕同路径 , 也是删一条 + 增一条** ;
//        四 , **文件夹只判有 / 没有** : 不判迁移 , 不比属性 ;
//        五 , 未变的文件不出记录 , 只进总账 .
//
// 一致性 :
//    本测试只驱动纯函数 , 不涉及并发 .
//
// 职责实现 :
//        验证同一路径、同一身份、内容变 → CONTENT_CHANGED , 并给出块级明细 .
//
//
// 职责实现 :
//        验证同一身份、只有父目录变 → **路径移动** ( RELOCATED ) .
//
//
// 职责实现 :
//        验证同一身份、只有文件名变 → **重命名** ( RENAMED ) .
//
//
// 职责实现 :
//        验证文件名与目录都变 → 归入 RENAMED_AND_RELOCATED , 不硬塞进任何一个 .
//
//
// 职责实现 :
//        验证搬家同时改内容 : **仍是一条记录** ( MOVED ) , contentChanged 为真 .
//
//
// 职责实现 :
//        验证**同路径但身份不同 → 删一条 + 增一条** ( 而不是"被顶替" ) .
//
//
// 接口职责 :
//        这是"intnlFileId 相同才是同一个文件"的直接推论 ;
//        若沿用按路径为主键 , 这里会被看成"一个文件什么都没变" —— 那是错的 .
//
//
// 职责实现 :
//        验证只有前一版有 → REMOVED ; 只有后一版有 → ADDED .
//
//
// 职责实现 :
//        验证全同的文件**不出记录** , 只计入总账的 unchanged .
//
//
// 职责实现 :
//        验证只有属性变 → METADATA_CHANGED .
//
//
// 职责实现 :
//        验证**文件夹只判有 / 没有** : 不判迁移 , 不比属性 .
//
//
// 接口职责 :
//        - 路径对不上 → 删 ; 新路径出现 → 增 ;
//        - 两版都有的目录**不出记录** ( 哪怕它的权限 / 时刻变了 ) ;
//        - 目录改名不会被认成"搬家" , 就是删一个增一个 .
//
//
// steady 两版都有 , 但属性变了 —— 按规则不得出记录 .
//
// 职责实现 :
//        验证 chunk 层面的空间账 .
//
//
// 职责实现 :
//        验证单文件型 repo ( folderStructure 为 null ) 也能比对 .
//
//
// 职责实现 :
//        验证身份缺失时**退回按路径配对** , 并写明 .
//
//
// 职责实现 :
//        验证身份缺失时会**凭空造出搬家**吗 —— 不会 : 两侧都有身份时才能按身份配 .
//
//
// 职责实现 :
//        验证块清单不可用 ( 清单空而大小非零 ) 时**降级**并写明 , 不谎报未变 .
//
//
// 职责实现 :
//        验证跨仓库直接拒绝 .
//
//
// 职责实现 :
//        验证同路径重复出现时**报错而非静默覆盖** .
//
//
// 职责实现 :
//        验证文件名 / 父目录的判据 : 顶层文件的 parent 为 null 也算"目录未变" .
//
//
// ---- 造数据的小工具 ----

#[path = "../repository/testSupport.rs"]
mod testSupport;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lslaNoe::module::Core::applicationService::queryService::fileVO;
use lslaNoe::module::Core::applicationService::queryService::folderNodeVO;
use lslaNoe::module::Core::applicationService::queryService::versionVO;
use lslaNoe::module::Core::domain::versionDiffEngine::others::contentBasis;
use lslaNoe::module::Core::domain::versionDiffEngine::others::fileDiff;
use lslaNoe::module::Core::domain::versionDiffEngine::others::fileOperation;
use lslaNoe::module::Core::domain::versionDiffEngine::others::folderChangeKind;
use lslaNoe::module::Core::domain::versionDiffEngine::others::moveKind;
use lslaNoe::module::Core::domain::versionDiffEngine::others::versionDiff;
use lslaNoe::module::Core::domain::versionDiffEngine::versionDiffEngine;
use lslaNoe::error::error;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::posix::posixFilePermission as P;
use lslaNoe::module::Core::Infru::system::time::instant;
use lslaNoe::module::Core::Infru::system::time::parseRfc3339;

const repo: i64 = 1;

fn t0() -> instant {
    parseRfc3339("2026-01-01T00:00:00Z")
}

fn t1() -> instant {
    parseRfc3339("2026-01-02T00:00:00Z")
}

fn readPerms() -> permissionSet {
    permissionSet::from([P::ownerRead])
}

fn vo(versionId: i64, files: Vec<fileVO>) -> versionVO {
    versionVO::new(repo, versionId, t0(), PathBuf::from("/target"), files, None)
}

fn voWithTree(versionId: i64, root: folderNodeVO, files: Vec<fileVO>) -> versionVO {
    versionVO::new(
        repo,
        versionId,
        t0(),
        PathBuf::from("/target"),
        files,
        Some(root),
    )
}

fn file(path: &str, size: i64, chunks: &[&str], intnlFileId: Option<i64>) -> fileVO {
    fileVO::new(
        PathBuf::from(path),
        size,
        t0(),
        readPerms(),
        Some("u".to_string()),
        Some("g".to_string()),
        chunks.iter().map(|s| s.to_string()).collect(),
        1,
        intnlFileId,
    )
}

fn fileAt(
    path: &str,
    size: i64,
    chunks: &[&str],
    intnlFileId: Option<i64>,
    time: instant,
) -> fileVO {
    fileVO::new(
        PathBuf::from(path),
        size,
        time,
        readPerms(),
        Some("u".to_string()),
        Some("g".to_string()),
        chunks.iter().map(|s| s.to_string()).collect(),
        1,
        intnlFileId,
    )
}

fn fileWithExtraPerm(path: &str, size: i64, chunks: &[&str], intnlFileId: Option<i64>) -> fileVO {
    fileVO::new(
        PathBuf::from(path),
        size,
        t0(),
        permissionSet::from([P::ownerRead, P::ownerExecute]),
        Some("u".to_string()),
        Some("g".to_string()),
        chunks.iter().map(|s| s.to_string()).collect(),
        1,
        intnlFileId,
    )
}

fn node(path: &str, children: Vec<folderNodeVO>) -> folderNodeVO {
    folderNodeVO::new(
        PathBuf::from(path),
        t0(),
        readPerms(),
        Some("u".to_string()),
        Some("g".to_string()),
        children,
    )
}

fn only(diff: &versionDiff) -> &fileDiff {
    assert_eq!(diff.files.len(), 1, "应恰有一条文件结论: {:?}", diff.files);
    &diff.files[0]
}

fn diffOf<'a>(diff: &'a versionDiff, path: &str) -> &'a fileDiff {
    diff.files
        .iter()
        .find(|f| f.path == Path::new(path))
        .expect("没有该路径的结论")
}

fn folderKindOf(diff: &versionDiff, path: &str) -> folderChangeKind {
    diff.folders
        .iter()
        .find(|f| f.path == Path::new(path))
        .expect("没有该目录的结论")
        .kind
}

/* 职责实现 :
    验证同一路径、同一身份、内容变 → CONTENT_CHANGED，并给出块级明细。
*/
#[test]
fn 同一文件原地改内容() {
    let before = vo(100, vec![file("a.txt", 10, &["h1", "h2"], Some(500))]);
    let after = vo(101, vec![file("a.txt", 12, &["h1", "h3"], Some(500))]);

    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.operation, fileOperation::contentChanged);
    assert_eq!(d.path, PathBuf::from("a.txt"));
    assert_eq!(d.intnlFileId, Some(500));
    assert!(d.contentChanged);
    let content = d.content.as_ref().unwrap();
    assert_eq!(content.onlyInAfter, 1);
    assert_eq!(content.onlyInBefore, 1);
    assert_eq!(content.sharedChunks, 1);
    assert_eq!(content.basis, contentBasis::chunkHashes);
    assert_eq!(diff.summary.contentChanged, 1);
}

/* 职责实现 :
    验证同一身份、只有父目录变 → **路径移动**（RELOCATED）。
*/
#[test]
fn 同一文件换了目录() {
    let before = vo(100, vec![file("old/x.bin", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("new/x.bin", 10, &["h1"], Some(500))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.operation, fileOperation::moved);
    assert_eq!(d.moveKind, Some(moveKind::relocated));
    assert_eq!(d.path, PathBuf::from("new/x.bin"));
    assert_eq!(d.previousPath.as_deref(), Some(Path::new("old/x.bin")));
    assert!(!d.contentChanged);
    assert_eq!(diff.summary.moved, 1);
    assert_eq!(diff.summary.relocated, 1);
    assert_eq!(diff.summary.added, 0);
    assert_eq!(diff.summary.removed, 0);
}

/* 职责实现 :
    验证同一身份、只有文件名变 → **重命名**（RENAMED）。
*/
#[test]
fn 同一文件改名() {
    let before = vo(100, vec![file("dir/a.txt", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("dir/b.txt", 10, &["h1"], Some(500))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.operation, fileOperation::moved);
    assert_eq!(d.moveKind, Some(moveKind::renamed));
    assert_eq!(diff.summary.renamed, 1);
}

/* 职责实现 :
    验证文件名与目录都变 → 归入 RENAMED_AND_RELOCATED，不硬塞进任何一个。
*/
#[test]
fn 同一文件既改名又换目录() {
    let before = vo(100, vec![file("a/x.txt", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("b/y.txt", 10, &["h1"], Some(500))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.moveKind, Some(moveKind::renamedAndRelocated));
    assert_eq!(diff.summary.moved, 1);
    assert_eq!(diff.summary.renamed, 0);
    assert_eq!(diff.summary.relocated, 0);
}

/* 职责实现 :
    验证搬家同时改内容：**仍是一条记录**（MOVED），contentChanged 为真。
*/
#[test]
fn 搬家同时改内容仍是一条记录() {
    let before = vo(100, vec![file("a.bin", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("b.bin", 30, &["h2", "h3"], Some(500))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.operation, fileOperation::moved);
    assert!(d.contentChanged);
    assert_eq!(diff.summary.moved, 1);
    assert_eq!(diff.summary.contentChanged, 0);
}

/* 职责实现 :
    验证**同路径但身份不同 → 删一条 + 增一条**。
*/
#[test]
fn 同路径身份不同是删一条加一条() {
    let before = vo(100, vec![file("a.txt", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("a.txt", 10, &["h1"], Some(777))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();

    assert_eq!(diff.files.len(), 2);
    assert!(diff
        .files
        .iter()
        .any(|f| f.operation == fileOperation::removed));
    assert!(diff
        .files
        .iter()
        .any(|f| f.operation == fileOperation::added));
    assert_eq!(diff.summary.added, 1);
    assert_eq!(diff.summary.removed, 1);
    assert_eq!(diff.summary.unchanged, 0);
}

/* 职责实现 :
    验证只有前一版有 → REMOVED；只有后一版有 → ADDED。
*/
#[test]
fn 删除消失与新增() {
    let before = vo(100, vec![file("gone.bin", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("fresh.bin", 20, &["h2"], Some(501))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();

    assert_eq!(diffOf(&diff, "fresh.bin").operation, fileOperation::added);
    assert_eq!(diffOf(&diff, "gone.bin").operation, fileOperation::removed);
    assert_eq!(diff.summary.bytesAdded, 20);
    assert_eq!(diff.summary.bytesRemoved, 10);
}

/* 职责实现 :
    验证全同的文件**不出记录**，只计入总账的 unchanged。
*/
#[test]
fn 完全未变的文件不出记录() {
    let before = vo(100, vec![file("same.bin", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("same.bin", 10, &["h1"], Some(500))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();

    assert!(diff.files.is_empty());
    assert_eq!(diff.summary.unchanged, 1);
}

/* 职责实现 :
    验证只有属性变 → METADATA_CHANGED。
*/
#[test]
fn 只改属性() {
    let before = vo(100, vec![file("a.txt", 10, &["h1"], Some(500))]);
    let after = vo(
        101,
        vec![fileWithExtraPerm("a.txt", 10, &["h1"], Some(500))],
    );
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.operation, fileOperation::metadataChanged);
    assert!(!d.contentChanged);
    assert_eq!(d.metadata[0].field, "permissions");
}

/* 职责实现 :
    验证**文件夹只判有 / 没有**：不判迁移，不比属性。
*/
#[test]
fn 文件夹只判增删不判迁移与属性() {
    let before = voWithTree(
        100,
        node("", vec![node("old", vec![]), node("steady", vec![])]),
        vec![],
    );
    let after = voWithTree(
        101,
        node(
            "",
            vec![
                node("new", vec![]),
                folderNodeVO::new(
                    PathBuf::from("steady"),
                    t1(),
                    permissionSet::from([P::ownerExecute]),
                    Some("u".to_string()),
                    Some("g".to_string()),
                    vec![],
                ),
            ],
        ),
        vec![],
    );

    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    assert_eq!(folderKindOf(&diff, "old"), folderChangeKind::removed);
    assert_eq!(folderKindOf(&diff, "new"), folderChangeKind::added);
    assert_eq!(diff.folders.len(), 2);
}

/* 职责实现 :
    验证 chunk 层面的空间账。
*/
#[test]
fn chunk账复用与可回收与新存() {
    let before = vo(
        100,
        vec![
            file("a", 10, &["s1", "s2"], Some(500)),
            file("b", 10, &["s2", "only-before"], Some(501)),
        ],
    );
    let after = vo(
        101,
        vec![
            file("a", 10, &["s1", "s2"], Some(500)),
            file("b", 10, &["s2", "only-after"], Some(501)),
        ],
    );
    let d = versionDiffEngine::cmpDiff(&before, &after)
        .unwrap()
        .chunkDelta;

    assert_eq!(d.chunksBefore, 3);
    assert_eq!(d.onlyInBefore, 1);
    assert_eq!(d.onlyInAfter, 1);
    assert_eq!(d.sharedChunks, 2);
    assert_eq!(d.chunksAfter, d.sharedChunks + d.onlyInAfter);
    assert_eq!(d.chunksBefore, d.sharedChunks + d.onlyInBefore);
}

/* 职责实现 :
    验证单文件型 repo（folderStructure 为 None）也能比对。
*/
#[test]
fn 单文件型repo可对比() {
    let before = versionVO::new(
        repo,
        100,
        t0(),
        PathBuf::from("/t"),
        vec![file("", 10, &["h1"], Some(500))],
        None,
    );
    let after = versionVO::new(
        repo,
        101,
        t0(),
        PathBuf::from("/t"),
        vec![file("", 12, &["h1", "h2"], Some(500))],
        None,
    );
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();

    assert_eq!(only(&diff).operation, fileOperation::contentChanged);
    assert!(diff.folders.is_empty());
}

/* 职责实现 :
    验证身份缺失时**退回按路径配对**，并写明。
*/
#[test]
fn 身份缺失时退回按路径配对() {
    let before = vo(100, vec![file("a.txt", 10, &["h1"], None)]);
    let after = vo(101, vec![file("a.txt", 11, &["h2"], None)]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();

    assert_eq!(only(&diff).operation, fileOperation::contentChanged);
    assert!(diff.notes.iter().any(|n| n.contains("缺少历史内部身份")));
}

/* 职责实现 :
    验证身份缺失时会**凭空造出搬家**吗 —— 不会。
*/
#[test]
fn 身份缺失的文件不会与有身份的文件互配() {
    let before = vo(
        100,
        vec![
            file("a.txt", 10, &["h1"], None),
            file("keep.bin", 5, &["k"], Some(501)),
        ],
    );
    let after = vo(
        101,
        vec![
            file("b.txt", 10, &["h1"], Some(600)),
            file("keep.bin", 5, &["k"], Some(501)),
        ],
    );
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();

    assert_eq!(diff.summary.moved, 0);
    assert_eq!(diff.summary.added, 1);
    assert_eq!(diff.summary.removed, 1);
}

/* 职责实现 :
    验证块清单不可用（清单空而大小非零）时**降级**并写明，不谎报未变。
*/
#[test]
fn 清单不可用时降级为大小与修改时刻() {
    let before = vo(100, vec![file("big.bin", 4096, &[], Some(500))]);
    let after = vo(101, vec![fileAt("big.bin", 4096, &[], Some(500), t1())]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(
        d.content.as_ref().unwrap().basis,
        contentBasis::sizeAndMtime
    );
    assert!(!d.content.as_ref().unwrap().equal);
    assert!(diff.notes.iter().any(|n| n.contains("精度低于逐块比对")));
}

/* 职责实现 :
    验证跨仓库直接拒绝。
*/
#[test]
fn 跨仓库拒绝比对() {
    let a = vo(100, vec![file("a", 10, &["h1"], Some(1))]);
    let b = versionVO::new(
        999,
        101,
        t0(),
        PathBuf::from("/t"),
        vec![file("a", 10, &["h1"], Some(1))],
        None,
    );
    assert!(matches!(
        versionDiffEngine::cmpDiff(&a, &b),
        Err(error::illegalArgument(_))
    ));
}

/* 职责实现 :
    验证同路径重复出现时**报错而非静默覆盖**。
*/
#[test]
fn 同一版本内路径重复即报错() {
    let bad = vo(
        100,
        vec![
            file("dup", 1, &["h1"], Some(1)),
            file("dup", 2, &["h2"], Some(2)),
        ],
    );
    assert!(matches!(
        versionDiffEngine::cmpDiff(&bad, &vo(101, vec![])),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    验证文件名 / 父目录的判据：顶层文件的 parent 为 null 也算"目录未变"。
*/
#[test]
fn 顶层文件改名只算改名() {
    let before = vo(100, vec![file("a.txt", 10, &["h1"], Some(500))]);
    let after = vo(101, vec![file("b.txt", 10, &["h1"], Some(500))]);
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    let d = only(&diff);

    assert_eq!(d.moveKind, Some(moveKind::renamed));
    assert!(d.before.is_some());
}

#[allow(dead_code)]
fn keep(_: BTreeSet<u8>) {}
