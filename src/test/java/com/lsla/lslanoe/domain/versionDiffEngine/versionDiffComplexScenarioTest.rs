#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    **用例八 的多组复杂场景评估** .
//    它把"文件夹与文件的各种复杂变化"编成一组场景 , 逐个过 cmpDiff ,
//    打印可读结论 , 并按各场景预先写死的期望逐项核对 .
//    输出同时写进 testOutPut/version-diff-report.txt , 便于对照与留档 .
//
// 影射的数据 :
//    无 . 场景数据在测试方法内现造 , 不取自数据库 .
//
// 拥有的状态 :
//    一份累积中的报告 ( StringBuilder ) , 与三个计数器 ( 断言数 / 通过数 / 失败数 ) .
//    它们只活在一次运行内 .
//
// 职责和边界 :
//    1. **只驱动公开接口** : 造 VersionVO → 调 VersionDiffEngine.cmpDiff → 读 VersionDiff .
//       不触碰 File / Version / Mapper , 故它验证的是"引擎对入参的解释" .
//    2. **期望写死** : 每个场景声明"应该看到哪些操作" ,
//       而不是"把跑出来的结果当答案" .
//    3. 边界 : 不测并发 , 不测装载 , 不测数据库 .
//
// 一致性 :
//    竞写 : 不存在 —— 单线程 , 无共享状态 .
//    原子性 : 评估逐项累加 ; 某一项失败不中止其余场景 ( 好把问题一次看全 ) ,
//           最终统一以断言收口 .
//
// 报告落盘位置 : 项目根的 testOutPut/ 下 .
//
// 职责实现 :
//        跑完全部场景 , 打印报告 , 落盘 , 最后统一断言 .
//
//
// ---------------- A 组 ----------------
//
// 场景 : 嵌套目录一次性出现 ( 含中间目录 ) .
//
// 场景 : 整棵深层目录被删掉 .
//
// 场景 : 目录改名 —— 目录层只表现为"删一个增一个", 文件层靠身份判出移动 .
//
// 场景 : 一个目录被拆掉 , 文件散到多个新目录 .
//
// ---------------- B 组 ----------------
//
// 场景 : 同名文件换目录 .
//
// 场景 : 同目录改名 .
//
// 场景 : 改名同时换目录 .
//
// 场景 : 搬家同时改内容 —— 仍是一条记录 .
//
// 场景 : 两个文件互换目录 .
//
// ---------------- C 组 ----------------
//
// 场景 : 原地改内容 .
//
// 场景 : 只改属性 .
//
// 场景 : 全同 —— 不出记录 .
//
// ---------------- D 组 ----------------
//
// 场景 : 同路径、身份不同 —— 删一条 + 增一条 .
//
// 该场景同路径出现两条记录 , 故单独核对条数 .
//
// 场景 : 身份缺失时退回按路径配对 .
//
// 场景 : 一个身份被多个路径共用 ( 内容相同所致 ) .
//
// 场景 : 单文件型 repo ( folderStructure 为 null ) .
//
// ---------------- E 组 : 综合 ----------------
//
// 场景 : 一次重构里同时出现增删目录 、移动改名 、改内容 、改属性 、不动 .
//
// 换目录
//
// 换目录 + 改名
//
// 改内容
//
// 删除
//
// 只改属性
//
// 不动
//
// 删除
//
// 属性在下面覆盖
//
// 让 logo 的属性真的变 ( 时间 + 权限 ) .
//
// ---------------- 评估与渲染 ----------------
//
// 职责实现 :
//        跑一个场景 , 渲染报告 , 并按期望逐项核对 .
//
//
// 接口职责 :
//        期望包括 : 文件操作集合 ( 路径 → 操作 [ : 移动形态 ] ) ,
//        以及文件夹新增 / 删除条数 与 unchanged 计数 .
//        任何一项不符 , 都并入失败累计 , 不中断后续场景 .
//
//
// 逐项核对 .
//
// 同路径可能同时有删除与新增 , 故用"路径 → 操作集合"表达 .
//
// ---------------- 渲染小工具 ----------------
//
// ---------------- 造数据 ----------------
//
// 造一个文件 : 路径 / 大小 / 逗号分隔的块哈希 / 内部身份 .
//
// 依目录路径清单造出整棵目录树 ( 根是空路径 , 自动补齐父子关系 ) .

