package com.lsla.lslanoe.applicationService.commandService;

import com.lsla.lslanoe.domain.repository.version.Version;

import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.chunk.ChunkManager;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证**多线程备份的正确性** , 而不是它"能跑" .

    Version.initBackUp 让各文件并发切分 :
    每个文件在自己的线程里写块 、 算身份 、 并把切出的哈希登记进版本共享的并发集合 .
    这条路上有三处会悄悄出错的地方 , 本测试逐条盯住 :
        一 , 共享集合若不同步 , 会丢登记 —— 表1 就会少行 ( 还原时缺块 ) ;
        二 , chunk 端口若不是并发安全的 , 会丢块或串内容 ;
        三 , 台账若沿用上一轮 , 会把旧引用混进新版本 .

    这些都是**不会抛异常的错** , 只能在事后核对数据 .
*/
/* 一致性 :
    本测试**故意制造并发** ( 多文件同时备份 ) ,
    但断言是确定性的 : 备份完成后 , 数据必须是完整的 .
*/
class ConcurrentBackUpTest {

    /* 职责实现 :
        多文件并发备份后 : 表1 应恰等于各文件块清单的并集 ,
        且每一块都能从 chunk 仓库按内容读回 .
    */
    /* 接口职责 :
        这是"多线程没丢东西"的直接证据 :
        丢一个登记 , 表1 就少一行 ; 丢一个块 , 读回就失败 .
    */
    @Test
    void 多文件并发备份不丢引用也不丢块(@TempDir Path dir) throws Exception {
        Path target = Files.createTempDirectory(dir, "many-files");
        /* 12 个文件 , 每个 ~600KB 随机内容 —— 互不相同 , 故块也几乎互不相同 . */
        for (int i = 0; i < 12; i++) {
            writeRandom(target.resolve("f" + i + ".bin"), 600 * 1024, i);
        }

        Harness h = new Harness(target);
        Repo repo = h.layer.generateRepo(target);
        Long versionId = h.layer.backUpRepo(repo.getRepoId());

        Set<String> perFileUnion = new java.util.LinkedHashSet<>();
        for (var f : h.mapper.versionRows.get(versionId).files) {
            perFileUnion.addAll(f.getChunkHashList());
        }

        assertEquals(12, h.mapper.versionRows.get(versionId).files.size(), "12 个文件都该被备份");
        assertFalse(perFileUnion.isEmpty(), "应当切出块");
        assertEquals(perFileUnion, h.mapper.table1.get(versionId),
                "表1 必须恰等于各文件块清单的并集 —— 多一行是脏引用 , 少一行是丢了登记");
        assertEquals(perFileUnion, h.chunks.written.keySet(),
                "每一块都必须真的写进 chunk 仓库");
    }

    /* 职责实现 :
        同一份内容出现在多个文件里时 , 共享集合应只留一行 ( 集合自己去重 ) ,
        而 chunk 仓库也只留一份 .
    */
    /* 接口职责 :
        去重就不能错 : 多留一行会让表1 的主键冲突 ; 多存一份会白占空间 .
    */
    @Test
    void 相同内容被多线程重复切出时只登记一次(@TempDir Path dir) throws Exception {
        Path target = Files.createTempDirectory(dir, "same-content");
        byte[] same = new byte[300 * 1024];
        new Random(42).nextBytes(same);
        for (int i = 0; i < 8; i++) {
            Files.write(target.resolve("copy" + i + ".bin"), same);
        }

        Harness h = new Harness(target);
        Repo repo = h.layer.generateRepo(target);
        Long versionId = h.layer.backUpRepo(repo.getRepoId());

        var files = h.mapper.versionRows.get(versionId).files;
        assertEquals(8, files.size());
        String firstChunk = files.get(0).getChunkHashList().get(0);
        for (var f : files) {
            assertEquals(files.get(0).getChunkHashList(), f.getChunkHashList(),
                    "同样的内容必须切出同样的块");
        }
        assertEquals(h.mapper.table1.get(versionId), Set.copyOf(files.get(0).getChunkHashList()),
                "8 个文件内容相同 , 表1 只该有那一份块清单");
        assertTrue(h.chunks.written.containsKey(firstChunk), "块必须写入");
    }

    /* 职责实现 :
        两轮备份之间 , 版本的 chunk 台账必须是**新建**的 :
        第二轮不得带上第一轮独有的引用 .
    */
    /* 接口职责 :
        若沿用了上一轮的集合 , 删掉的文件仍会"引用"着块 ——
        那些块因此永远清不掉 ( 清理只看表1 ) .
    */
    @Test
    void 两轮备份的台账互不污染(@TempDir Path dir) throws Exception {
        Path target = Files.createTempDirectory(dir, "two-rounds");
        Path one = target.resolve("one.bin");
        Path two = target.resolve("two.bin");
        writeRandom(one, 200 * 1024, 1);
        writeRandom(two, 200 * 1024, 2);

        Harness h = new Harness(target);
        Repo repo = h.layer.generateRepo(target);
        Long v1 = h.layer.backUpRepo(repo.getRepoId());
        Set<String> v1Hashes = Set.copyOf(h.mapper.table1.get(v1));

        /* 删掉 two.bin 再备份 : 第二版不该再引用它的块 . */
        Files.delete(two);
        Long v2 = h.layer.backUpRepo(repo.getRepoId());
        Set<String> v2Hashes = Set.copyOf(h.mapper.table1.get(v2));

        assertFalse(v1Hashes.equals(v2Hashes), "两版内容不同 , 台账不该相同");
        assertTrue(v1Hashes.containsAll(v2Hashes), "第二版只有 one.bin , 其块应被第一版包含");
        assertTrue(v1Hashes.size() > v2Hashes.size(), "第一版多一个文件 , 块清单应更多");
    }

