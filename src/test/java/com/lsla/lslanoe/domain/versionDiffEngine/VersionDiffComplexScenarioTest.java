package com.lsla.lslanoe.domain.versionDiffEngine;

import com.lsla.lslanoe.domain.repository.version.Version;

import com.lsla.lslanoe.applicationService.queryService.FileVO;
import com.lsla.lslanoe.applicationService.queryService.FolderNodeVO;
import com.lsla.lslanoe.applicationService.queryService.VersionVO;
import org.junit.jupiter.api.Test;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    **用例八 的多组复杂场景评估** .
    它把"文件夹与文件的各种复杂变化"编成一组场景 , 逐个过 cmpDiff ,
    打印可读结论 , 并按各场景预先写死的期望逐项核对 .
    输出同时写进 testOutPut/version-diff-report.txt , 便于对照与留档 .
*/
/* 影射的数据 :
    无 . 场景数据在测试方法内现造 , 不取自数据库 .
*/
/* 拥有的状态 :
    一份累积中的报告 ( StringBuilder ) , 与三个计数器 ( 断言数 / 通过数 / 失败数 ) .
    它们只活在一次运行内 .
*/
/* 职责和边界 :
    1. **只驱动公开接口** : 造 VersionVO → 调 VersionDiffEngine.cmpDiff → 读 VersionDiff .
       不触碰 File / Version / Mapper , 故它验证的是"引擎对入参的解释" .
    2. **期望写死** : 每个场景声明"应该看到哪些操作" ,
       而不是"把跑出来的结果当答案" .
    3. 边界 : 不测并发 , 不测装载 , 不测数据库 .
*/
/* 一致性 :
    竞写 : 不存在 —— 单线程 , 无共享状态 .
    原子性 : 评估逐项累加 ; 某一项失败不中止其余场景 ( 好把问题一次看全 ) ,
           最终统一以断言收口 .
*/
class VersionDiffComplexScenarioTest {

    private static final Long REPO = 1L;
    private static final Instant T0 = Instant.parse("2026-01-01T00:00:00Z");
    private static final Instant T1 = Instant.parse("2026-03-01T00:00:00Z");

    /* 报告落盘位置 : 项目根的 testOutPut/ 下 . */
    private static final Path OUT_DIR = Path.of("testOutPut");
    private static final Path OUT_FILE = OUT_DIR.resolve("version-diff-report.txt");

    private final StringBuilder report = new StringBuilder();
    private int checks;
    private int passed;
    private int failed;

    /* 职责实现 :
        跑完全部场景 , 打印报告 , 落盘 , 最后统一断言 .
    */
    @Test
    void 复杂文件夹变化多组场景评估() throws Exception {
        try {
            head("用例八 : cmpDiff 复杂文件夹变化多组场景评估",
                    "引擎口径 : 文件以 intnlFileId 为主键 ; 文件夹只判路径有 / 没有 .");

            group("A 组 : 目录结构本身的变化");
            nestedDirectoryAdded();
            deepDirectoryRemoved();
            directoryRenamed();
            filesScatteredAcrossDirectories();

            group("B 组 : 文件在目录之间的移动");
            sameNameAcrossDirectories();
            renameInPlace();
            renameAndRelocate();
            moveAndChangeContent();
            twoFilesSwapDirectories();

            group("C 组 : 原地变化");
            contentChangedInPlace();
            metadataOnlyChanged();
            identicalFilesProduceNothing();

            group("D 组 : 身份边角");
            samePathDifferentIdentity();
            identityMissingFallsBackToPath();
            identitySharedByMultiplePaths();
            singleFileRepo();

            group("E 组 : 综合重构");
            bigRefactor();

            footer();
        } finally {
            writeReport();
        }
        assertTrue(failed == 0, "有 " + failed + " 项断言未通过 , 详见 " + OUT_FILE.toAbsolutePath());
    }

    /* ---------------- A 组 ---------------- */