#[path = "../repository/testSupport.rs"]
mod testSupport;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use lslaNoe::module::Core::applicationService::queryService::fileVO;
use lslaNoe::module::Core::applicationService::queryService::folderNodeVO;
use lslaNoe::module::Core::applicationService::queryService::versionVO;
use lslaNoe::module::Core::domain::versionDiffEngine::others::fileDiff;
use lslaNoe::module::Core::domain::versionDiffEngine::others::fileOperation;
use lslaNoe::module::Core::domain::versionDiffEngine::others::folderChangeKind;
use lslaNoe::module::Core::domain::versionDiffEngine::others::folderDiff;
use lslaNoe::module::Core::domain::versionDiffEngine::others::versionDiff;
use lslaNoe::module::Core::domain::versionDiffEngine::versionDiffEngine;
use lslaNoe::module::Core::Infru::system::pathUtil::javaParent;
use lslaNoe::module::Core::Infru::system::pathUtil::pathSortKey;
use lslaNoe::module::Core::Infru::system::pathUtil::pathText;
use lslaNoe::module::Core::Infru::system::posix::permissionSet;
use lslaNoe::module::Core::Infru::system::posix::posixFilePermission as P;
use lslaNoe::module::Core::Infru::system::time::instant;
use lslaNoe::module::Core::Infru::system::time::parseRfc3339;

const repo: i64 = 1;

fn t0() -> instant {
    parseRfc3339("2026-01-01T00:00:00Z")
}

fn t1() -> instant {
    parseRfc3339("2026-03-01T00:00:00Z")
}

struct evalState {
    report: String,
    checks: i32,
    passed: i32,
    failed: i32,
}

impl evalState {
    fn new() -> Self {
        Self {
            report: String::new(),
            checks: 0,
            passed: 0,
            failed: 0,
        }
    }

    fn emit(&mut self, line: &str) {
        self.report.push_str(line);
        self.report.push('\n');
    }

    fn head(&mut self, title: &str, subtitle: &str) {
        self.emit(
            "================================================================================",
        );
        self.emit(title);
        self.emit(subtitle);
        self.emit(
            "================================================================================",
        );
    }

    fn group(&mut self, name: &str) {
        self.emit("");
        self.emit(
            "--------------------------------------------------------------------------------",
        );
        self.emit(name);
        self.emit(
            "--------------------------------------------------------------------------------",
        );
    }

    fn footer(&mut self) {
        self.emit("");
        self.emit(
            "================================================================================",
        );
        let summary = format!(
            "评估汇总 : 场景断言 {} 项 , 通过 {} , 失败 {}",
            self.checks, self.passed, self.failed
        );
        self.emit(&summary);
        self.emit(if self.failed == 0 {
            "结论 : 全部符合预期 ."
        } else {
            "结论 : 存在与预期不符之处 , 见上方 [FAIL] ."
        });
        self.emit(
            "================================================================================",
        );
        self.emit("");
        self.emit("总体观察 :");
        self.emit("  1. 目录没有身份 , 故目录改名只能显示成\"删一个 / 增一个\" ;");
        self.emit("     它下面的文件靠 intnlFileId 被正确判成\"路径移动\" —— 二者互补 , 不矛盾 .");
        self.emit("  2. 同一路径换了身份 , 会得到\"一条删除 + 一条新增\" —— 这是\"身份即文件\"的直接推论 .");
        self.emit(
            "  3. 身份缺失 ( null ) 时只会少说话 ( 退回路径配对 + notes ) , 不会凭空造出搬家 .",
        );
        self.emit("  4. 内容相同的多个文件会共用身份 , 此时配对只能保证\"结论确定\" , 不能保证\"唯一真相\" .");
    }

    fn checkAppend(&mut self, b: &mut String, what: &str, ok: bool, detail: &str) {
        self.checks += 1;
        if ok {
            self.passed += 1;
            b.push_str(&format!("    [OK]   {what}\n"));
        } else {
            self.failed += 1;
            b.push_str(&format!("    [FAIL] {what}  ( {detail} )\n"));
        }
    }

    fn check(&mut self, what: &str, ok: bool, detail: &str) {
        self.checks += 1;
        if ok {
            self.passed += 1;
            self.emit(&format!("    [OK]   {what}"));
        } else {
            self.failed += 1;
            self.emit(&format!("    [FAIL] {what}  ( {detail} )"));
        }
    }