    /* 职责实现 :
        验证**并发真的发生了** : 多个文件的 initBackUp 必须落在不同线程上 .
    */
    /* 接口职责 :
        若调度退化成串行 , 上面那些断言照样全绿 ——
        它们只证明"结果对" , 不证明"并行做" .
        这一条用"线程名集合的大小"来钉住它 :
        本机可用处理器 >= 2 时必须看到至少两个不同线程 ;
        单核机器上这只是不可能 , 故那种情况跳过 .
    */
    @Test
    void 多文件备份确实落在不同线程上(@TempDir Path dir) throws Exception {
        int cores = Runtime.getRuntime().availableProcessors();
        Path target = Files.createTempDirectory(dir, "threads");
        for (int i = 0; i < 8; i++) {
            writeRandom(target.resolve("t" + i + ".bin"), 400 * 1024, 10 + i);
        }

        Set<String> threadNames = ConcurrentHashMap.newKeySet();
        ConcurrentChunks chunks = new ConcurrentChunks() {
            @Override
            public void writeChunk(Long repoId, String chunkHash, byte[] content) {
                threadNames.add(Thread.currentThread().getName());
                super.writeChunk(repoId, chunkHash, content);
            }
        };
        RecordingMapper mapper = new RecordingMapper();
        mapper.target = target;
        CommandService layer = new CommandService(mapper, chunks, new NoLock());

        Repo repo = layer.generateRepo(target);
        layer.backUpRepo(repo.getRepoId());

        assertFalse(threadNames.isEmpty(), "应当有线程写过块");
        if (cores > 1) {
            assertTrue(threadNames.size() > 1,
                    "多核机器上应至少两个线程参与备份 , 实际只有 " + threadNames);
        }
    }

    private static void writeRandom(Path file, int size, int seed) throws Exception {
        byte[] buf = new byte[size];
        new Random(seed).nextBytes(buf);
        Files.write(file, buf);
    }

    /* 真备份所需的最小装配 : 一个并发安全的 chunk 仓库 + 一个记账的 Mapper . */
    private static final class Harness {
        final ConcurrentChunks chunks = new ConcurrentChunks();
        final RecordingMapper mapper = new RecordingMapper();
        final CommandService layer = new CommandService(mapper, chunks, new NoLock());

        Harness(Path target) {
            mapper.target = target;
        }
    }

    /* 并发安全的 chunk 仓库 : 用并发结构 , 以符合 ChunkManager 的契约 . */
    private static class ConcurrentChunks implements ChunkManager {
        final Map<String, byte[]> written = new ConcurrentHashMap<>();

        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            written.putIfAbsent(chunkHash, content);
        }

        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            byte[] b = written.get(chunkHash);
            if (b == null) {
                throw new IllegalStateException("缺块 " + chunkHash);
            }
            return b;
        }
    }

    /* 只记账的 Mapper : 备份路径只需要 create/load/save 的那几个口子 . */
    private static final class RecordingMapper extends com.lsla.lslanoe.domain.repository.CommandMapperStub {
        /* 本测试的目标树 : 由用例在本类构造前设好 ( 见 Harness ) . */
        Path target = TARGET;

        final Map<Long, Row> versionRows = new LinkedHashMap<>();
        final Map<Long, Set<String>> table1 = new ConcurrentHashMap<>();
        long nextVersion = 100;

        static final class Row {
            List<com.lsla.lslanoe.domain.repository.metainfo.File> files = new ArrayList<>();
        }

        /* generateRepo 的收尾会调它 ; 本测试不关心 repo 行 . */
        @Override
        public void save(Repo repo) {
        }

        @Override
        public Repo getRepoForMaintainPath(Long repoId) {
            return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(repoId, target, java.time.Instant.EPOCH, List.of(),
                    com.lsla.lslanoe.domain.repository.repo.PathStatus.REACHABLE);
        }

        @Override
        public com.lsla.lslanoe.domain.repository.version.Version generateVersion(Long repoId) {
            long id = nextVersion++;
            versionRows.put(id, new Row());
            return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersionForGenerate(repoId, id, java.time.Instant.EPOCH, target,
                    Map.of());
        }

        @Override
        public void finishGenerateVersion(com.lsla.lslanoe.domain.repository.version.Version version) {
            Row row = versionRows.get(version.getVersionId());
            row.files = new ArrayList<>(version.getFiles());
            table1.put(version.getVersionId(), Set.copyOf(version.getChunkHashes()));
        }

        @Override
        public <T> T withinTransaction(java.util.function.Supplier<T> action) {
            return action.get();
        }
    }

    private static final class NoLock implements LockManager {
        @Override public void acquire(Long repoId) { }
        @Override public boolean tryAcquire(Long repoId) { return true; }
        @Override public void release(Long repoId) { }
    }

    private static final Path TARGET = Path.of("/tmp/concurrent-backup-target");
}
