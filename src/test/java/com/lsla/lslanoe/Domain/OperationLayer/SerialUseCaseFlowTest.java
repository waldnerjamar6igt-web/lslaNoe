package com.lsla.lslanoe.Domain.OperationLayer;

import com.lsla.lslanoe.Domain.RepoQueryEngine.RepoQueryEngine;
import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Repo;
import com.lsla.lslanoe.Domain.repository.PathStatus;
import com.lsla.lslanoe.Domain.repository.PathStatusChange;
import com.lsla.lslanoe.Domain.repository.Version;
import com.lsla.lslanoe.Domain.repository.chunk.ChunkManager;
import com.lsla.lslanoe.Domain.repository.metainfo.File;
import com.lsla.lslanoe.Domain.repository.metainfo.FolderStructure;
import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.sql.SQLException;
import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Supplier;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    **串行全流程用例** : 用一份内存版持久化 ( 假的 Mapper 与假的 ChunkManager ) ,
    在一个线程里把已落地的五个用例按真实次序跑一遍 ——
    建仓库 → 备份 → 备份第二版 → 还原 → 删一个版本 → 删整个仓库 .

    它回答的问题不是"某个方法对不对" , 而是"这些用例接起来跑 , 数据库里的行
    与内存里的对象是否仍然自洽" :
    建立 / 写入 / 载入 / 读取 / 删除 之间有没有互相拆台的地方 .
*/
/* 一致性 :
    本用例不测并发 : 全程单线程 , 正是"串行状况" .
*/
class SerialUseCaseFlowTest {

    /* 职责实现 :
        串行跑完五个已落地用例 , 并在每一步核对库里的行 .
    */
    /* 接口职责 :
        一 , generateRepo : 分配 id , init 认下目标 , 落行 ;
        二 , backUpRepo : 建版本 , 逐文件切分入库 , 落版本元信息与两张引用表 ;
        三 , 再备份一版 , 使"删一个版本不该影响另一个"成为可验证的事实 ;
        四 , restoreVersionTo : 只按 versionId 载入还原档版本并写出内容 ;
        五 , removeVersion : 只清该版本的行 , chunk 与身份标记必须留着 ;
        六 , removeRepo : 连 chunk 与身份标记一并清空 .
    */
    @Test
    void 串行跑完五个用例() throws Exception {
        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        /* ---- 目标 : 一个含子目录与两个文件的目录 ---- */
        Path target = Files.createTempDirectory("flow-target");
        Files.writeString(target.resolve("a.txt"), "hello");
        Files.createDirectory(target.resolve("sub"));
        Files.writeString(target.resolve("sub/b.txt"), "world!");

        /* ---- 用例一 : generateRepo ---- */
        Repo repo = layer.generateRepo(target);
        assertNotNull(repo.getRepoId());
        assertEquals(target, repo.getTargetPath(), "init 应填好目标路径");
        assertEquals(Repo.RepoType.DIRECTORY, repo.getRepoType());
        assertTrue(mapper.repoRows.containsKey(repo.getRepoId()), "repo 行应已落库");

        /* ---- 用例二 : backUpRepo ( 第一版 ) ---- */
        Long v1 = layer.backUpRepo(repo.getRepoId());
        assertNotNull(v1);
        assertTrue(mapper.versionRows.containsKey(v1), "version 行应已落库");
        assertEquals(2, mapper.versionRows.get(v1).files.size(), "两个文件都应入库");
        assertEquals(2, mapper.chunkBytesOfRepo(repo.getRepoId()).size(),
                "两个不同内容应写成两块 chunk ( 去重交给数据库 )");
        assertFalse(mapper.table1OfVersion(v1).isEmpty(), "表1 应有该版本的引用行");
        assertFalse(mapper.table2.isEmpty(), "表2 应有身份标记");

        /* ---- 用例二 ( 第二版 ) ---- */
        Files.writeString(target.resolve("a.txt"), "hello again");
        Long v2 = layer.backUpRepo(repo.getRepoId());
        assertTrue(mapper.versionRows.containsKey(v2));
        /* 改动过的 a.txt 切成新 chunk , 未改动的 sub/b.txt 必须复用同一块 ——
           这正是"跨版本按内容去重"应当在串行流程里表现出来的样子 . */
        Set<String> shared = new HashSet<>(mapper.table1OfVersion(v1));
        shared.retainAll(mapper.table1OfVersion(v2));
        assertEquals(1, shared.size(), "只有未改动那个文件的 chunk 应当在两版间复用");
        /* 三块 : 旧 a.txt 的块 ( 还被第一版引用着 , 不能删 ) ,
           新 a.txt 的块 , 以及两版共用那块 sub/b.txt .
           复用没有额外产生字节 —— 共用的那块只有一份 . */
        assertEquals(3, mapper.chunkBytesOfRepo(repo.getRepoId()).size());

        /* ---- 用例三 : restoreVersionTo ( 还原第一版 ) ---- */
        Path out = Files.createTempDirectory("flow-restore");
        layer.restoreVersionTo(v1, out);
        assertEquals("hello", Files.readString(out.resolve("a.txt")),
                "还原的应是第一版的内容");
        assertEquals("world!", Files.readString(out.resolve("sub/b.txt")));

        /* ---- 用例三 ( 还原第二版 , 验证内容确实不同 ) ---- */
        Path out2 = Files.createTempDirectory("flow-restore2");
        layer.restoreVersionTo(v2, out2);
        assertEquals("hello again", Files.readString(out2.resolve("a.txt")));

        /* ---- 用例四 : removeVersion ( 删第一版 ) ---- */
        Set<String> chunksBefore = new HashSet<>(mapper.chunkBytesOfRepo(repo.getRepoId()).keySet());
        Map<String, Long> table2Before = new HashMap<>(mapper.table2);
        layer.removeVersion(v1);

        assertFalse(mapper.versionRows.containsKey(v1), "version 行应已删除");
        /* 这条最容易漏 : repo 行里存着"名下有哪些版本" ,
           删掉一个版本后那份列表也必须跟着少一项 ,
           否则 loadRepos 会把一个已删除的版本 id 又交回来 . */
        assertFalse(mapper.loadRepos().get(0).getVersionIds().contains(v1),
                "repo 行的版本 id 列表不得仍留着已删的那个");
        assertTrue(mapper.versionRows.containsKey(v2), "另一个版本必须还在");
        assertTrue(mapper.table1OfVersion(v1).isEmpty(), "表1 中该版本的行应已清除");
        assertFalse(mapper.table1OfVersion(v2).isEmpty(), "另一个版本的表1 行必须还在");
        assertEquals(chunksBefore, mapper.chunkBytesOfRepo(repo.getRepoId()).keySet(),
                "本用例不删 chunk 字节");
        assertEquals(table2Before, mapper.table2, "本用例不删身份标记");

        /* ---- 用例五 : removeRepo ( 删整个仓库 ) ---- */
        layer.removeRepo(repo.getRepoId());

        assertFalse(mapper.repoRows.containsKey(repo.getRepoId()), "repo 行应已删除");
        assertTrue(mapper.versionRows.isEmpty(), "其全部版本都应删除");
        assertTrue(mapper.chunkBytesOfRepo(repo.getRepoId()).isEmpty(), "chunk 字节应一并清空");
        assertTrue(mapper.table2.isEmpty(), "身份标记应一并清空");
        assertTrue(mapper.table1.isEmpty(), "表1 应一并清空");
        assertTrue(mapper.pathStatusRows.isEmpty(), "repo 状态行应一并清空");
    }