    fn writeReport(&self) {
        let outDir = Path::new("testOutPut");
        let outFile = outDir.join("version-diff-report.txt");
        fs::create_dir_all(outDir).expect("创建 testOutPut 目录");
        fs::write(&outFile, &self.report).expect("写报告");
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate(
        &mut self,
        name: &str,
        intent: &str,
        before: &versionVO,
        after: &versionVO,
        expectedOps: &[(&str, &str)],
        expectFoldersAdded: i32,
        expectFoldersRemoved: i32,
        expectUnchanged: i32,
        observations: &[&str],
    ) {
        let diff = versionDiffEngine::cmpDiff(before, after).unwrap();
        let s = diff.summary;

        let mut b = String::new();
        b.push_str(&format!("\n=== 场景 : {name} ===\n"));
        b.push_str(&format!("  意图   : {intent}\n"));
        b.push_str(&format!(
            "  两版   : A={} 文件 / B={} 文件\n",
            before.files.len(),
            after.files.len()
        ));
        b.push_str(&format!(
            "  文件夹 : 新增 {} , 删除 {}\n",
            countFolders(&diff, true),
            countFolders(&diff, false)
        ));
        b.push_str(&format!(
            "  文件操作 : 新增 {} | 删除 {} | 移动 {} ( 改名 {} / 换目录 {} ) | 内容变 {} | 属性变 {} | 未变 {}\n",
            s.added, s.removed, s.moved, s.renamed, s.relocated, s.contentChanged,
            s.metadataChanged, s.unchanged
        ));
        b.push_str(&format!(
            "  字节   : 新增 {} B | 可回收 {} B | 改写 {} B\n",
            s.bytesAdded, s.bytesRemoved, s.bytesModified
        ));
        b.push_str(&format!(
            "  chunk  : 前 {} 后 {} | 复用 {} | 新存 {} | 可回收 {}\n",
            diff.chunkDelta.chunksBefore,
            diff.chunkDelta.chunksAfter,
            diff.chunkDelta.sharedChunks,
            diff.chunkDelta.onlyInAfter,
            diff.chunkDelta.onlyInBefore
        ));
        b.push_str("  明细   :\n");
        for f in &diff.files {
            b.push_str(&format!("    {} ", pad(&opText(f))));
            if f.operation == fileOperation::moved {
                b.push_str(&format!(
                    "{} → {}",
                    pathText(f.previousPath.as_ref().unwrap()),
                    pathText(&f.path)
                ));
            } else {
                let p = pathText(&f.path);
                b.push_str(if p.is_empty() { "(根)" } else { &p });
            }
            b.push_str(&format!("   {}\n", f.explanation));
        }
        for fd in &diff.folders {
            let label = format!(
                "目录{}",
                if fd.kind == folderChangeKind::added {
                    "新增"
                } else {
                    "删除"
                }
            );
            let p = pathText(&fd.path);
            b.push_str(&format!(
                "    {} {}\n",
                pad(&label),
                if p.is_empty() { "(根)" } else { &p }
            ));
        }
        if !diff.notes.is_empty() {
            b.push_str("  说明   :\n");
            for n in &diff.notes {
                b.push_str(&format!("    - {n}\n"));
            }
        }
        for o in observations {
            b.push_str(&format!("  {}\n", o.replacen("观察 : ", "观察   : ", 1)));
        }

        /* 逐项核对：同路径可能同时有删除与新增，故用"路径 → 操作集合"表达。 */
        let mut actualByPath: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for f in &diff.files {
            actualByPath
                .entry(pathText(&f.path))
                .or_default()
                .insert(opText(f));
        }
        let mut expectedByPath: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (p, op) in expectedOps {
            for one in op.split('|') {
                expectedByPath
                    .entry(p.to_string())
                    .or_default()
                    .insert(one.trim().to_string());
            }
        }

        b.push_str("  评估   :\n");
        if actualByPath != expectedByPath {
            b.push_str("    [FAIL] 文件操作集合不符\n");
            b.push_str(&format!("           期望 : {expectedByPath:?}\n"));
            b.push_str(&format!("           实际 : {actualByPath:?}\n"));
            self.failed += 1;
        } else {
            b.push_str(&format!(
                "    [OK]   文件操作集合相符 ( {} 个路径)\n",
                expectedByPath.len()
            ));
            self.passed += 1;
        }
        self.checks += 1;

        let fa = countFolders(&diff, true);
        let fr = countFolders(&diff, false);
        self.checkAppend(
            &mut b,
            &format!("文件夹新增数 = {expectFoldersAdded}"),
            fa == expectFoldersAdded,
            &format!("实际 {fa}"),
        );
        self.checkAppend(
            &mut b,
            &format!("文件夹删除数 = {expectFoldersRemoved}"),
            fr == expectFoldersRemoved,
            &format!("实际 {fr}"),
        );
        self.checkAppend(
            &mut b,
            &format!("unchanged = {expectUnchanged}"),
            s.unchanged == expectUnchanged,
            &format!("实际 {}", s.unchanged),
        );

        self.emit(&b);
    }
}

/* 职责实现 :
    跑完全部场景，打印报告，落盘，最后统一断言。
*/
#[test]
fn 复杂文件夹变化多组场景评估() {
    let mut ev = evalState::new();
    ev.head(
        "用例八 : cmpDiff 复杂文件夹变化多组场景评估",
        "引擎口径 : 文件以 intnlFileId 为主键 ; 文件夹只判路径有 / 没有 .",
    );

    ev.group("A 组 : 目录结构本身的变化");
    nestedDirectoryAdded(&mut ev);
    deepDirectoryRemoved(&mut ev);
    directoryRenamed(&mut ev);
    filesScatteredAcrossDirectories(&mut ev);

    ev.group("B 组 : 文件在目录之间的移动");
    sameNameAcrossDirectories(&mut ev);
    renameInPlace(&mut ev);
    renameAndRelocate(&mut ev);
    moveAndChangeContent(&mut ev);
    twoFilesSwapDirectories(&mut ev);

    ev.group("C 组 : 原地变化");
    contentChangedInPlace(&mut ev);
    metadataOnlyChanged(&mut ev);
    identicalFilesProduceNothing(&mut ev);

    ev.group("D 组 : 身份边角");
    samePathDifferentIdentity(&mut ev);
    identityMissingFallsBackToPath(&mut ev);
    identitySharedByMultiplePaths(&mut ev);
    singleFileRepo(&mut ev);

    ev.group("E 组 : 综合重构");
    bigRefactor(&mut ev);

    ev.footer();
    ev.writeReport();
    assert_eq!(
        ev.failed, 0,
        "有 {} 项断言未通过 , 详见 testOutPut/version-diff-report.txt",
        ev.failed
    );
}

/* ---------------- A 组 ---------------- */

fn nestedDirectoryAdded(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["docs"]),
        vec![f("docs/readme.md", 100, "r1", Some(11))],
    );
    let after = vo(
        101,
        tree(&[
            "docs",
            "docs/guide",
            "docs/guide/deep",
            "docs/guide/deep/deeper",
        ]),
        vec![
            f("docs/readme.md", 100, "r1", Some(11)),
            f("docs/guide/intro.md", 200, "g1", Some(12)),
            f("docs/guide/deep/api.md", 300, "g2", Some(13)),
            f("docs/guide/deep/deeper/x.md", 400, "g3", Some(14)),
        ],
    );
    ev.evaluate(
        "嵌套目录一次性出现",
        "中间目录也必须各自成一条新增 ( guide / deep / deeper 三条 )",
        &before,
        &after,
        &[
            ("docs/guide/intro.md", "ADDED"),
            ("docs/guide/deep/api.md", "ADDED"),
            ("docs/guide/deep/deeper/x.md", "ADDED"),
        ],
        3,
        0,
        1,
        &[],
    );
}