    /* 场景 : 嵌套目录一次性出现 ( 含中间目录 ) . */
    private void nestedDirectoryAdded() {
        VersionVO before = vo(100L, tree("docs"), files(
                f("docs/readme.md", 100, "r1", 11L)));
        VersionVO after = vo(101L, tree("docs",
                "docs/guide", "docs/guide/deep", "docs/guide/deep/deeper"),
                files(
                        f("docs/readme.md", 100, "r1", 11L),
                        f("docs/guide/intro.md", 200, "g1", 12L),
                        f("docs/guide/deep/api.md", 300, "g2", 13L),
                        f("docs/guide/deep/deeper/x.md", 400, "g3", 14L)));

        evaluate("嵌套目录一次性出现", "中间目录也必须各自成一条新增 ( guide / deep / deeper 三条 )",
                before, after,
                ops("docs/guide/intro.md", "ADDED",
                        "docs/guide/deep/api.md", "ADDED",
                        "docs/guide/deep/deeper/x.md", "ADDED"),
                3, 0, 1);
    }

    /* 场景 : 整棵深层目录被删掉 . */
    private void deepDirectoryRemoved() {
        VersionVO before = vo(100L, tree("",
                "src", "src/main", "src/main/java", "src/main/java/app"),
                files(
                        f("src/main/java/app/A.java", 100, "a", 21L),
                        f("src/main/java/app/B.java", 200, "b", 22L),
                        f("keep.txt", 10, "k", 23L)));
        VersionVO after = vo(101L, tree(""), files(f("keep.txt", 10, "k", 23L)));

        evaluate("深层目录整棵删除", "目录逐层成条删除 ( src / src/main / src/main/java / app 四条 ) ; 其下文件各成一条删除",
                before, after,
                ops("src/main/java/app/A.java", "REMOVED",
                        "src/main/java/app/B.java", "REMOVED"),
                0, 4, 1);
    }

    /* 场景 : 目录改名 —— 目录层只表现为"删一个增一个", 文件层靠身份判出移动 . */
    private void directoryRenamed() {
        VersionVO before = vo(100L, tree("docs"),
                files(f("docs/a.txt", 100, "a", 31L),
                        f("docs/b.txt", 100, "b", 32L)));
        VersionVO after = vo(101L, tree("manuals"),
                files(f("manuals/a.txt", 100, "a", 31L),
                        f("manuals/b.txt", 100, "b", 32L)));

        evaluate("目录改名 docs → manuals",
                "目录层: 删 docs 增 manuals ( 不推断搬家 ) ; 文件层: 两条换目录",
                before, after,
                ops("manuals/a.txt", "MOVED:RELOCATED",
                        "manuals/b.txt", "MOVED:RELOCATED"),
                1, 1, 0,
                "观察 : 目录本身没有身份 , 故它只能显示成\"删一个 / 增一个\" ; "
                        + "而它下面的文件因为身份稳定 , 被正确判成两条\"路径移动\" .");
    }

    /* 场景 : 一个目录被拆掉 , 文件散到多个新目录 . */
    private void filesScatteredAcrossDirectories() {
        VersionVO before = vo(100L, tree("flat"),
                files(f("flat/x.md", 100, "x", 41L),
                        f("flat/y.md", 100, "y", 42L),
                        f("flat/z.md", 100, "z", 43L)));
        VersionVO after = vo(101L, tree("a", "b", "c"),
                files(f("a/x.md", 100, "x", 41L),
                        f("b/y.md", 100, "y", 42L),
                        f("c/z.md", 100, "z", 43L)));

        evaluate("一个目录拆成三个", "三条换目录移动 ; 目录层 1 删 3 增 ( a / b / c )",
                before, after,
                ops("a/x.md", "MOVED:RELOCATED",
                        "b/y.md", "MOVED:RELOCATED",
                        "c/z.md", "MOVED:RELOCATED"),
                3, 1, 0);
    }

    /* ---------------- B 组 ---------------- */

    /* 场景 : 同名文件换目录 . */
    private void sameNameAcrossDirectories() {
        VersionVO before = vo(100L, tree("inbox"), files(f("inbox/report.pdf", 900, "p", 51L)));
        VersionVO after = vo(101L, tree("archive"), files(f("archive/report.pdf", 900, "p", 51L)));

        evaluate("同名文件换目录", "RELOCATED ; 内容未变",
                before, after, ops("archive/report.pdf", "MOVED:RELOCATED"), 1, 1, 0);
    }