    /* 职责实现 :
        单文件 repo 的串行全流程 : 建 → 备份 → 还原 → 删 .
    */
    /* 接口职责 :
        单文件目标是"目标树退化成只有根"的那种形态 :
        它没有文件夹结构 , 唯一那个文件的相对路径为空 .
        这条路径只有真跑一遍扫描与还原才验得出来 ——
        备份时源路径为 目标根.resolve("") , 还原时落点同样是 还原根.resolve("") .
    */
    @Test
    void 单文件repo的串行流程() throws Exception {
        Path dir = Files.createTempDirectory("flow-single");
        Path file = dir.resolve("notes.txt");
        Files.writeString(file, "single file content");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(file);
        assertEquals(Repo.RepoType.FILE, repo.getRepoType(), "目标是文件 , 形态应为 FILE");

        Long v = layer.backUpRepo(repo.getRepoId());
        Version loaded = mapper.getVersionForRestore(v);
        assertNull(loaded.getFolderStructure(), "单文件版本没有文件夹结构");
        assertEquals(1, loaded.getFiles().size(), "应恰好一个文件");
        assertEquals("", loaded.getFiles().get(0).getRelativePath().toString(),
                "它自己就是目标根 , 相对路径为空");
        assertFalse(loaded.getFiles().get(0).getChunkHashList().isEmpty(), "应当切出 chunk");

        Path out = dir.resolve("restored.txt");
        layer.restoreVersionTo(v, out);
        assertEquals("single file content", Files.readString(out),
                "还原应落在还原根本身 , 不多裹一层同名目录");

        layer.removeVersion(v);
        assertFalse(mapper.versionRows.containsKey(v));
    }

    /* 职责实现 :
        验证嵌套目录树 + 只读目录能完整还原 .
    */
    /* 接口职责 :
        还原的次序是"先建目录 → 再写文件 → 最后恢复目录属性" .
        若把恢复目录属性提前 , 一个只读目录会挡住它下面文件的写入 .
        本用例造一个 r-xr-xr-x 的目录 , 里面仍有文件 ——
        这是那条例子的判别性构造 .
    */
    @Test
    void 只读目录下的文件仍能还原() throws Exception {
        Path target = Files.createTempDirectory("flow-ro");
        Path sub = target.resolve("locked");
        Files.createDirectory(sub);
        Files.writeString(sub.resolve("inner.txt"), "inside");
        Files.setPosixFilePermissions(sub,
                java.nio.file.attribute.PosixFilePermissions.fromString("r-xr-xr-x"));

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v = layer.backUpRepo(repo.getRepoId());

        Path out = Files.createTempDirectory("flow-ro-out");
        layer.restoreVersionTo(v, out);

        assertEquals("inside", Files.readString(out.resolve("locked/inner.txt")),
                "只读目录下的文件也必须写成功 —— 写文件先于恢复目录属性");
        assertEquals("r-xr-xr-x",
                java.nio.file.attribute.PosixFilePermissions.toString(
                        Files.getPosixFilePermissions(out.resolve("locked"))),
                "目录权限最后恢复 , 且确实是原值");
        /* 收尾 : 把两侧的只读目录都放开 , 否则临时目录删不掉 . */
        Files.setPosixFilePermissions(out.resolve("locked"),
                java.nio.file.attribute.PosixFilePermissions.fromString("rwxr-xr-x"));
        Files.setPosixFilePermissions(target.resolve("locked"),
                java.nio.file.attribute.PosixFilePermissions.fromString("rwxr-xr-x"));
    }