fn deepDirectoryRemoved(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["", "src", "src/main", "src/main/java", "src/main/java/app"]),
        vec![
            f("src/main/java/app/A.java", 100, "a", Some(21)),
            f("src/main/java/app/B.java", 200, "b", Some(22)),
            f("keep.txt", 10, "k", Some(23)),
        ],
    );
    let after = vo(101, tree(&[""]), vec![f("keep.txt", 10, "k", Some(23))]);
    ev.evaluate(
        "深层目录整棵删除",
        "目录逐层成条删除 ( src / src/main / src/main/java / app 四条 ) ; 其下文件各成一条删除",
        &before,
        &after,
        &[
            ("src/main/java/app/A.java", "REMOVED"),
            ("src/main/java/app/B.java", "REMOVED"),
        ],
        0,
        4,
        1,
        &[],
    );
}

fn directoryRenamed(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["docs"]),
        vec![
            f("docs/a.txt", 100, "a", Some(31)),
            f("docs/b.txt", 100, "b", Some(32)),
        ],
    );
    let after = vo(
        101,
        tree(&["manuals"]),
        vec![
            f("manuals/a.txt", 100, "a", Some(31)),
            f("manuals/b.txt", 100, "b", Some(32)),
        ],
    );
    ev.evaluate(
        "目录改名 docs → manuals",
        "目录层: 删 docs 增 manuals ( 不推断搬家 ) ; 文件层: 两条换目录",
        &before,
        &after,
        &[
            ("manuals/a.txt", "MOVED:relocated"),
            ("manuals/b.txt", "MOVED:relocated"),
        ],
        1,
        1,
        0,
        &["观察 : 目录本身没有身份 , 故它只能显示成\"删一个 / 增一个\" ; 而它下面的文件因为身份稳定 , 被正确判成两条\"路径移动\" ."],
    );
}