    /* 场景 : 同目录改名 . */
    private void renameInPlace() {
        VersionVO before = vo(100L, tree("dir"), files(f("dir/old.txt", 10, "o", 61L)));
        VersionVO after = vo(101L, tree("dir"), files(f("dir/new.txt", 10, "o", 61L)));

        evaluate("同目录改名 old.txt → new.txt", "RENAMED ; 目录无增删",
                before, after, ops("dir/new.txt", "MOVED:RENAMED"), 0, 0, 0);
    }

    /* 场景 : 改名同时换目录 . */
    private void renameAndRelocate() {
        VersionVO before = vo(100L, tree("a"), files(f("a/x.txt", 10, "x", 71L)));
        VersionVO after = vo(101L, tree("b"), files(f("b/y.txt", 10, "x", 71L)));

        evaluate("改名并换目录", "RENAMED_AND_RELOCATED ( 不硬塞进改名或移动 )",
                before, after, ops("b/y.txt", "MOVED:RENAMED_AND_RELOCATED"), 1, 1, 0);
    }

    /* 场景 : 搬家同时改内容 —— 仍是一条记录 . */
    private void moveAndChangeContent() {
        VersionVO before = vo(100L, tree("a"), files(f("a/log.bin", 100, "h1,h2", 81L)));
        VersionVO after = vo(101L, tree("b"), files(f("b/log.bin", 140, "h1,h3,h4", 81L)));

        evaluate("搬家同时改内容", "仍是一条 MOVED , contentChanged = true , 不拆两条",
                before, after, ops("b/log.bin", "MOVED:RELOCATED"), 1, 1, 0,
                "观察 : 一次搬家带改内容 , 若拆成两条就会让人以为\"删了一个又加了一个\" .");
    }

    /* 场景 : 两个文件互换目录 . */
    private void twoFilesSwapDirectories() {
        VersionVO before = vo(100L, tree("a", "b"),
                files(f("a/one.txt", 10, "1", 91L),
                        f("b/two.txt", 10, "2", 92L)));
        VersionVO after = vo(101L, tree("a", "b"),
                files(f("b/one.txt", 10, "1", 91L),
                        f("a/two.txt", 10, "2", 92L)));

        evaluate("两文件互换目录", "两条 RELOCATED ; 目录无增删",
                before, after,
                ops("b/one.txt", "MOVED:RELOCATED",
                        "a/two.txt", "MOVED:RELOCATED"),
                0, 0, 0);
    }

    /* ---------------- C 组 ---------------- */

    /* 场景 : 原地改内容 . */
    private void contentChangedInPlace() {
        VersionVO before = vo(100L, tree("src"), files(f("src/app.c", 100, "c1,c2,c3", 101L)));
        VersionVO after = vo(101L, tree("src"), files(f("src/app.c", 120, "c1,c2,c4", 101L)));

        evaluate("原地改内容", "CONTENT_CHANGED ; 能报出差的块",
                before, after, ops("src/app.c", "CONTENT_CHANGED"), 0, 0, 0,
                "观察 : 复用 2 块 / 消失 1 块 / 新存 1 块 —— 局部改写只动命中处 .");
    }

    /* 场景 : 只改属性 . */
    private void metadataOnlyChanged() {
        VersionVO before = vo(100L, tree("etc"), files(
                f("etc/conf.ini", 50, "k1", 111L)));
        VersionVO after = vo(101L, tree("etc"), files(
                new FileVO(Path.of("etc/conf.ini"), 50, T1,
                        Set.of(PosixFilePermission.OWNER_READ, PosixFilePermission.GROUP_READ),
                        "root", "wheel", List.of("k1"), 1L, 111L)));

        evaluate("只改属性", "METADATA_CHANGED ; 属性差异逐项列出",
                before, after, ops("etc/conf.ini", "METADATA_CHANGED"), 0, 0, 0);
    }

    /* 场景 : 全同 —— 不出记录 . */
    private void identicalFilesProduceNothing() {
        VersionVO before = vo(100L, tree("same"), files(f("same/a.bin", 10, "s", 121L)));
        VersionVO after = vo(101L, tree("same"), files(f("same/a.bin", 10, "s", 121L)));

        evaluate("全同", "文件一栏为空 , 只计 unchanged = 1",
                before, after, ops(), 0, 0, 1);
    }

    /* ---------------- D 组 ---------------- */