    /* 职责实现 :
        验证权限位与修改时间随还原一并恢复 .
    */
    /* 接口职责 :
        File 备份时记下原文件属性 , 还原时据以恢复 ;
        若这一步没做 , 还原出来的文件就是"内容对、属性不对" ——
        对可执行文件而言 , 那就等于还原失败 .
    */
    @Test
    void 还原恢复权限与修改时间() throws Exception {
        Path target = Files.createTempDirectory("flow-meta");
        Path f = target.resolve("run.sh");
        Files.writeString(f, "#!/bin/sh\necho hi\n");
        Files.setPosixFilePermissions(f,
                java.nio.file.attribute.PosixFilePermissions.fromString("rwxr-x---"));
        java.nio.file.attribute.FileTime mtime =
                java.nio.file.attribute.FileTime.from(java.time.Instant.parse("2020-01-02T03:04:05Z"));
        Files.setLastModifiedTime(f, mtime);

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v = layer.backUpRepo(repo.getRepoId());

        Path out = Files.createTempDirectory("flow-meta-out");
        layer.restoreVersionTo(v, out);
        Path restored = out.resolve("run.sh");

        assertEquals("rwxr-x---",
                java.nio.file.attribute.PosixFilePermissions.toString(
                        Files.getPosixFilePermissions(restored)), "权限位应恢复");
        assertEquals(mtime.toMillis(), Files.getLastModifiedTime(restored).toMillis(),
                "修改时间应恢复");
    }

    /* 职责实现 :
        验证目标在备份途中消失时 , 备份必须失败而不是产出空版本 .
    */
    /* 接口职责 :
        备份的目标是一个会动的活物 ;
        它若在扫描时已不在 , 就该当场失败 ——
        而不是落下一个没有内容的版本 .
    */
    @Test
    void 目标消失后备份必须失败() throws Exception {
        Path target = Files.createTempDirectory("flow-vanish");
        Files.writeString(target.resolve("a.txt"), "abc");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        try (var walk = Files.walk(target)) {
            walk.sorted(java.util.Comparator.reverseOrder()).forEach(p -> {
                try {
                    Files.deleteIfExists(p);
                } catch (Exception e) {
                    throw new RuntimeException(e);
                }
            });
        }

        org.junit.jupiter.api.Assertions.assertThrows(java.io.IOException.class,
                () -> layer.backUpRepo(repo.getRepoId()), "目标不存在时备份必须抛错");

        /* 关键 : 失败的备份**不得留下幽灵版本** .
           契约是"回滚则库里不曾有过它" —— 一旦回滚没生效 ,
           库里就会留下一个只有 id 而没有内容的版本 ,
           而它看起来仍是"一个版本" . */
        assertTrue(mapper.versionRows.isEmpty(),
                "备份失败后不得留下任何 version 行 , 实际: " + mapper.versionRows.keySet());
    }

    /* 职责实现 :
        验证 generateRepo 造出的 repo 可以正常维护状态 .
    */
    /* 接口职责 :
        状态维护依赖 targetPath —— 那正是 init 填进去的 ;
        故它检验的是"init 之后的对象确实可用" , 而不只是字段被赋了值 .
    */
    @Test
    void init之后的状态维护可用() throws Exception {
        Path target = Files.createTempDirectory("flow-status");
        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        assertEquals(PathStatusChange.UNCHANGED, layer.maintainRepoPathStatus(repo.getRepoId()),
                "可达路径应为未变化");

        Files.delete(target);
        assertEquals(PathStatusChange.BECAME_UNREACHABLE, layer.maintainRepoPathStatus(repo.getRepoId()),
                "路径消失后应转为异常");
        /* 落库的是本层新装载的那个 Repo , 不是上面这个 ;
           故要验证"库里记下了新状态" , 而不是查手里这个实例 . */
        assertEquals(PathStatus.UNREACHABLE, mapper.getRepoForMaintainPathStatus(repo.getRepoId()).getPathStatus(),
                "库里必须记成 UNREACHABLE");
    }

    /* 职责实现 :
        验证跨多个 chunk 的大文件能逐字节还原 .
    */
    /* 接口职责 :
        切分是流式的 : 窗口满了就强切 , 切完把余量左移 .
        这套搬运最容易错的就是"余量"与"窗口边界" ,
        而小文件只有一块 , 根本走不到那条路 ——
        故这里造一个远大于最大块长的文件 ,
        备份再还原 , 逐字节比对 .
    */
    @Test
    void 大文件跨多块还原后逐字节一致() throws Exception {
        Path target = Files.createTempDirectory("flow-big");
        byte[] big = new byte[2_500_000];
        new java.util.Random(7).nextBytes(big);
        Files.write(target.resolve("big.bin"), big);

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v = layer.backUpRepo(repo.getRepoId());

        Version loaded = mapper.getVersionForRestore(v);
        int chunks = loaded.getFiles().get(0).getChunkHashList().size();
        assertTrue(chunks > 1, "2.5MB 应切成多块 , 实际 " + chunks);

        Path out = Files.createTempDirectory("flow-big-out");
        layer.restoreVersionTo(v, out);
        org.junit.jupiter.api.Assertions.assertArrayEquals(big,
                Files.readAllBytes(out.resolve("big.bin")), "还原内容必须逐字节相同");
    }