fn filesScatteredAcrossDirectories(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["flat"]),
        vec![
            f("flat/x.md", 100, "x", Some(41)),
            f("flat/y.md", 100, "y", Some(42)),
            f("flat/z.md", 100, "z", Some(43)),
        ],
    );
    let after = vo(
        101,
        tree(&["a", "b", "c"]),
        vec![
            f("a/x.md", 100, "x", Some(41)),
            f("b/y.md", 100, "y", Some(42)),
            f("c/z.md", 100, "z", Some(43)),
        ],
    );
    ev.evaluate(
        "一个目录拆成三个",
        "三条换目录移动 ; 目录层 1 删 3 增 ( a / b / c )",
        &before,
        &after,
        &[
            ("a/x.md", "MOVED:relocated"),
            ("b/y.md", "MOVED:relocated"),
            ("c/z.md", "MOVED:relocated"),
        ],
        3,
        1,
        0,
        &[],
    );
}

/* ---------------- B 组 ---------------- */

fn sameNameAcrossDirectories(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["inbox"]),
        vec![f("inbox/report.pdf", 900, "p", Some(51))],
    );
    let after = vo(
        101,
        tree(&["archive"]),
        vec![f("archive/report.pdf", 900, "p", Some(51))],
    );
    ev.evaluate(
        "同名文件换目录",
        "RELOCATED ; 内容未变",
        &before,
        &after,
        &[("archive/report.pdf", "MOVED:relocated")],
        1,
        1,
        0,
        &[],
    );
}

fn renameInPlace(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["dir"]),
        vec![f("dir/old.txt", 10, "o", Some(61))],
    );
    let after = vo(
        101,
        tree(&["dir"]),
        vec![f("dir/new.txt", 10, "o", Some(61))],
    );
    ev.evaluate(
        "同目录改名 old.txt → new.txt",
        "RENAMED ; 目录无增删",
        &before,
        &after,
        &[("dir/new.txt", "MOVED:renamed")],
        0,
        0,
        0,
        &[],
    );
}

fn renameAndRelocate(ev: &mut evalState) {
    let before = vo(100, tree(&["a"]), vec![f("a/x.txt", 10, "x", Some(71))]);
    let after = vo(101, tree(&["b"]), vec![f("b/y.txt", 10, "x", Some(71))]);
    ev.evaluate(
        "改名并换目录",
        "RENAMED_AND_RELOCATED ( 不硬塞进改名或移动 )",
        &before,
        &after,
        &[("b/y.txt", "MOVED:renamedAndRelocated")],
        1,
        1,
        0,
        &[],
    );
}

fn moveAndChangeContent(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["a"]),
        vec![f("a/log.bin", 100, "h1,h2", Some(81))],
    );
    let after = vo(
        101,
        tree(&["b"]),
        vec![f("b/log.bin", 140, "h1,h3,h4", Some(81))],
    );
    ev.evaluate(
        "搬家同时改内容",
        "仍是一条 MOVED , contentChanged = true , 不拆两条",
        &before,
        &after,
        &[("b/log.bin", "MOVED:relocated")],
        1,
        1,
        0,
        &["观察 : 一次搬家带改内容 , 若拆成两条就会让人以为\"删了一个又加了一个\" ."],
    );
}

