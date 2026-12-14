package com.lsla.lslanoe.domain.versionDiffEngine;

import com.lsla.lslanoe.applicationService.queryService.FileVO;
import com.lsla.lslanoe.applicationService.queryService.FolderNodeVO;
import com.lsla.lslanoe.applicationService.queryService.VersionVO;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证 cmpDiff 的口径 :
        一 , **intnlFileId 相同 = 同一个文件** , 路径只是它的属性 ;
        二 , 因此四类操作 : 移动 ( 改名 / 换目录 ) , 内容改变 , 删除消失 , 新增 ;
        三 , **文件身份不同 , 哪怕同路径 , 也是删一条 + 增一条** ;
        四 , **文件夹只判有 / 没有** : 不判迁移 , 不比属性 ;
        五 , 未变的文件不出记录 , 只进总账 .
*/
/* 一致性 :
    本测试只驱动纯函数 , 不涉及并发 .
*/
class VersionDiffEngineTest {

    private static final Long REPO = 1L;
    private static final Instant T0 = Instant.parse("2026-01-01T00:00:00Z");
    private static final Instant T1 = Instant.parse("2026-01-02T00:00:00Z");

    /* 职责实现 :
        验证同一路径、同一身份、内容变 → CONTENT_CHANGED , 并给出块级明细 .
    */
    @Test
    void 同一文件原地改内容() {
        VersionVO before = vo(100L, file("a.txt", 10, List.of("h1", "h2"), 500L));
        VersionVO after = vo(101L, file("a.txt", 12, List.of("h1", "h3"), 500L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        FileDiff d = only(diff);

        assertEquals(FileDiff.FileOperation.CONTENT_CHANGED, d.operation());
        assertEquals(Path.of("a.txt"), d.path());
        assertEquals(500L, d.intnlFileId());
        assertTrue(d.contentChanged());
        assertEquals(1, d.content().onlyInAfter(), "新增 1 块");
        assertEquals(1, d.content().onlyInBefore(), "消失 1 块");
        assertEquals(1, d.content().sharedChunks(), "复用 1 块");
        assertEquals(ContentChange.ContentBasis.CHUNK_HASHES, d.content().basis());
        assertEquals(1, diff.summary().contentChanged());
    }

    /* 职责实现 :
        验证同一身份、只有父目录变 → **路径移动** ( RELOCATED ) .
    */
    @Test
    void 同一文件换了目录() {
        VersionVO before = vo(100L, file("old/x.bin", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("new/x.bin", 10, List.of("h1"), 500L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        FileDiff d = only(diff);

        assertEquals(FileDiff.FileOperation.MOVED, d.operation());
        assertEquals(FileDiff.MoveKind.RELOCATED, d.moveKind());
        assertEquals(Path.of("new/x.bin"), d.path(), "结论落在新路径");
        assertEquals(Path.of("old/x.bin"), d.previousPath(), "旧路径单独带出");
        assertFalse(d.contentChanged(), "内容没变");
        assertEquals(1, diff.summary().moved());
        assertEquals(1, diff.summary().relocated());
        assertEquals(0, diff.summary().added(), "移动不该算新增");
        assertEquals(0, diff.summary().removed(), "移动不该算删除");
    }

    /* 职责实现 :
        验证同一身份、只有文件名变 → **重命名** ( RENAMED ) .
    */
    @Test
    void 同一文件改名() {
        VersionVO before = vo(100L, file("dir/a.txt", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("dir/b.txt", 10, List.of("h1"), 500L));

        FileDiff d = only(VersionDiffEngine.cmpDiff(before, after));

        assertEquals(FileDiff.FileOperation.MOVED, d.operation());
        assertEquals(FileDiff.MoveKind.RENAMED, d.moveKind());
        assertEquals(1, VersionDiffEngine.cmpDiff(before, after).summary().renamed());
    }

    /* 职责实现 :
        验证文件名与目录都变 → 归入 RENAMED_AND_RELOCATED , 不硬塞进任何一个 .
    */
    @Test
    void 同一文件既改名又换目录() {
        VersionVO before = vo(100L, file("a/x.txt", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("b/y.txt", 10, List.of("h1"), 500L));

        FileDiff d = only(VersionDiffEngine.cmpDiff(before, after));
        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.MoveKind.RENAMED_AND_RELOCATED, d.moveKind());
        assertEquals(1, diff.summary().moved());
        assertEquals(0, diff.summary().renamed(), "它不是纯改名");
        assertEquals(0, diff.summary().relocated(), "也不是纯换目录");
    }

    /* 职责实现 :
        验证搬家同时改内容 : **仍是一条记录** ( MOVED ) , contentChanged 为真 .
    */
    @Test
    void 搬家同时改内容仍是一条记录() {
        VersionVO before = vo(100L, file("a.bin", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("b.bin", 30, List.of("h2", "h3"), 500L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        FileDiff d = only(diff);

        assertEquals(FileDiff.FileOperation.MOVED, d.operation());
        assertTrue(d.contentChanged());
        assertEquals(1, diff.summary().moved());
        assertEquals(0, diff.summary().contentChanged(), "不重复计入内容变");
    }

    /* 职责实现 :
        验证**同路径但身份不同 → 删一条 + 增一条** ( 而不是"被顶替" ) .
    */
    /* 接口职责 :
        这是"intnlFileId 相同才是同一个文件"的直接推论 ;
        若沿用按路径为主键 , 这里会被看成"一个文件什么都没变" —— 那是错的 .
    */
    @Test
    void 同路径身份不同_是删一条加一条() {
        VersionVO before = vo(100L, file("a.txt", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("a.txt", 10, List.of("h1"), 777L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(2, diff.files().size(), "两条 : 一删一增");
        assertEquals(FileDiff.FileOperation.REMOVED,
                diff.files().stream().filter(f -> f.operation() == FileDiff.FileOperation.REMOVED)
                        .findFirst().orElseThrow().operation());
        assertEquals(FileDiff.FileOperation.ADDED,
                diff.files().stream().filter(f -> f.operation() == FileDiff.FileOperation.ADDED)
                        .findFirst().orElseThrow().operation());
        assertEquals(1, diff.summary().added());
        assertEquals(1, diff.summary().removed());
        assertEquals(0, diff.summary().unchanged(), "绝不能算成未变");
    }

    /* 职责实现 :
        验证只有前一版有 → REMOVED ; 只有后一版有 → ADDED .
    */
    @Test
    void 删除消失与新增() {
        VersionVO before = vo(100L, file("gone.bin", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("fresh.bin", 20, List.of("h2"), 501L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.FileOperation.ADDED, diffOf(diff, "fresh.bin").operation());
        assertEquals(FileDiff.FileOperation.REMOVED, diffOf(diff, "gone.bin").operation());
        assertEquals(20, diff.summary().bytesAdded());
        assertEquals(10, diff.summary().bytesRemoved());
    }

    /* 职责实现 :
        验证全同的文件**不出记录** , 只计入总账的 unchanged .
    */
    @Test
    void 完全未变的文件不出记录() {
        VersionVO before = vo(100L, file("same.bin", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("same.bin", 10, List.of("h1"), 500L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertTrue(diff.files().isEmpty(), "未变不产记录");
        assertEquals(1, diff.summary().unchanged());
    }

    /* 职责实现 :
        验证只有属性变 → METADATA_CHANGED .
    */
    @Test
    void 只改属性() {
        VersionVO before = vo(100L, file("a.txt", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, fileWithExtraPerm("a.txt", 10, List.of("h1"), 500L));

        FileDiff d = only(VersionDiffEngine.cmpDiff(before, after));

        assertEquals(FileDiff.FileOperation.METADATA_CHANGED, d.operation());
        assertFalse(d.contentChanged());
        assertEquals("permissions", d.metadata().get(0).field());
    }

    /* 职责实现 :
        验证**文件夹只判有 / 没有** : 不判迁移 , 不比属性 .
    */
    /* 接口职责 :
        - 路径对不上 → 删 ; 新路径出现 → 增 ;
        - 两版都有的目录**不出记录** ( 哪怕它的权限 / 时刻变了 ) ;
        - 目录改名不会被认成"搬家" , 就是删一个增一个 .
    */
    @Test
    void 文件夹只判增删_不判迁移与属性() {
        VersionVO before = voWithTree(100L,
                node("", List.of(node("old", List.of()), node("steady", List.of()))), List.of());
        VersionVO after = voWithTree(101L,
                node("", List.of(node("new", List.of()),
                        /* steady 两版都有 , 但属性变了 —— 按规则不得出记录 . */
                        new FolderNodeVO(Path.of("steady"), T1,
                                Set.of(PosixFilePermission.OWNER_EXECUTE), "u", "g", List.of()))),
                List.of());

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FolderDiff.FolderChangeKind.REMOVED, folderKindOf(diff, "old"));
        assertEquals(FolderDiff.FolderChangeKind.ADDED, folderKindOf(diff, "new"));
        assertEquals(2, diff.folders().size(),
                "只有 old 与 new 两条 ; steady 属性变了也不出记录 ; 根两版都有也不出");
    }

    /* 职责实现 :
        验证 chunk 层面的空间账 .
    */
    @Test
    void chunk账_复用与可回收与新存() {
        VersionVO before = vo(100L,
                file("a", 10, List.of("s1", "s2"), 500L),
                file("b", 10, List.of("s2", "only-before"), 501L));
        VersionVO after = vo(101L,
                file("a", 10, List.of("s1", "s2"), 500L),
                file("b", 10, List.of("s2", "only-after"), 501L));

        ChunkDelta d = VersionDiffEngine.cmpDiff(before, after).chunkDelta();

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

        assertEquals(FileDiff.FileOperation.CONTENT_CHANGED, only(diff).operation());
        assertTrue(diff.folders().isEmpty(), "没有目录树 , 文件夹一栏为空");
    }

    /* 职责实现 :
        验证身份缺失时**退回按路径配对** , 并写明 .
    */
    @Test
    void 身份缺失时退回按路径配对() {
        VersionVO before = vo(100L, file("a.txt", 10, List.of("h1"), null));
        VersionVO after = vo(101L, file("a.txt", 11, List.of("h2"), null));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(FileDiff.FileOperation.CONTENT_CHANGED, only(diff).operation());
        assertTrue(diff.notes().stream().anyMatch(n -> n.contains("缺少历史内部身份")));
    }

    /* 职责实现 :
        验证身份缺失时会**凭空造出搬家**吗 —— 不会 : 两侧都有身份时才能按身份配 .
    */
    @Test
    void 身份缺失的文件不会与有身份的文件互配() {
        VersionVO before = vo(100L, file("a.txt", 10, List.of("h1"), null),
                file("keep.bin", 5, List.of("k"), 501L));
        VersionVO after = vo(101L, file("b.txt", 10, List.of("h1"), 600L),
                file("keep.bin", 5, List.of("k"), 501L));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);

        assertEquals(0, diff.summary().moved(), "不得把无身份的旧文件与有身份的新文件配成搬家");
        assertEquals(1, diff.summary().added());
        assertEquals(1, diff.summary().removed());
    }

    /* 职责实现 :
        验证块清单不可用 ( 清单空而大小非零 ) 时**降级**并写明 , 不谎报未变 .
    */
    @Test
    void 清单不可用时降级为大小与修改时刻() {
        VersionVO before = vo(100L, file("big.bin", 4096, List.of(), 500L));
        VersionVO after = vo(101L, fileAt("big.bin", 4096, List.of(), 500L, T1));

        VersionDiff diff = VersionDiffEngine.cmpDiff(before, after);
        FileDiff d = only(diff);

        assertEquals(ContentChange.ContentBasis.SIZE_AND_MTIME, d.content().basis(),
                "必须声明降级");
        assertFalse(d.content().equal(), "修改时刻不同 → 视为变化");
        assertTrue(diff.notes().stream().anyMatch(n -> n.contains("精度低于逐块比对")));
    }

    /* 职责实现 :
        验证跨仓库直接拒绝 .
    */
    @Test
    void 跨仓库拒绝比对() {
        VersionVO a = vo(100L, file("a", 10, List.of("h1"), 1L));
        VersionVO b = new VersionVO(999L, 101L, T0, Path.of("/t"),
                List.of(file("a", 10, List.of("h1"), 1L)), null);

        assertThrows(IllegalArgumentException.class, () -> VersionDiffEngine.cmpDiff(a, b));
    }

    /* 职责实现 :
        验证同路径重复出现时**报错而非静默覆盖** .
    */
    @Test
    void 同一版本内路径重复即报错() {
        VersionVO bad = vo(100L,
                file("dup", 1, List.of("h1"), 1L),
                file("dup", 2, List.of("h2"), 2L));

        assertThrows(IllegalStateException.class,
                () -> VersionDiffEngine.cmpDiff(bad, vo(101L)));
    }

    /* 职责实现 :
        验证文件名 / 父目录的判据 : 顶层文件的 parent 为 null 也算"目录未变" .
    */
    @Test
    void 顶层文件改名只算改名(@TempDir Path ignored) {
        VersionVO before = vo(100L, file("a.txt", 10, List.of("h1"), 500L));
        VersionVO after = vo(101L, file("b.txt", 10, List.of("h1"), 500L));

        FileDiff d = only(VersionDiffEngine.cmpDiff(before, after));

        assertEquals(FileDiff.MoveKind.RENAMED, d.moveKind(), "parent 都是 null , 属目录未变");
        assertNull(d.before().relativePath() == null ? "x" : null);
    }

    /* ---- 造数据的小工具 ---- */

    private static VersionVO vo(Long versionId, FileVO... files) {
        return new VersionVO(REPO, versionId, T0, Path.of("/target"), List.of(files), null);
    }

    private static VersionVO voWithTree(Long versionId, FolderNodeVO root, List<FileVO> files) {
        return new VersionVO(REPO, versionId, T0, Path.of("/target"), files, root);
    }

    private static FileVO file(String path, long size, List<String> chunks, Long intnlFileId) {
        return new FileVO(Path.of(path), size, T0, Set.of(PosixFilePermission.OWNER_READ),
                "u", "g", chunks, 1L, intnlFileId);
    }

    private static FileVO fileAt(String path, long size, List<String> chunks, Long intnlFileId,
            Instant time) {
        return new FileVO(Path.of(path), size, time, Set.of(PosixFilePermission.OWNER_READ),
                "u", "g", chunks, 1L, intnlFileId);
    }

    private static FileVO fileWithExtraPerm(String path, long size, List<String> chunks,
            Long intnlFileId) {
        return new FileVO(Path.of(path), size, T0,
                Set.of(PosixFilePermission.OWNER_READ, PosixFilePermission.OWNER_EXECUTE),
                "u", "g", chunks, 1L, intnlFileId);
    }

    private static FolderNodeVO node(String path, List<FolderNodeVO> children) {
        return new FolderNodeVO(Path.of(path), T0, Set.of(PosixFilePermission.OWNER_READ),
                "u", "g", children);
    }

    private static FileDiff only(VersionDiff diff) {
        assertEquals(1, diff.files().size(), "应恰有一条文件结论: " + diff.files());
        return diff.files().get(0);
    }

    private static FileDiff diffOf(VersionDiff diff, String path) {
        return diff.files().stream()
                .filter(f -> f.path().equals(Path.of(path)))
                .findFirst().orElseThrow(() -> new AssertionError("没有该路径的结论: " + path));
    }

    private static FolderDiff.FolderChangeKind folderKindOf(VersionDiff diff, String path) {
        return diff.folders().stream()
                .filter(f -> f.path().equals(Path.of(path)))
                .findFirst().orElseThrow(() -> new AssertionError("没有该目录的结论: " + path))
                .kind();
    }
}