    /* 职责实现 :
        验证内容相同的两个文件 , 其 chunk 只存一份 .
    */
    /* 接口职责 :
        上游不做内存去重 , 两个文件都会把同一块写一遍 ;
        去重发生在库侧 ( insert-or-ignore ) .
        故断言 : 字节只有一份 , 而表1 里两个版本引用同一块 .
    */
    @Test
    void 相同内容的两文件共用一块chunk() throws Exception {
        Path target = Files.createTempDirectory("flow-dup");
        Files.writeString(target.resolve("x.txt"), "same content");
        Files.writeString(target.resolve("y.txt"), "same content");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v = layer.backUpRepo(repo.getRepoId());

        assertEquals(1, mapper.chunkBytesOfRepo(repo.getRepoId()).size(),
                "两个文件内容相同 , 库中只应留一份 chunk");
        assertEquals(1, mapper.table1OfVersion(v).size(), "表1 也只应有一条引用");
        assertEquals(2, mapper.versionRows.get(v).files.size(), "但文件记录仍是两条");
    }

    /* 职责实现 :
        验证删版本留下的孤儿 chunk , 能被无头 chunk 清理收回 .
    */
    /* 接口职责 :
        用例四有意不删 chunk 字节与身份标记 , 于是它们会变成孤儿 ;
        本用例验证那条回收链路真的连得上 :
        删掉唯一引用它们的版本之后 , 清理应当把它们收干净 .
    */
    @Test
    void 删版本留下的孤儿chunk能被清理收回() throws Exception {
        Path target = Files.createTempDirectory("flow-gc");
        Files.writeString(target.resolve("a.txt"), "hello");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v = layer.backUpRepo(repo.getRepoId());
        assertEquals(1, chunkManager.bytesOfRepo(repo.getRepoId()).size());

        layer.removeVersion(v);
        assertEquals(1, chunkManager.bytesOfRepo(repo.getRepoId()).size(),
                "删版本不碰 chunk 字节 —— 于是它此刻是孤儿");

        assertEquals(1, layer.cleanHeadlessChunk(repo.getRepoId()), "应清掉这一个孤儿");
        assertTrue(chunkManager.bytesOfRepo(repo.getRepoId()).isEmpty(), "字节应已收回");
        assertTrue(mapper.table2.isEmpty(), "身份标记应一并收回");
    }

    /* 职责实现 :
        验证两个仓库互不干涉 : 删掉其中一个 , 另一个仍可还原 .
    */
    /* 接口职责 :
        chunk 行按 repoId 分区 , 故"删 A"不该动到 B 的字节与版本 .
        这是分区设计唯一真正被验证的地方 —— 单仓库用例永远看不出来 .
    */
    @Test
    void 删掉一个仓库不影响另一个仓库() throws Exception {
        Path a = Files.createTempDirectory("flow-a");
        Files.writeString(a.resolve("a.txt"), "repo A");
        Path b = Files.createTempDirectory("flow-b");
        Files.writeString(b.resolve("b.txt"), "repo B");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repoA = layer.generateRepo(a);
        Repo repoB = layer.generateRepo(b);
        Long va = layer.backUpRepo(repoA.getRepoId());
        Long vb = layer.backUpRepo(repoB.getRepoId());

        layer.removeRepo(repoA.getRepoId());

        assertFalse(mapper.repoRows.containsKey(repoA.getRepoId()));
        assertTrue(mapper.repoRows.containsKey(repoB.getRepoId()), "另一个仓库必须还在");
        assertTrue(mapper.versionRows.containsKey(vb), "另一个仓库的版本必须还在");
        assertFalse(mapper.versionRows.containsKey(va));

        Path out = Files.createTempDirectory("flow-b-out");
        layer.restoreVersionTo(vb, out);
        assertEquals("repo B", Files.readString(out.resolve("b.txt")),
                "另一个仓库仍应完好还原");
    }

    /* 职责实现 :
        验证删掉一个版本之后 , 另一个版本仍能完整还原 .
    */
    /* 接口职责 :
        这是"删版本不碰 chunk 字节与身份标记"的直接后果 :
        两版共用的那块 chunk 必须还在 ,
        否则删掉旧版就会把新版要用的内容一起抽走 .
    */
    @Test
    void 删掉一个版本后另一个版本仍可还原() throws Exception {
        Path target = Files.createTempDirectory("flow-del-one");
        Files.writeString(target.resolve("keep.txt"), "shared content");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v1 = layer.backUpRepo(repo.getRepoId());
        Long v2 = layer.backUpRepo(repo.getRepoId());

        layer.removeVersion(v1);

        Path out = Files.createTempDirectory("flow-del-one-out");
        layer.restoreVersionTo(v2, out);
        assertEquals("shared content", Files.readString(out.resolve("keep.txt")),
                "删掉旧版后 , 新版仍必须能拼回内容");

        assertTrue(chunkManager.bytesOfRepo(repo.getRepoId()).size() == 1,
                "两版内容相同 , 只应有一块 chunk");
    }

    /* 职责实现 :
        验证 repo 落行后能被重新载入 , 且载入的实例仍可用来备份 .
    */
    /* 接口职责 :
        "假持有"的兑现 : 载回来的 repo 带着目标路径与版本 id 列表 ,
        凭它就能继续走备份用例 , 不必再查一遍库 .
    */
    @Test
    void 载入的repo带着目标与版本列表() throws Exception {
        Path target = Files.createTempDirectory("flow-load");
        Files.writeString(target.resolve("a.txt"), "abc");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo created = layer.generateRepo(target);
        Long v1 = layer.backUpRepo(created.getRepoId());

        List<Repo> loaded = mapper.loadRepos();
        assertEquals(1, loaded.size());
        Repo reloaded = loaded.get(0);
        assertEquals(target, reloaded.getTargetPath());
        assertEquals(List.of(v1), reloaded.getVersionIds(), "版本 id 列表应随行载入");

        /* 凭载入的实例继续备份 , 应得到第二个版本 . */
        Long v2 = layer.backUpRepo(reloaded.getRepoId());
        assertTrue(mapper.versionRows.containsKey(v2));
    }