fn twoFilesSwapDirectories(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["a", "b"]),
        vec![
            f("a/one.txt", 10, "1", Some(91)),
            f("b/two.txt", 10, "2", Some(92)),
        ],
    );
    let after = vo(
        101,
        tree(&["a", "b"]),
        vec![
            f("b/one.txt", 10, "1", Some(91)),
            f("a/two.txt", 10, "2", Some(92)),
        ],
    );
    ev.evaluate(
        "两文件互换目录",
        "两条 RELOCATED ; 目录无增删",
        &before,
        &after,
        &[
            ("b/one.txt", "MOVED:relocated"),
            ("a/two.txt", "MOVED:relocated"),
        ],
        0,
        0,
        0,
        &[],
    );
}

/* ---------------- C 组 ---------------- */

fn contentChangedInPlace(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["src"]),
        vec![f("src/app.c", 100, "c1,c2,c3", Some(101))],
    );
    let after = vo(
        101,
        tree(&["src"]),
        vec![f("src/app.c", 120, "c1,c2,c4", Some(101))],
    );
    ev.evaluate(
        "原地改内容",
        "CONTENT_CHANGED ; 能报出差的块",
        &before,
        &after,
        &[("src/app.c", "CONTENT_CHANGED")],
        0,
        0,
        0,
        &["观察 : 复用 2 块 / 消失 1 块 / 新存 1 块 —— 局部改写只动命中处 ."],
    );
}

fn metadataOnlyChanged(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["etc"]),
        vec![f("etc/conf.ini", 50, "k1", Some(111))],
    );
    let after = vo(
        101,
        tree(&["etc"]),
        vec![fileVO::new(
            PathBuf::from("etc/conf.ini"),
            50,
            t1(),
            permissionSet::from([P::ownerRead, P::groupRead]),
            Some("root".to_string()),
            Some("wheel".to_string()),
            vec!["k1".to_string()],
            1,
            Some(111),
        )],
    );
    ev.evaluate(
        "只改属性",
        "METADATA_CHANGED ; 属性差异逐项列出",
        &before,
        &after,
        &[("etc/conf.ini", "METADATA_CHANGED")],
        0,
        0,
        0,
        &[],
    );
}

fn identicalFilesProduceNothing(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["same"]),
        vec![f("same/a.bin", 10, "s", Some(121))],
    );
    let after = vo(
        101,
        tree(&["same"]),
        vec![f("same/a.bin", 10, "s", Some(121))],
    );
    ev.evaluate(
        "全同",
        "文件一栏为空 , 只计 unchanged = 1",
        &before,
        &after,
        &[],
        0,
        0,
        1,
        &[],
    );
}

/* ---------------- D 组 ---------------- */

fn samePathDifferentIdentity(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["dir"]),
        vec![f("dir/a.txt", 10, "a", Some(131))],
    );
    let after = vo(
        101,
        tree(&["dir"]),
        vec![f("dir/a.txt", 10, "a", Some(999))],
    );
    ev.evaluate(
        "同路径不同身份",
        "两条 : 一条删除 + 一条新增 ( 不是\"同一文件被改写\" )",
        &before,
        &after,
        &[("dir/a.txt", "REMOVED|ADDED")],
        0,
        0,
        0,
        &["观察 : 该场景会同时产出 REMOVED 与 ADDED 各一条 ( 同路径 ) ; 下方\"文件夹\"一栏不动 , 因为它与目录无关 ."],
    );
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    ev.check(
        "同路径不同身份 → 恰两条记录",
        diff.files.len() == 2,
        &format!("实际 {} 条", diff.files.len()),
    );
}

fn identityMissingFallsBackToPath(ev: &mut evalState) {
    let before = vo(100, tree(&["d"]), vec![f("d/a.txt", 10, "h1", None)]);
    let after = vo(101, tree(&["d"]), vec![f("d/a.txt", 20, "h2", None)]);
    ev.evaluate(
        "身份缺失退回路径配对",
        "同路径按内容判出 CONTENT_CHANGED ; 并写明退化",
        &before,
        &after,
        &[("d/a.txt", "CONTENT_CHANGED")],
        0,
        0,
        0,
        &["观察 : 身份缺失时不会乱判搬家 , 只会少说话 —— 这一点由 notes 说明 ."],
    );
}