    /* 场景 : 同路径、身份不同 —— 删一条 + 增一条 . */
    private void samePathDifferentIdentity() {
        VersionVO before = vo(100L, tree("dir"), files(f("dir/a.txt", 10, "a", 131L)));
        VersionVO after = vo(101L, tree("dir"), files(f("dir/a.txt", 10, "a", 999L)));

        evaluate("同路径不同身份", "两条 : 一条删除 + 一条新增 ( 不是\"同一文件被改写\" )",
                before, after,
                ops("dir/a.txt", "REMOVED|ADDED"), 0, 0, 0,
                "观察 : 该场景会同时产出 REMOVED 与 ADDED 各一条 ( 同路径 ) ; "
                        + "下方\"文件夹\"一栏不动 , 因为它与目录无关 .");
        /* 该场景同路径出现两条记录 , 故单独核对条数 . */
        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        check("同路径不同身份 → 恰两条记录", diff.files().size() == 2,
                "实际 " + diff.files().size() + " 条");
    }

    /* 场景 : 身份缺失时退回按路径配对 . */
    private void identityMissingFallsBackToPath() {
        VersionVO before = vo(100L, tree("d"), files(f("d/a.txt", 10, "h1", null)));
        VersionVO after = vo(101L, tree("d"), files(f("d/a.txt", 20, "h2", null)));

        evaluate("身份缺失退回路径配对", "同路径按内容判出 CONTENT_CHANGED ; 并写明退化",
                before, after, ops("d/a.txt", "CONTENT_CHANGED"), 0, 0, 0,
                "观察 : 身份缺失时不会乱判搬家 , 只会少说话 —— 这一点由 notes 说明 .");
    }

    /* 场景 : 一个身份被多个路径共用 ( 内容相同所致 ) . */
    private void identitySharedByMultiplePaths() {
        VersionVO before = vo(100L, tree("x", "y"),
                files(f("x/same.bin", 10, "dup", 141L),
                        f("y/same.bin", 10, "dup", 141L)));
        VersionVO after = vo(101L, tree("z"), files(f("z/same.bin", 10, "dup", 141L)));

        evaluate("同一身份被多个路径共用", "先按同路径配 , 剩下的按序配 ; 必有 notes 提示",
                before, after,
                ops("z/same.bin", "MOVED:RELOCATED",
                        "y/same.bin", "REMOVED"),
                1, 2, 0,
                "观察 : 身份由内容投票得来 , 内容相同的两个文件本就会共用身份 , "
                        + "故\"哪一对才是真实那次移动\"无法确定 —— 引擎只保证结论确定 , 不保证唯一真相 .");

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        check("身份复用必须写进 notes",
                diff.notes().stream().anyMatch(n -> n.contains("共用")),
                "notes = " + diff.notes());
    }

    /* 场景 : 单文件型 repo ( folderStructure 为 null ) . */
    private void singleFileRepo() {
        VersionVO before = new VersionVO(REPO, 100L, T0, Path.of("/t"),
                List.of(f("", 500, "b1,b2", 151L)), null);
        VersionVO after = new VersionVO(REPO, 101L, T0, Path.of("/t"),
                List.of(f("", 700, "b1,b3,b4", 151L)), null);

        evaluate("单文件型 repo", "路径为空 ; 内容变 ; 文件夹一栏必为空",
                before, after, ops("", "CONTENT_CHANGED"), 0, 0, 0);
    }

    /* ---------------- E 组 : 综合 ---------------- */