    /* 职责实现 :
        验证删掉整个仓库之后 , 任何载入都应失败而不是返回残骸 .
    */
    /* 接口职责 :
        行已经没了 ; 此时再按 id 载入 , 必须明确报错 ——
        静默返回一个空壳会让上层以为版本还在 .
    */
    @Test
    void 删掉仓库后再载入必须失败() throws Exception {
        Path target = Files.createTempDirectory("flow-gone");
        Files.writeString(target.resolve("a.txt"), "abc");

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(), new RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long v = layer.backUpRepo(repo.getRepoId());
        layer.removeRepo(repo.getRepoId());

        org.junit.jupiter.api.Assertions.assertThrows(IllegalStateException.class,
                () -> mapper.getVersionForRestore(v), "行已删除 , 载入必须报错");
        assertTrue(mapper.loadRepos().isEmpty());
    }

    /* ======================================================================
       假的持久化 : 内存里保存 repo 行 / version 行 / 表1 / 表2 / chunk 字节 / 状态行 .
       它只实现本用例真正走到的路径 , 其余一律抛异常 ——
       以免"看起来实现了"却藏着没被走到的行为 .
       ====================================================================== */

    /* 一条 repo 行 . */
    private static final class RepoRow {
        Long repoId;
        Path targetPath;
        Instant generateTime;
        List<Long> versionIds = new ArrayList<>();
    }

    /* 一条 version 行 : 元信息 + 全部 file ( 含 chunk 顺序表与内部身份 ) . */
    private static final class VersionRow {
        Long repoId;
        Long versionId;
        Instant generateTime;
        Path targetPath;
        FolderStructure folderStructure;
        List<File> files = new ArrayList<>();
    }

    /* 一个内存版的 Mapper . */
    private static final class InMemoryMapper implements Mapper {

        /* 这里要调假库自己的两个观察方法 , 故用具体类型而非接口 . */
        private final InMemoryChunkManager chunkManager;
        final List<String> maintainCalls = new ArrayList<>();
        private long nextRepoId = 1;
        private long nextVersionId = 100;

        final Map<Long, RepoRow> repoRows = new LinkedHashMap<>();
        final Map<Long, VersionRow> versionRows = new LinkedHashMap<>();
        final Map<Long, Set<String>> table1 = new LinkedHashMap<>();   /* versionId -> chunkHash */
        final Map<String, Long> table2 = new LinkedHashMap<>();        /* chunkHash -> intnlFileId */
        /* 表2 的行必须知道属于哪个 repo —— 否则清理时无法只取本 repo 的身份行 .
           真实库里它是表的一个外键列 . */
        final Map<String, Long> table2Owner = new LinkedHashMap<>();
        final Map<Long, PathStatus> pathStatusRows = new LinkedHashMap<>();
        final Map<Long, AutoBackupState> autoBackupRows = new LinkedHashMap<>();

        InMemoryMapper(InMemoryChunkManager chunkManager) {
            this.chunkManager = chunkManager;
            chunkManager.mapperOwner = this;
        }

        Set<String> table1OfVersion(Long versionId) {
            return table1.getOrDefault(versionId, Set.of());
        }

        Map<String, byte[]> chunkBytesOfRepo(Long repoId) {
            return ((InMemoryChunkManager) chunkManager).bytesOfRepo(repoId);
        }

        /* ---- repo ---- */

        @Override
        public Repo generateRepo() {
            RepoRow row = new RepoRow();
            row.repoId = nextRepoId++;
            row.generateTime = Instant.now();
            repoRows.put(row.repoId, row);
            pathStatusRows.put(row.repoId, PathStatus.REACHABLE);
            return Mapper.newRepo(row.repoId, null, row.generateTime, List.of(),
                    pathStatusRows.get(row.repoId));
        }

        @Override
        public List<Repo> loadRepos() {
            List<Repo> repos = new ArrayList<>();
            for (RepoRow row : repoRows.values()) {
                repos.add(Mapper.newRepo(row.repoId, row.targetPath, row.generateTime,
                        row.versionIds, pathStatusRows.getOrDefault(row.repoId, PathStatus.REACHABLE)));
            }
            return repos;
        }

        @Override
        public void saveForCleanHeadLessChunk(Repo repo) {
            /* 用例六 : 把清单里的哈希从表2 与 chunk 仓库里一并剔掉 . */
            for (String chunkHash : repo.headlessChunkHashList()) {
                table2.remove(chunkHash);
                table2Owner.remove(chunkHash);
                chunkManager.removeChunkForTest(repo.getRepoId(), chunkHash);
            }
            repo.markHeadlessChunksPersisted();
        }

        @Override
        public void save(Repo repo) {
            RepoRow row = repoRows.computeIfAbsent(repo.getRepoId(), id -> new RepoRow());
            row.repoId = repo.getRepoId();
            row.targetPath = repo.getTargetPath();
            row.generateTime = repo.getGenerateTime();
            row.versionIds = new ArrayList<>(repo.getVersionIds());
        }

        /* ---- version ---- */