fn identitySharedByMultiplePaths(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&["x", "y"]),
        vec![
            f("x/same.bin", 10, "dup", Some(141)),
            f("y/same.bin", 10, "dup", Some(141)),
        ],
    );
    let after = vo(
        101,
        tree(&["z"]),
        vec![f("z/same.bin", 10, "dup", Some(141))],
    );
    ev.evaluate(
        "同一身份被多个路径共用",
        "先按同路径配 , 剩下的按序配 ; 必有 notes 提示",
        &before,
        &after,
        &[
            ("z/same.bin", "MOVED:relocated"),
            ("y/same.bin", "REMOVED"),
        ],
        1,
        2,
        0,
        &["观察 : 身份由内容投票得来 , 内容相同的两个文件本就会共用身份 , 故\"哪一对才是真实那次移动\"无法确定 —— 引擎只保证结论确定 , 不保证唯一真相 ."],
    );
    let diff = versionDiffEngine::cmpDiff(&before, &after).unwrap();
    ev.check(
        "身份复用必须写进 notes",
        diff.notes.iter().any(|n| n.contains("共用")),
        &format!("notes = {:?}", diff.notes),
    );
}

fn singleFileRepo(ev: &mut evalState) {
    let before = versionVO::new(
        repo,
        100,
        t0(),
        PathBuf::from("/t"),
        vec![f("", 500, "b1,b2", Some(151))],
        None,
    );
    let after = versionVO::new(
        repo,
        101,
        t0(),
        PathBuf::from("/t"),
        vec![f("", 700, "b1,b3,b4", Some(151))],
        None,
    );
    ev.evaluate(
        "单文件型 repo",
        "路径为空 ; 内容变 ; 文件夹一栏必为空",
        &before,
        &after,
        &[("", "CONTENT_CHANGED")],
        0,
        0,
        0,
        &[],
    );
}

/* ---------------- E 组 : 综合 ---------------- */

fn bigRefactor(ev: &mut evalState) {
    let before = vo(
        100,
        tree(&[
            "",
            "docs",
            "docs/api",
            "docs/api/v1",
            "src",
            "src/core",
            "src/legacy",
            "assets",
        ]),
        vec![
            f("docs/api/v1/readme.md", 100, "r1", Some(161)),
            f("docs/api/v1/spec.md", 200, "s1,s2", Some(162)),
            f("src/core/core.c", 300, "c1,c2", Some(163)),
            f("src/legacy/old.c", 400, "o1", Some(164)),
            f("assets/logo.png", 500, "l1", Some(165)),
            f("assets/keep.bin", 50, "k1", Some(166)),
            f("docs/api/v1/gone.md", 60, "g1", Some(167)),
        ],
    );
    let afterTree = tree(&[
        "",
        "docs",
        "docs/api",
        "docs/api/v2",
        "src",
        "src/core",
        "assets",
    ]);
    let mut afterFiles = vec![
        f("docs/api/v2/readme.md", 100, "r1", Some(161)),
        f("docs/api/v2/specification.md", 200, "s1,s2", Some(162)),
        f("src/core/core.c", 380, "c1,c3", Some(163)),
        f("assets/logo.png", 500, "l1", Some(165)),
        f("assets/keep.bin", 50, "k1", Some(166)),
    ];
    /* 让 logo 的属性真的变 ( 时间 + 权限 ) 。 */
    afterFiles.retain(|x| x.relativePath != Path::new("assets/logo.png"));
    afterFiles.push(fileVO::new(
        PathBuf::from("assets/logo.png"),
        500,
        t1(),
        permissionSet::from([P::ownerRead, P::othersRead]),
        Some("u".to_string()),
        Some("g".to_string()),
        vec!["l1".to_string()],
        1,
        Some(165),
    ));
    let after = versionVO::new(
        repo,
        101,
        t0(),
        PathBuf::from("/target"),
        afterFiles,
        Some(afterTree),
    );
    ev.evaluate(
        "综合重构 ( 7 → 5 文件 )",
        "换目录 / 换目录兼改名 / 改内容 / 只改属性 / 不动 / 两条删除 , 一次全中",
        &before,
        &after,
        &[
            ("docs/api/v2/readme.md", "MOVED:relocated"),
            ("docs/api/v2/specification.md", "MOVED:renamedAndRelocated"),
            ("src/core/core.c", "CONTENT_CHANGED"),
            ("assets/logo.png", "METADATA_CHANGED"),
            ("src/legacy/old.c", "REMOVED"),
            ("docs/api/v1/gone.md", "REMOVED"),
        ],
        1,
        2,
        1,
        &["观察 : 目录层只有\"新增 v2 / 删除 v1\"两条 ; v1 下的文件并没有随目录整体消失 , 而是以身份被认成\"换目录\"继续存在 —— 这正是身份主键的价值 ."],
    );
}