    /* 场景 : 一次重构里同时出现增删目录 、移动改名 、改内容 、改属性 、不动 . */
    private void bigRefactor() {
        VersionVO before = vo(100L,
                tree("", "docs", "docs/api", "docs/api/v1",
                        "src", "src/core", "src/legacy", "assets"),
                files(
                        f("docs/api/v1/readme.md", 100, "r1", 161L),      /* 换目录 */
                        f("docs/api/v1/spec.md", 200, "s1,s2", 162L),     /* 换目录 + 改名 */
                        f("src/core/core.c", 300, "c1,c2", 163L),         /* 改内容 */
                        f("src/legacy/old.c", 400, "o1", 164L),           /* 删除 */
                        f("assets/logo.png", 500, "l1", 165L),            /* 只改属性 */
                        f("assets/keep.bin", 50, "k1", 166L),             /* 不动 */
                        f("docs/api/v1/gone.md", 60, "g1", 167L)));       /* 删除 */

        VersionVO after = vo(101L,
                tree("", "docs", "docs/api", "docs/api/v2",
                        "src", "src/core", "assets"),
                files(
                        f("docs/api/v2/readme.md", 100, "r1", 161L),
                        f("docs/api/v2/specification.md", 200, "s1,s2", 162L),
                        f("src/core/core.c", 380, "c1,c3", 163L),
                        f("assets/logo.png", 500, "l1", 165L),            /* 属性在下面覆盖 */
                        f("assets/keep.bin", 50, "k1", 166L)));

        /* 让 logo 的属性真的变 ( 时间 + 权限 ) . */
        List<FileVO> withAttr = new ArrayList<>(after.files());
        withAttr.removeIf(x -> x.relativePath().toString().equals("assets/logo.png"));
        withAttr.add(new FileVO(Path.of("assets/logo.png"), 500, T1,
                Set.of(PosixFilePermission.OWNER_READ, PosixFilePermission.OTHERS_READ),
                "u", "g", List.of("l1"), 1L, 165L));
        after = new VersionVO(REPO, 101L, T0, Path.of("/target"), withAttr,
                after.folderStructure());

        evaluate("综合重构 ( 7 → 5 文件 )",
                "换目录 / 换目录兼改名 / 改内容 / 只改属性 / 不动 / 两条删除 , 一次全中",
                before, after,
                ops("docs/api/v2/readme.md", "MOVED:RELOCATED",
                        "docs/api/v2/specification.md", "MOVED:RENAMED_AND_RELOCATED",
                        "src/core/core.c", "CONTENT_CHANGED",
                        "assets/logo.png", "METADATA_CHANGED",
                        "src/legacy/old.c", "REMOVED",
                        "docs/api/v1/gone.md", "REMOVED"),
                1, 2, 1,
                "观察 : 目录层只有\"新增 v2 / 删除 v1\"两条 ; v1 下的文件并没有随目录整体消失 , "
                        + "而是以身份被认成\"换目录\"继续存在 —— 这正是身份主键的价值 .");
    }

    /* ---------------- 评估与渲染 ---------------- */