        @Override
        public Version generateVersion(Long repoId) {
            RepoRow repoRow = repoRows.get(repoId);
            if (repoRow == null) {
                throw new IllegalStateException("库里没有这个 repo: " + repoId);
            }
            if (repoRow.targetPath == null) {
                throw new IllegalStateException("该 repo 尚未 init 目标路径: " + repoId);
            }
            VersionRow row = new VersionRow();
            row.repoId = repoId;
            row.versionId = nextVersionId++;
            row.generateTime = Instant.now();
            row.targetPath = repoRow.targetPath;
            versionRows.put(row.versionId, row);
            repoRow.versionIds.add(row.versionId);
            table1.put(row.versionId, new LinkedHashSet<>());
            /* 生成必须走 GENERATED 装配口 , 并把库里已有的历史身份识别表交出 ——
               这正是"声明式装载 chunk 侧数据"的那一步 . */
            return Mapper.newVersionForGenerate(row.repoId, row.versionId, row.generateTime,
                    row.targetPath, identityByChunk(repoId));
        }

        /* 本仓库全历史里 , 每块 chunk 命中过哪些内部身份 —— 表2 读出来的形状 . */
        private Map<String, Set<Long>> identityByChunk(Long repoId) {
            Map<String, Set<Long>> out = new LinkedHashMap<>();
            table2Owner.forEach((chunkHash, owner) -> {
                if (owner.equals(repoId)) {
                    out.computeIfAbsent(chunkHash, k -> new LinkedHashSet<>())
                            .add(table2.get(chunkHash));
                }
            });
            return out;
        }

        @Override
        public Version getVersionIdentity(Long versionId) {
            VersionRow row = require(versionId);
            return Mapper.newVersion(row.repoId, row.versionId, row.generateTime, row.targetPath);
        }

        @Override
        public Version getVersionMetaInfo(Long versionId) {
            VersionRow row = require(versionId);
            List<File> metaOnly = new ArrayList<>();
            for (File f : row.files) {
                metaOnly.add(new File(f.getRelativePath(), f.getSize(), f.getLastModifiedTime(),
                        f.getPermissions(), f.getOwner(), f.getGroup(), List.of(),
                        f.getFileId(), f.getVersionId(), f.getRepoId()));
            }
            return Mapper.newVersion(row.repoId, row.versionId, row.generateTime, row.targetPath,
                    row.folderStructure, metaOnly, Version.LoadScope.META_INFO);
        }

        @Override
        public Version getVersionForRestore(Long versionId) {
            VersionRow row = require(versionId);
            return Mapper.newVersion(row.repoId, row.versionId, row.generateTime, row.targetPath,
                    row.folderStructure, row.files, Version.LoadScope.CONTENT);
        }

        @Override
        public Repo getRepoForMaintainPath(Long repoId) {
            RepoRow row = repoRows.get(repoId);
            if (row == null) {
                throw new IllegalStateException("库里没有这个 repo: " + repoId);
            }
            /* 只装基本字段 : 版本 id 的引用有意不装 ( 见 Mapper 契约 ) . */
            return Mapper.newRepo(repoId, row.targetPath, row.generateTime, List.of(),
                    pathStatusRows.getOrDefault(repoId, PathStatus.REACHABLE));
        }

        @Override
        public void finishGenerateVersion(Version version) {
            VersionRow row = require(version.getVersionId());
            row.folderStructure = version.getFolderStructure();
            row.files = new ArrayList<>(version.getFiles());

            Set<String> refs = new LinkedHashSet<>();
            for (File f : row.files) {
                for (String hash : f.getChunkHashList()) {
                    refs.add(hash);
                    /* 表2 先到者定身份 , 后来者不改 —— 正是数据库侧的 insert-or-ignore . */
                    table2.putIfAbsent(hash, f.getIntnlFileId());
                    table2Owner.putIfAbsent(hash, row.repoId);
                }
            }
            table1.put(row.versionId, refs);
        }

        /* ---- 删除 ---- */

        /* 用例六 的装载 : 交出 Table1 + chunk 仓库清单的 Repo ( 不装载表2 ) . */
        @Override
        public Repo getRepoForCleanChunk(Long repoId) {
            Map<Long, Set<String>> refByVersion = new LinkedHashMap<>();
            for (VersionRow v : versionRows.values()) {
                if (v.repoId.equals(repoId)) {
                    refByVersion.put(v.versionId,
                            new LinkedHashSet<>(table1.getOrDefault(v.versionId, Set.of())));
                }
            }
            /* 第二样事实 : chunk 仓库里现存哪些哈希 . 只装载 , 不比较 . */
            Set<String> chunkStore = new LinkedHashSet<>(chunkManager.listChunkHashesForTest(repoId));
            RepoRow row = repoRows.get(repoId);
            return Mapper.newRepoForCleanChunk(repoId, row.targetPath, row.generateTime,
                    row.versionIds,
                    pathStatusRows.getOrDefault(repoId, PathStatus.REACHABLE),
                    refByVersion, chunkStore);
        }

        @Override
        public void removeVersion(Long versionId) {
            /* 只删 : version 行 , 表1 中它的行 ; chunk 字节与表2 有意不动 . */
            versionRows.remove(versionId);
            table1.remove(versionId);
            RepoRow repoRow = repoRows.values().stream()
                    .filter(r -> r.versionIds.contains(versionId)).findFirst().orElse(null);
            if (repoRow != null) {
                repoRow.versionIds.remove(versionId);
            }
        }

