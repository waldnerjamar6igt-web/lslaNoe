package com.lsla.lslanoe.Domain.VersionDiff;

import com.lsla.lslanoe.Domain.RepoQueryEngine.FileVO;
import com.lsla.lslanoe.Domain.RepoQueryEngine.FolderNodeVO;
import com.lsla.lslanoe.Domain.RepoQueryEngine.VersionVO;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证 cmpDiff 的四条判据 —— 尤其是**只有 intnlFileId 才答得出的那两条** :
        一 , 同一路径、同一身份、内容变 → 演进 ;
        二 , 同一路径、**身份变** → 被另一个文件顶替 ( 按内容永远看不出 ) ;
        三 , 两个路径、同一身份 → 搬家 ( 按路径永远看不出 ) ;
        四 , 整棵目录的身份集合相同 → 目录搬家 ( 推断 ) .
*/
/* 一致性 :
    本测试只驱动纯函数 , 不涉及并发 .
*/
class VersionDiffEngineTest {

    private static final Long REPO = 1L;
    private static final Instant T0 = Instant.parse("2026-01-01T00:00:00Z");

    /* 职责实现 :
        验证同路径同身份下的三种结论 : 内容变 / 只属性变 / 全同 .
    */
    @Test
    void 同路径同身份的三种结论() {
        VersionVO before = vo(100L, List.of(
                file("a.txt", 10, List.of("h1", "h2"), 500L),
                file("b.txt", 10, List.of("h1"), 501L),
                file("c.txt", 10, List.of("h9"), 502L)));
        VersionVO after = vo(101L, List.of(
                file("a.txt", 12, List.of("h1", "h3"), 500L),      /* 内容变 */
                file("b.txt", 10, List.of("h1"), 501L),            /* 全同 */
                fileWithPerms("c.txt", 10, List.of("h9"), 502L,    /* 只有权限变 */
                        PosixFilePermission.OWNER_EXECUTE)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.ChangeKind.CONTENT_CHANGED, kindOf(diff, "a.txt"));
        assertEquals(FileDiff.ChangeKind.UNCHANGED, kindOf(diff, "b.txt"));
        assertEquals(FileDiff.ChangeKind.METADATA_CHANGED, kindOf(diff, "c.txt"));

        FileDiff a = diffOf(diff, "a.txt");
        assertEquals(1, a.content().onlyInAfter(), "新增 1 块");
        assertEquals(1, a.content().onlyInBefore(), "消失 1 块");
        assertEquals(1, a.content().sharedChunks(), "复用 1 块");
        assertEquals(List.of(1), a.content().firstChangedChunkIndexes());
    }

    /* 职责实现 :
        验证**同路径、同内容、不同身份**被判为"被顶替"而非"未变" .
    */
    /* 接口职责 :
        这是本条用例最要紧的一个断言 :
        若不用 intnlFileId , 这个文件看起来"完全没动" ;
        实际上它已经被另一个文件替换掉了 ( 例如删除后重新拷入 ) .
    */
    @Test
    void 同路径同内容但身份不同_判为被顶替() {
        VersionVO before = vo(100L, List.of(file("a.txt", 10, List.of("h1"), 500L)));
        VersionVO after = vo(101L, List.of(file("a.txt", 10, List.of("h1"), 777L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.ChangeKind.REPLACED_IDENTITY, kindOf(diff, "a.txt"));
        assertEquals(1, diff.summary().replacedIdentity());
        assertEquals(0, diff.summary().unchanged(), "绝不能被算成未变");
        assertTrue(diffOf(diff, "a.txt").content().equal(), "内容其实一样 , 但身份换了");
    }

    /* 职责实现 :
        验证**两个路径、同一身份**被判为搬家 , 且不再计入增删 .
    */
    @Test
    void 两个路径同一身份_判为搬家() {
        VersionVO before = vo(100L, List.of(file("old/x.bin", 10, List.of("h1"), 500L)));
        VersionVO after = vo(101L, List.of(file("new/y.bin", 10, List.of("h1"), 500L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(1, diff.moves().size());
        MovedFile m = diff.moves().get(0);
        assertEquals(Path.of("old/x.bin"), m.from());
        assertEquals(Path.of("new/y.bin"), m.to());
        assertEquals(500L, m.intnlFileId());
        assertTrue(!m.contentChanged(), "纯改名 , 内容未变");

        assertEquals(1, diff.summary().moved());
        assertEquals(0, diff.summary().added(), "搬家不该再算成新增");
        assertEquals(0, diff.summary().removed(), "搬家不该再算成删除");
    }

    /* 职责实现 :
        验证搬家且内容同时变化时 , contentChanged 为真 .
    */
    @Test
    void 搬家同时改内容() {
        VersionVO before = vo(100L, List.of(file("a.bin", 10, List.of("h1"), 500L)));
        VersionVO after = vo(101L, List.of(file("b.bin", 30, List.of("h2", "h3"), 500L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertTrue(diff.moves().get(0).contentChanged());
        assertEquals(2, diff.chunkDelta().onlyInAfter());
        assertEquals(1, diff.chunkDelta().onlyInBefore());
    }

    /* 职责实现 :
        验证整棵目录按身份集合相同被判为目录搬家 .
    */
    @Test
    void 目录整体搬家由身份集合推断() {
        VersionVO before = voWithTree(100L,
                node("", List.of(node("old", List.of()))),
                List.of(file("old/a.txt", 10, List.of("h1"), 500L),
                        file("old/b.txt", 10, List.of("h2"), 501L)));
        VersionVO after = voWithTree(101L,
                node("", List.of(node("new", List.of()))),
                List.of(file("new/a.txt", 10, List.of("h1"), 500L),
                        file("new/b.txt", 10, List.of("h2"), 501L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(1, diff.movedFolders().size());
        MovedFolder f = diff.movedFolders().get(0);
        assertEquals(Path.of("old"), f.from());
        assertEquals(Path.of("new"), f.to());
        assertEquals(List.of(500L, 501L), f.intnlFileIds());
        assertTrue(diff.notes().stream().anyMatch(n -> n.contains("推断")),
                "必须声明这是推断 , 不是事实");
    }

    /* 职责实现 :
        验证目录增删与目录属性变化各自成条 .
    */
    @Test
    void 目录的增删与属性变化() {
        VersionVO before = voWithTree(100L,
                node("", List.of(node("gone", List.of()))), List.of());
        VersionVO after = voWithTree(101L,
                node("", List.of(node("fresh", List.of()))), List.of());

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FolderDiff.FolderChangeKind.REMOVED, folderKindOf(diff, "gone"));
        assertEquals(FolderDiff.FolderChangeKind.ADDED, folderKindOf(diff, "fresh"));
        /* 根两侧都在且属性未变 . */
        assertEquals(FolderDiff.FolderChangeKind.UNCHANGED, folderKindOf(diff, ""));
    }

    /* 职责实现 :
        验证 chunk 层面的空间账 : 复用 / 可回收 / 新存 .
    */
    /* 接口职责 :
        这条账直接决定"删掉旧版能省多少" :
        只有只在前一版出现的块 , 删掉前一版之后才可回收 .
    */
    @Test
    void chunk账_复用与可回收与新存() {
        VersionVO before = vo(100L, List.of(
                file("a", 10, List.of("s1", "s2"), 500L),
                file("b", 10, List.of("s2", "only-before"), 501L)));
        VersionVO after = vo(101L, List.of(
                file("a", 10, List.of("s1", "s2"), 500L),
                file("b", 10, List.of("s2", "only-after"), 501L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        ChunkDelta d = diff.chunkDelta();

        assertEquals(3, d.chunksBefore(), "s1,s2,only-before");
        assertEquals(1, d.onlyInBefore());
        assertEquals(1, d.onlyInAfter());
        assertEquals(2, d.sharedChunks(), "s1 与 s2 两版都用");
        assertEquals(d.chunksAfter(), d.sharedChunks() + d.onlyInAfter(), "恒等式");
        assertEquals(d.chunksBefore(), d.sharedChunks() + d.onlyInBefore(), "恒等式");
    }

    /* 职责实现 :
        验证单文件型 repo ( folderStructure 为 null ) 也能比对 .
    */
    @Test
    void 单文件型repo可对比() {
        VersionVO before = new VersionVO(REPO, 100L, T0, Path.of("/t"),
                List.of(file("", 10, List.of("h1"), 500L)), null);
        VersionVO after = new VersionVO(REPO, 101L, T0, Path.of("/t"),
                List.of(file("", 12, List.of("h1", "h2"), 500L)), null);

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.ChangeKind.CONTENT_CHANGED, kindOf(diff, ""));
        assertTrue(diff.folders().isEmpty(), "没有目录树 , 目录一栏为空");
    }

    /* 职责实现 :
        验证身份缺失时**不凭空造出差异** , 并在 notes 里说明退化 .
    */
    @Test
    void 身份缺失时退化为路径与内容比对() {
        VersionVO before = vo(100L, List.of(file("a.txt", 10, List.of("h1"), null)));
        VersionVO after = vo(101L, List.of(file("a.txt", 11, List.of("h2"), null)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.ChangeKind.CONTENT_CHANGED, kindOf(diff, "a.txt"));
        assertEquals(0, diff.summary().replacedIdentity(), "身份缺失时不得判'被顶替'");
        assertTrue(diff.notes().stream().anyMatch(n -> n.contains("缺少历史内部身份")));
    }

    /* 职责实现 :
        验证"没装内容"时**不谎报未变** .
    */
    /* 接口职责 :
        若 VO 里清单为空而大小非零 , 说明内容没装进来 ;
        此时默认"两张空表相同"会得出"未变"的假结论 ——
        那等于替备份机制假设"空清单就是空内容" . 本引擎不做这种假设 .
    */
    @Test
    void 清单为空而大小非零时不得声称未变() {
        VersionVO before = vo(100L, List.of(file("big.bin", 4096, List.of(), 500L)));
        VersionVO after = vo(101L, List.of(file("big.bin", 4096, List.of(), 500L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertFalse(diffOf(diff, "big.bin").content().equal(), "不可验证 , 不得说相同");
        assertEquals(FileDiff.ChangeKind.CONTENT_CHANGED, kindOf(diff, "big.bin"));
        assertTrue(diff.notes().stream().anyMatch(n -> n.contains("无法验证")));
    }

    /* 职责实现 :
        验证真正的空文件 ( 大小为 0 , 清单为空 ) 仍然判为未变 —— 不能把上一条做过头 .
    */
    @Test
    void 真正的空文件仍判为未变() {
        VersionVO before = vo(100L, List.of(file("empty.txt", 0, List.of(), 500L)));
        VersionVO after = vo(101L, List.of(file("empty.txt", 0, List.of(), 500L)));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertTrue(diffOf(diff, "empty.txt").content().equal());
        assertEquals(FileDiff.ChangeKind.UNCHANGED, kindOf(diff, "empty.txt"));
    }

    /* 职责实现 :
        验证跨仓库直接拒绝 —— 比出来的结论会是假的 .
    */
    @Test
    void 跨仓库拒绝比对() {
        VersionVO a = vo(100L, List.of(file("a", 10, List.of("h1"), 1L)));
        VersionVO b = new VersionVO(999L, 101L, T0, Path.of("/t"),
                List.of(file("a", 10, List.of("h1"), 1L)), null);

        assertThrows(IllegalArgumentException.class, () -> VersionDiffEngine.cmpDiff(a, b));
    }

    /* 职责实现 :
        验证同一路径重复出现时**报错而非静默覆盖** .
    */
    @Test
    void 同一版本内路径重复即报错() {
        VersionVO bad = vo(100L, List.of(
                file("dup", 1, List.of("h1"), 1L),
                file("dup", 2, List.of("h2"), 2L)));

        assertThrows(IllegalStateException.class,
                () -> VersionDiffEngine.cmpDiff(bad, vo(101L, List.of())));
    }

    /* ---- 造数据的小工具 ---- */

    private static VersionVO vo(Long versionId, List<FileVO> files) {
        return new VersionVO(REPO, versionId, T0, Path.of("/target"), files, null);
    }

    private static VersionVO voWithTree(Long versionId, FolderNodeVO root, List<FileVO> files) {
        return new VersionVO(REPO, versionId, T0, Path.of("/target"), files, root);
    }

    private static FileVO file(String path, long size, List<String> chunks, Long intnlFileId) {
        return new FileVO(Path.of(path), size, T0, Set.of(PosixFilePermission.OWNER_READ),
                "u", "g", chunks, 1L, intnlFileId);
    }

    private static FileVO fileWithPerms(String path, long size, List<String> chunks,
            Long intnlFileId, PosixFilePermission extra) {
        return new FileVO(Path.of(path), size, T0,
                Set.of(PosixFilePermission.OWNER_READ, extra), "u", "g", chunks, 1L, intnlFileId);
    }

    private static FolderNodeVO node(String path, List<FolderNodeVO> children) {
        return new FolderNodeVO(Path.of(path), T0, Set.of(PosixFilePermission.OWNER_READ),
                "u", "g", children);
    }

    private static FileDiff diffOf(VersionDiff diff, String path) {
        return diff.files().stream()
                .filter(f -> f.relativePath().equals(Path.of(path)))
                .findFirst().orElseThrow(() -> new AssertionError("没有该路径的结论: " + path));
    }

    private static FileDiff.ChangeKind kindOf(VersionDiff diff, String path) {
        return diffOf(diff, path).kind();
    }

    private static FolderDiff.FolderChangeKind folderKindOf(VersionDiff diff, String path) {
        return diff.folders().stream()
                .filter(f -> f.relativePath().equals(Path.of(path)))
                .findFirst().orElseThrow(() -> new AssertionError("没有该目录的结论: " + path))
                .kind();
    }
}