/* ---------------- 渲染小工具 ---------------- */

fn countFolders(diff: &versionDiff, added: bool) -> i32 {
    diff.folders
        .iter()
        .filter(|f| {
            if added {
                f.kind == folderChangeKind::added
            } else {
                f.kind == folderChangeKind::removed
            }
        })
        .count() as i32
}

fn opText(f: &fileDiff) -> String {
    match f.operation {
        fileOperation::moved => format!("MOVED:{:?}", f.moveKind.unwrap()),
        fileOperation::added => "ADDED".to_string(),
        fileOperation::removed => "REMOVED".to_string(),
        fileOperation::contentChanged => "CONTENT_CHANGED".to_string(),
        fileOperation::metadataChanged => "METADATA_CHANGED".to_string(),
    }
}

fn pad(s: &str) -> String {
    format!("{s:<24}")
}

/* ---------------- 造数据 ---------------- */

fn files(fs: Vec<fileVO>) -> Vec<fileVO> {
    fs
}

fn f(path: &str, size: i64, chunks: &str, identity: Option<i64>) -> fileVO {
    let list: Vec<String> = if chunks.is_empty() {
        Vec::new()
    } else {
        chunks.split(',').map(|s| s.to_string()).collect()
    };
    fileVO::new(
        PathBuf::from(path),
        size,
        t0(),
        permissionSet::from([P::ownerRead]),
        Some("u".to_string()),
        Some("g".to_string()),
        list,
        1,
        identity,
    )
}

fn vo(versionId: i64, tree: folderNodeVO, files: Vec<fileVO>) -> versionVO {
    versionVO::new(
        repo,
        versionId,
        t0(),
        PathBuf::from("/target"),
        files,
        Some(tree),
    )
}

/* 依目录路径清单造出整棵目录树（根是空路径，自动补齐父子关系）。 */
fn tree(dirs: &[&str]) -> folderNodeVO {
    use std::collections::BTreeSet;
    let mut all: BTreeSet<PathBuf> = BTreeSet::new();
    all.insert(PathBuf::from(""));
    for d in dirs {
        if d.is_empty() {
            continue;
        }
        let mut cur = PathBuf::from(d);
        loop {
            all.insert(cur.clone());
            match javaParent(&cur) {
                Some(parent) => {
                    cur = parent;
                }
                None => {
                    all.insert(PathBuf::from(""));
                    break;
                }
            }
        }
    }
    let mut children: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for p in &all {
        children.entry(p.clone()).or_default();
    }
    for p in &all {
        if p.as_os_str().is_empty() {
            continue;
        }
        let parent = javaParent(p).unwrap_or_else(|| PathBuf::from(""));
        children.entry(parent).or_default().push(p.clone());
    }
    for list in children.values_mut() {
        list.sort_by_key(|a| pathSortKey(a));
    }
    node(&PathBuf::from(""), &children)
}

fn node(path: &Path, children: &BTreeMap<PathBuf, Vec<PathBuf>>) -> folderNodeVO {
    let mut kids: Vec<folderNodeVO> = Vec::new();
    if let Some(direct) = children.get(path) {
        for child in direct {
            kids.push(node(child, children));
        }
    }
    folderNodeVO::new(
        path.to_path_buf(),
        t0(),
        permissionSet::from([P::ownerRead]),
        Some("u".to_string()),
        Some("g".to_string()),
        kids,
    )
}

#[allow(dead_code)]
fn keep(_: &folderDiff, _: &[fileVO]) {
    let _ = files(Vec::new());
}
