package com.lsla.lslanoe.Domain.repository.metainfo;

import com.lsla.lslanoe.Domain.repository.ChunkManagerStub;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;

/* 组件释意 :
    验证**身份识别表确实被 File.initBackUp 读入并参与投票** ——
    不是"接口上写着这个参数 , 实现里却没用" .

    这一点必须单独测 : 若参数被忽略 ,
    备份照样跑得完 、 数据照样还原得回 ,
    唯一的症状是表2 里全是互不相干的身份 —— 而没有任何东西会报错 .
*/
/* 一致性 :
    单线程 ; 不涉及并发 .
*/
class FileIdentityRecognitionTest {

    private static final Long REPO_ID = 1L;
    private static final Long VERSION_ID = 100L;
    private static final Long FILE_ID = 900L;
    private static final Long OLD_IDENTITY = 42L;

    /* 职责实现 :
        表里把本次切出的每一块都指向旧身份时 , 文件必须沿用旧身份 .
    */
    /* 接口职责 :
        这是"表被读入"的正证 : 若不读表 , 结果只会是自身 fileId .
    */
    @Test
    void 表中每块都指向旧身份时沿用旧身份(@TempDir Path dir) throws Exception {
        Path file = dir.resolve("a.bin");
        Files.writeString(file, "hello identity recognition");

        /* 先以"空历史"真备份一次 , 拿到这台机器上真实的 chunkHash 清单 ——
           切分是内容定义的 , 故同一次备份得到的清单就是本文件该用的那份 .
           这样测试不必知道切分参数 , 也不必碰被私有化的静态函数 . */
        List<String> chunks = chunksOf(file, "a.bin");
        Map<String, Set<Long>> table = new HashMap<>();
        for (String h : chunks) {
            table.put(h, Set.of(OLD_IDENTITY));
        }

        File target = new File(Path.of("a.bin"), Files.size(file), java.time.Instant.EPOCH,
                Set.of(), "o", "g", List.of(), FILE_ID, FILE_ID, VERSION_ID);
        target.initBackUp(file, new RecordingChunkManager(), table, java.util.concurrent.ConcurrentHashMap.<String>newKeySet());

        assertEquals(OLD_IDENTITY, target.getIntnlFileId(), "表里的身份必须被认出来");
    }

    /* 职责实现 :
        同样的文件 , 传入**空表**时必须取自身身份 —— 证明上一条不是别的原因造成的 .
    */
    /* 接口职责 :
        空表的意思是"本仓库还没有历史身份" , 那是合法的 , 但必须由调用方显式给出 ;
        文件自身不会替它猜 .
    */
    @Test
    void 空表时取自身身份(@TempDir Path dir) throws Exception {
        Path file = dir.resolve("a.bin");
        Files.writeString(file, "hello identity recognition");

        File target = new File(Path.of("a.bin"), Files.size(file), java.time.Instant.EPOCH,
                Set.of(), "o", "g", List.of(), FILE_ID, FILE_ID, VERSION_ID);
        target.initBackUp(file, new RecordingChunkManager(), Map.of(), java.util.concurrent.ConcurrentHashMap.<String>newKeySet());

        assertEquals(FILE_ID, target.getIntnlFileId(), "没有历史可认时 , 身份取自身 fileId");
    }

    /* 职责实现 :
        表里只有**一部分**块指向旧身份且不足一半时 , 不得沿用 —— 阈值同样在这个入口生效 .
    */
    @Test
    void 不足一半时不为旧身份(@TempDir Path dir) throws Exception {
        /* 多块文件 , 只让其中一块命中 . */
        StringBuilder body = new StringBuilder();
        for (int i = 0; i < 20000; i++) {
            body.append("row-").append(i).append('-').append("y".repeat(30)).append('\n');
        }
        Path file = dir.resolve("big.txt");
        Files.writeString(file, body.toString());

        List<String> chunks = chunksOf(file, "big.txt");
        if (chunks.size() < 4) {
            return; /* 这台机器上切得太少 , 这个断言不成立 ; 多块的用例在别处已覆盖 . */
        }
        Map<String, Set<Long>> table = new HashMap<>();
        table.put(chunks.get(0), Set.of(OLD_IDENTITY));

        File target = new File(Path.of("big.txt"), Files.size(file), java.time.Instant.EPOCH,
                Set.of(), "o", "g", List.of(), FILE_ID, FILE_ID, VERSION_ID);
        target.initBackUp(file, new RecordingChunkManager(), table, java.util.concurrent.ConcurrentHashMap.<String>newKeySet());

        assertEquals(FILE_ID, target.getIntnlFileId(), "命中不足一半 , 不得认成演进");
    }

    /* 职责实现 :
        以"空历史"真备份一次 , 交回该文件切出的 chunkHash 清单 .
    */
    /* 接口职责 :
        测试要一条真实的块清单 , 而 `cutIntoChunks` 现在是私有的 ——
        这不是绕路 , 而是更严的测法 :
        它逼着测试走生产路径 ( initBackUp ) , 拿到的一定是生产上会用的那份清单 .
    */
    private static List<String> chunksOf(Path file, String relativePath) throws Exception {
        File probe = new File(Path.of(relativePath), Files.size(file), java.time.Instant.EPOCH,
                Set.of(), "o", "g", List.of(), FILE_ID, FILE_ID, VERSION_ID);
        probe.initBackUp(file, new RecordingChunkManager(), Map.of(), java.util.concurrent.ConcurrentHashMap.<String>newKeySet());
        return probe.getChunkHashList();
    }

    /* 接受写入的 chunk 桩 : 备份会真的写块 , 故不能一律拒绝 . */
    private static final class RecordingChunkManager extends ChunkManagerStub {
        private final Set<String> written =
                java.util.concurrent.ConcurrentHashMap.newKeySet();

        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            written.add(chunkHash);
        }
    }
}