        @Override
        public void removeRepo(Long repoId) {
            versionRows.entrySet().removeIf(e -> e.getValue().repoId.equals(repoId));
            table1.keySet().removeIf(id -> {
                VersionRow row = versionRows.get(id);
                return row == null || row.repoId.equals(repoId);
            });
            Set<String> liveHashes = new HashSet<>();
            versionRows.values().forEach(v -> v.files.forEach(f -> liveHashes.addAll(f.getChunkHashList())));
            table2.keySet().removeIf(h -> !liveHashes.contains(h));
            table2Owner.keySet().removeIf(h -> !table2.containsKey(h));
            ((InMemoryChunkManager) chunkManager).clearRepo(repoId);
            autoBackupRows.remove(repoId);
            pathStatusRows.remove(repoId);
            repoRows.remove(repoId);
        }

        /* ---- 其余 ---- */

        /* **事务必须真的回滚** : 契约说"提交则是完整版本 , 回滚则不曾存在" ,
           若这里只是 action.get() , 那么失败留下的幽灵版本永远不会被发现 ——
           测试本身就成了共犯 . 故先快照 , 失败即还原 . */
        @Override
        public <T> T withinTransaction(Supplier<T> action) throws SQLException {
            Snapshot before = snapshot();
            try {
                return action.get();
            } catch (RuntimeException e) {
                restore(before);
                throw e;
            }
        }

        private static final class Snapshot {
            Map<Long, RepoRow> repoRows;
            Map<Long, VersionRow> versionRows;
            Map<Long, Set<String>> table1;
            Map<String, Long> table2;
            Map<Long, PathStatus> pathStatusRows;
            Map<Long, AutoBackupState> autoBackupRows;
            Map<Long, Map<String, byte[]>> chunkBytes;
        }

        private Snapshot snapshot() {
            Snapshot snap = new Snapshot();
            snap.repoRows = new LinkedHashMap<>();
            repoRows.forEach((k, v) -> {
                RepoRow c = new RepoRow();
                c.repoId = v.repoId;
                c.targetPath = v.targetPath;
                c.generateTime = v.generateTime;
                c.versionIds = new ArrayList<>(v.versionIds);
                snap.repoRows.put(k, c);
            });
            snap.versionRows = new LinkedHashMap<>();
            versionRows.forEach((k, v) -> {
                VersionRow c = new VersionRow();
                c.repoId = v.repoId;
                c.versionId = v.versionId;
                c.generateTime = v.generateTime;
                c.targetPath = v.targetPath;
                c.folderStructure = v.folderStructure;
                c.files = new ArrayList<>(v.files);
                snap.versionRows.put(k, c);
            });
            snap.table1 = new LinkedHashMap<>();
            table1.forEach((k, v) -> snap.table1.put(k, new LinkedHashSet<>(v)));
            snap.table2 = new LinkedHashMap<>(table2);
            snap.pathStatusRows = new LinkedHashMap<>(pathStatusRows);
            snap.autoBackupRows = new LinkedHashMap<>(autoBackupRows);
            InMemoryChunkManager cm = (InMemoryChunkManager) chunkManager;
            snap.chunkBytes = cm.snapshotBytes();
            return snap;
        }

        private void restore(Snapshot snap) {
            repoRows.clear();
            repoRows.putAll(snap.repoRows);
            versionRows.clear();
            versionRows.putAll(snap.versionRows);
            table1.clear();
            table1.putAll(snap.table1);
            table2.clear();
            table2.putAll(snap.table2);
            pathStatusRows.clear();
            pathStatusRows.putAll(snap.pathStatusRows);
            autoBackupRows.clear();
            autoBackupRows.putAll(snap.autoBackupRows);
            ((InMemoryChunkManager) chunkManager).restoreBytes(snap.chunkBytes);
            nextRepoId = 1 + snap.repoRows.keySet().stream().mapToLong(Long::longValue).max().orElse(0);
            nextVersionId = 100 + snap.versionRows.size();
        }

        @Override
        public Repo getRepoForMaintainPathStatus(Long repoId) {
            RepoRow row = repoRows.get(repoId);
            if (row == null) {
                throw new IllegalStateException("库里没有这个 repo: " + repoId);
            }
            return Mapper.newRepo(repoId, row.targetPath, row.generateTime, List.of(),
                    pathStatusRows.getOrDefault(repoId, PathStatus.REACHABLE));
        }

        @Override
        public void saveForMaintPthSts(Repo repo) {
            pathStatusRows.put(repo.getRepoId(), repo.getPathStatus());
            maintainCalls.add("saveForMaintPthSts:" + repo.getRepoId());
        }

        @Override
        public AutoBackupState loadAutoBackupState(Long repoId) {
            return autoBackupRows.get(repoId);
        }

        @Override
        public void saveAutoBackupState(AutoBackupState state) {
            autoBackupRows.put(state.repoId(), state);
        }

        @Override
        public List<Long> listVersionIds(Long repoId) {
            RepoRow row = repoRows.get(repoId);
            return row == null ? List.of() : List.copyOf(row.versionIds);
        }

        private VersionRow require(Long versionId) {
            VersionRow row = versionRows.get(versionId);
            if (row == null) {
                throw new IllegalStateException("库里没有这个版本: " + versionId);
            }
            return row;
        }
    }

    /* 一个内存版的 chunk 文件仓库 : 以 repoId 分区 , 同一 hash 只留第一份 . */
    private static final class InMemoryChunkManager implements ChunkManager {
        /* 表1 由 Mapper 维护 ; 清理要用它作"存活基准" , 故这里挂一个引用 . */
        private InMemoryMapper mapperOwner;

        InMemoryMapper mapper() {
            return mapperOwner;
        }

        private final Map<Long, Map<String, byte[]>> bytes = new HashMap<>();