    /* 职责实现 :
        跑一个场景 , 渲染报告 , 并按期望逐项核对 .
    */
    /* 接口职责 :
        期望包括 : 文件操作集合 ( 路径 → 操作 [ : 移动形态 ] ) ,
        以及文件夹新增 / 删除条数 与 unchanged 计数 .
        任何一项不符 , 都并入失败累计 , 不中断后续场景 .
    */
    private void evaluate(String name, String intent, VersionVO before, VersionVO after,
            Map<String, String> expectedOps, int expectFoldersAdded, int expectFoldersRemoved,
            int expectUnchanged, String... observations) {

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        DiffSummary s = diff.summary();

        StringBuilder b = new StringBuilder();
        b.append('\n').append("=== 场景 : ").append(name).append(" ===\n");
        b.append("  意图   : ").append(intent).append('\n');
        b.append(String.format("  两版   : A=%d 文件 / B=%d 文件%n",
                before.files().size(), after.files().size()));
        b.append(String.format("  文件夹 : 新增 %d , 删除 %d%n",
                countFolders(diff, true), countFolders(diff, false)));
        b.append(String.format("  文件操作 : 新增 %d | 删除 %d | 移动 %d ( 改名 %d / 换目录 %d )"
                        + " | 内容变 %d | 属性变 %d | 未变 %d%n",
                s.added(), s.removed(), s.moved(), s.renamed(), s.relocated(),
                s.contentChanged(), s.metadataChanged(), s.unchanged()));
        b.append(String.format("  字节   : 新增 %d B | 可回收 %d B | 改写 %d B%n",
                s.bytesAdded(), s.bytesRemoved(), s.bytesModified()));
        b.append(String.format("  chunk  : 前 %d 后 %d | 复用 %d | 新存 %d | 可回收 %d%n",
                diff.chunkDelta().chunksBefore(), diff.chunkDelta().chunksAfter(),
                diff.chunkDelta().sharedChunks(), diff.chunkDelta().onlyInAfter(),
                diff.chunkDelta().onlyInBefore()));
        b.append("  明细   :\n");
        for (FileDiff f : diff.files()) {
            b.append("    ").append(pad(opText(f))).append(' ');
            if (f.operation() == FileDiff.FileOperation.MOVED) {
                b.append(f.previousPath()).append(" → ").append(f.path());
            } else {
                b.append(f.path().toString().isEmpty() ? "(根)" : f.path());
            }
            b.append("   ").append(f.explanation()).append('\n');
        }
        for (FolderDiff fd : diff.folders()) {
            b.append("    ").append(pad("目录" + (fd.kind() == FolderDiff.FolderChangeKind.ADDED
                    ? "新增" : "删除"))).append(' ')
                    .append(fd.path().toString().isEmpty() ? "(根)" : fd.path()).append('\n');
        }
        if (!diff.notes().isEmpty()) {
            b.append("  说明   :\n");
            diff.notes().forEach(n -> b.append("    - ").append(n).append('\n'));
        }
        for (String o : observations) {
            b.append("  ").append(o.replaceFirst("^观察 : ", "观察   : ")).append('\n');
        }

        /* 逐项核对 . */
        /* 同路径可能同时有删除与新增 , 故用"路径 → 操作集合"表达 . */
        Map<String, Set<String>> actualByPath = new TreeMap<>();
        for (FileDiff f : diff.files()) {
            actualByPath.computeIfAbsent(pathKey(f), k -> new TreeSet<>()).add(opText(f));
        }
        Map<String, Set<String>> expectedByPath = new TreeMap<>();
        expectedOps.forEach((p, op) -> {
            for (String one : op.split("\\|")) {
                expectedByPath.computeIfAbsent(p, k -> new TreeSet<>()).add(one.trim());
            }
        });

        b.append("  评估   :\n");
        if (!actualByPath.equals(expectedByPath)) {
            b.append("    [FAIL] 文件操作集合不符\n");
            b.append("           期望 : ").append(expectedByPath).append('\n');
            b.append("           实际 : ").append(actualByPath).append('\n');
            failed++;
        } else {
            b.append("    [OK]   文件操作集合相符 (").append(expectedByPath.size()).append(" 个路径)\n");
            passed++;
        }
        checks++;

        int fa = countFolders(diff, true);
        int fr = countFolders(diff, false);
        checkAppend(b, "文件夹新增数 = " + expectFoldersAdded, fa == expectFoldersAdded,
                "实际 " + fa);
        checkAppend(b, "文件夹删除数 = " + expectFoldersRemoved, fr == expectFoldersRemoved,
                "实际 " + fr);
        checkAppend(b, "unchanged = " + expectUnchanged, s.unchanged() == expectUnchanged,
                "实际 " + s.unchanged());

        emit(b.toString());
    }

    private void checkAppend(StringBuilder b, String what, boolean ok, String detail) {
        checks++;
        if (ok) {
            passed++;
            b.append("    [OK]   ").append(what).append('\n');
        } else {
            failed++;
            b.append("    [FAIL] ").append(what).append("  ( ").append(detail).append(" )\n");
        }
    }

    private void check(String what, boolean ok, String detail) {
        checks++;
        if (ok) {
            passed++;
            emit("    [OK]   " + what);
        } else {
            failed++;
            emit("    [FAIL] " + what + "  ( " + detail + " )");
        }
    }

    /* ---------------- 渲染小工具 ---------------- */

    private void head(String title, String subtitle) {
        emit("================================================================================");
        emit(title);
        emit(subtitle);
        emit("================================================================================");
    }

    private void group(String name) {
        emit("");
        emit("--------------------------------------------------------------------------------");
        emit(name);
        emit("--------------------------------------------------------------------------------");
    }