        Map<String, byte[]> bytesOfRepo(Long repoId) {
            return bytes.getOrDefault(repoId, Map.of());
        }

        void clearRepo(Long repoId) {
            bytes.remove(repoId);
        }

        Map<Long, Map<String, byte[]>> snapshotBytes() {
            Map<Long, Map<String, byte[]>> copy = new HashMap<>();
            bytes.forEach((k, v) -> copy.put(k, new LinkedHashMap<>(v)));
            return copy;
        }

        void restoreBytes(Map<Long, Map<String, byte[]>> snap) {
            bytes.clear();
            snap.forEach((k, v) -> bytes.put(k, new LinkedHashMap<>(v)));
        }

        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            bytes.computeIfAbsent(repoId, id -> new LinkedHashMap<>()).putIfAbsent(chunkHash, content);
        }

        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            byte[] content = bytesOfRepo(repoId).get(chunkHash);
            if (content == null) {
                throw new IllegalStateException("库里没有这块 chunk: " + chunkHash);
            }
            return content;
        }

        Set<String> listChunkHashesForTest(Long repoId) {
            return bytesOfRepo(repoId).keySet();
        }

        void removeChunkForTest(Long repoId, String chunkHash) {
            bytesOfRepo(repoId).remove(chunkHash);
        }
    }

    /* 职责实现 :
        验证**首次备份**: 没有任何历史身份可识别 , 每个文件的内部身份取自身 fileId ,
        且 chunk 引用清单 ( 表1 ) 就是本版本真正用到的那些块 .
    */
    /* 接口职责 :
        首次备份是身份识别的基准点 ;
        若这一步就"认出"了什么 , 后面所有身份都是错的 .
    */
    @Test
    void 首次备份的身份等于文件自身身份() throws Exception {
        Path target = Files.createTempDirectory("identity-first");
        Files.writeString(target.resolve("a.txt"), "alpha-content");
        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(),
                new com.lsla.lslanoe.Domain.RepoQueryEngine.RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long versionId = layer.backUpRepo(repo.getRepoId());

        File a = mapper.versionRows.get(versionId).files.get(0);
        assertEquals(a.getFileId(), a.getIntnlFileId(),
                "没有历史身份可认 , 内部身份必须等于自身 fileId");
        assertFalse(mapper.table1.get(versionId).isEmpty(), "表1 应写入本版本用到的块");
        assertEquals(mapper.table1.get(versionId), mapper.table2.keySet(),
                "表2 的身份行应恰好覆盖本版本用到的块");
    }

    /* 职责实现 :
        验证**跨版本的文件历史身份识别**: 同一文件小幅改动后再备份 ,
        第二版应认出第一版的内部身份 , 而不是当成新文件 .
    */
    /* 接口职责 :
        这是整个用例二 新增能力的正题 :
        内容演进但多数块不变时 , 两版应共享同一个 intnlFileId ;
        若认不出 , 历史身份就永远接不上 , 表2 也就只是逐版重复登记 .
        同时验证**表2 只登记一次**: 先到者定身份 , 后到者不改 .
    */
    @Test
    void 内容演进的文件沿用上一版的内部身份() throws Exception {
        Path target = Files.createTempDirectory("identity-evolve");
        Path file = target.resolve("doc.txt");
        /* **必须写成多块** : 单块文件的切点只有"到文件尾"这一个 ,
           改动一个字节就换掉整块 , 命中率非 0 即 100% ——
           那种文件本就不可能被投票认出 , 也就测不出本用例要测的东西 .
           这里写 ~4MB ( 目标块长 256KB ) , 改动末尾 200 字节只影响最后一块 . */
        StringBuilder body = new StringBuilder();
        for (int i = 0; i < 60000; i++) {
            body.append("line-").append(i).append('-').append("x".repeat(40)).append('\n');
        }
        Files.writeString(file, body.toString());

        InMemoryChunkManager chunkManager = new InMemoryChunkManager();
        InMemoryMapper mapper = new InMemoryMapper(chunkManager);
        OperationLayer layer = new OperationLayer(mapper, chunkManager, new NoLockManager(),
                new com.lsla.lslanoe.Domain.RepoQueryEngine.RepoQueryEngine(mapper));

        Repo repo = layer.generateRepo(target);
        Long first = layer.backUpRepo(repo.getRepoId());
        File firstFile = mapper.versionRows.get(first).files.get(0);

        /* 只改末尾 : 少量块变化 , 其余块原样 —— 命中率应远超一半 . */
        String modified = body.substring(0, body.length() - 200) + "TAIL-CHANGED-".repeat(10) + '\n';
        Files.writeString(file, modified);

        Long second = layer.backUpRepo(repo.getRepoId());
        File secondFile = mapper.versionRows.get(second).files.get(0);

        assertNotEquals(firstFile.getFileId(), secondFile.getFileId(),
                "两个版本里的同一路径是两条不同的 file 行");
        assertEquals(firstFile.getIntnlFileId(), secondFile.getIntnlFileId(),
                "内容多数未变 , 第二版必须认出第一版的内部身份");
        assertEquals(firstFile.getIntnlFileId(), mapper.table2.values().iterator().next(),
                "表2 只登记一次 : 先到者定身份 , 后到者不改");
    }

    /* 本用例不取锁 : 门锁机制尚未落地 . */
    private static final class NoLockManager implements LockManager {
        @Override
        public void acquire(Long repoId) {
        }

        @Override
        public boolean tryAcquire(Long repoId) {
            return true;
        }

        @Override
        public void release(Long repoId) {
        }
    }
}