    private void footer() {
        emit("");
        emit("================================================================================");
        emit(String.format("评估汇总 : 场景断言 %d 项 , 通过 %d , 失败 %d", checks, passed, failed));
        emit(failed == 0 ? "结论 : 全部符合预期 ." : "结论 : 存在与预期不符之处 , 见上方 [FAIL] .");
        emit("================================================================================");
        emit("");
        emit("总体观察 :");
        emit("  1. 目录没有身份 , 故目录改名只能显示成\"删一个 / 增一个\" ;");
        emit("     它下面的文件靠 intnlFileId 被正确判成\"路径移动\" —— 二者互补 , 不矛盾 .");
        emit("  2. 同一路径换了身份 , 会得到\"一条删除 + 一条新增\" —— 这是\"身份即文件\"的直接推论 .");
        emit("  3. 身份缺失 ( null ) 时只会少说话 ( 退回路径配对 + notes ) , 不会凭空造出搬家 .");
        emit("  4. 内容相同的多个文件会共用身份 , 此时配对只能保证\"结论确定\" , 不能保证\"唯一真相\" .");
    }

    private void emit(String line) {
        report.append(line).append('\n');
        System.out.printf("%s%n", line);
    }

    private void writeReport() {
        try {
            Files.createDirectories(OUT_DIR);
            Files.writeString(OUT_FILE, report.toString(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            throw new IllegalStateException("报告写入失败: " + OUT_FILE.toAbsolutePath(), e);
        }
    }

    private static int countFolders(VersionDiff diff, boolean added) {
        return (int) diff.folders().stream()
                .filter(f -> added
                        ? f.kind() == FolderDiff.FolderChangeKind.ADDED
                        : f.kind() == FolderDiff.FolderChangeKind.REMOVED)
                .count();
    }

    private static String opText(FileDiff f) {
        return switch (f.operation()) {
            case MOVED -> "MOVED:" + f.moveKind();
            default -> f.operation().name();
        };
    }

    private static String pathKey(FileDiff f) {
        return f.path().toString();
    }

    private static String pad(String s) {
        return String.format("%-24s", s);
    }

    /* ---------------- 造数据 ---------------- */

    private static Map<String, String> ops(String... pairs) {
        Map<String, String> m = new LinkedHashMap<>();
        for (int i = 0; i < pairs.length; i += 2) {
            m.put(pairs[i], pairs[i + 1]);
        }
        return m;
    }

    private static List<FileVO> files(FileVO... fs) {
        return List.of(fs);
    }

    /* 造一个文件 : 路径 / 大小 / 逗号分隔的块哈希 / 内部身份 . */
    private static FileVO f(String path, long size, String chunks, Long identity) {
        List<String> list = chunks.isEmpty() ? List.of() : List.of(chunks.split(","));
        return new FileVO(Path.of(path), size, T0,
                Set.of(PosixFilePermission.OWNER_READ), "u", "g",
                list, 1L, identity);
    }

    private static VersionVO vo(Long versionId, FolderNodeVO tree, List<FileVO> files) {
        return new VersionVO(REPO, versionId, T0, Path.of("/target"), files, tree);
    }

    /* 依目录路径清单造出整棵目录树 ( 根是空路径 , 自动补齐父子关系 ) . */
    private static FolderNodeVO tree(String... dirs) {
        Map<Path, List<Path>> children = new TreeMap<>(Comparator.comparing(Path::toString));
        children.put(Path.of(""), new ArrayList<>());
        for (String d : dirs) {
            if (d.isEmpty()) {
                continue;
            }
            Path p = Path.of(d);
            children.computeIfAbsent(p, k -> new ArrayList<>());
            for (Path cur = p; cur != null; cur = cur.getParent()) {
                children.computeIfAbsent(cur, k -> new ArrayList<>());
            }
        }
        for (Path p : new ArrayList<>(children.keySet())) {
            Path parent = p.getParent();
            if (parent == null) {
                parent = Path.of("");
            }
            children.computeIfAbsent(parent, k -> new ArrayList<>());
            if (!p.toString().isEmpty() && !children.get(parent).contains(p)) {
                children.get(parent).add(p);
            }
        }
        children.values().forEach(l -> l.sort(Comparator.comparing(Path::toString)));
        return node(Path.of(""), children);
    }

    private static FolderNodeVO node(Path path, Map<Path, List<Path>> children) {
        List<FolderNodeVO> kids = new ArrayList<>();
        List<Path> direct = children.get(path);
        if (direct != null) {
            for (Path child : direct) {
                kids.add(node(child, children));
            }
        }
        return new FolderNodeVO(path, T0, Set.of(PosixFilePermission.OWNER_READ),
                "u", "g", kids);
    }
}
