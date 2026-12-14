package com.lsla.lslanoe.Domain.repository.metainfo;

import com.lsla.lslanoe.Domain.repository.ChunkManagerStub;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证**弹标判据本身** : "某个历史身份命中的块数 , 严格超过本文件块总数的一半" .
    判错的后果很具体 :
        判宽了 , 两个不相干的文件会被认成"同一文件的演进" , 历史身份失去意义 ;
        判严了 , 同一文件的每次小改都会被当成新文件 , 身份识别永远接不上 .

    **本测试只通过 initBackUp 验证** :
    投票函数与切分函数都是 File 的内部实现 , 已被收为私有 ——
    外部若还能直接调它们 , 就说明接口又漏了出来 .
*/
/* 一致性 :
    单线程 ; 不涉及并发 .
*/
class FileIdentityVoteTest {

    private static final Long FILE_ID = 900L;
    private static final Long VERSION_ID = 100L;
    private static final Long OLD_IDENTITY = 42L;

    /* 职责实现 :
        验证"块数多数命中同一旧身份"时 , 沿用该身份 —— 演进被认出的正例 .
    */
    @Test
    void 多数块命中旧身份时沿用旧身份(@TempDir Path dir) throws Exception {
        Path file = multiChunkFile(dir);

        assertEquals(OLD_IDENTITY,
                identityAfterBackup(file, tableForAllChunks(file, OLD_IDENTITY)),
                "多数块命中 , 应认成演进");
    }

    /* 职责实现 :
        验证阈值是**严格大于 50%** : 恰好一半不足以认出演进 .
    */
    /* 接口职责 :
        原话写的是 "> 50 %" , 不是 ">= 50 %" .
        半个文件像、半个文件不像 , 不该被判成同一文件的演进 .
    */
    @Test
    void 恰好一半时不为旧身份(@TempDir Path dir) throws Exception {
        Path file = multiChunkFile(dir);
        List<String> chunks = chunksOf(file);
        assertTrue(chunks.size() >= 4,
                "本机切分应给出偶数且不少于 4 块 , 实得 " + chunks.size());

        Map<String, Set<Long>> table = new HashMap<>();
        for (int i = 0; i < chunks.size() / 2; i++) {
            table.put(chunks.get(i), Set.of(OLD_IDENTITY));
        }
        assertEquals(chunks.size() / 2, table.size(), "刚好一半命中");

        assertEquals(FILE_ID, identityAfterBackup(file, table), "恰好一半 , 不得认成演进");
    }

    /* 职责实现 :
        验证在多个候选身份之间取票数最高者 .
    */
    @Test
    void 多候选时取最高票(@TempDir Path dir) throws Exception {
        Path file = multiChunkFile(dir);
        List<String> chunks = chunksOf(file);
        Long other = 77L;

        Map<String, Set<Long>> table = new HashMap<>();
        /* 让 most 命中 3/4 , minor 命中 1/4 . */
        int most = chunks.size() * 3 / 4;
        for (int i = 0; i < most; i++) {
            table.put(chunks.get(i), Set.of(OLD_IDENTITY));
        }
        table.put(chunks.get(chunks.size() - 1), Set.of(other));

        assertEquals(OLD_IDENTITY, identityAfterBackup(file, table), "应取票数最高者");
    }

    /* 职责实现 :
        验证一块也没命中时 , 取自身的 fileId —— 全新文件 .
    */
    @Test
    void 无命中则为全新文件(@TempDir Path dir) throws Exception {
        Path file = multiChunkFile(dir);

        assertEquals(FILE_ID, identityAfterBackup(file, Map.of()), "没有历史可认 , 取自身");
    }

    /* 职责实现 :
        验证空文件无票可投 , 取自身 fileId .
    */
    @Test
    void 空文件取自身身份(@TempDir Path dir) throws Exception {
        Path file = dir.resolve("empty.bin");
        Files.write(file, new byte[0]);

        assertEquals(FILE_ID,
                identityAfterBackup(file, Map.of("whatever", Set.of(OLD_IDENTITY))),
                "空文件没有块可投 , 取自身");
    }

    /* 一个必然切出多块的文件 ( ~12MB , 目标块长 256KB ) . */
    private static Path multiChunkFile(Path dir) throws Exception {
        StringBuilder body = new StringBuilder();
        for (int i = 0; i < 180000; i++) {
            body.append("line-").append(i).append('-').append("x".repeat(40)).append('\n');
        }
        Path file = dir.resolve("multi.bin");
        Files.writeString(file, body.toString());
        return file;
    }

    /* 以空历史真备份一次 , 拿到真实块清单 ( 生产路径 , 不碰私有函数 ) . */
    private static List<String> chunksOf(Path file) throws Exception {
        File probe = newFile(file);
        probe.initBackUp(file, new AcceptingChunks(), Map.of(), java.util.concurrent.ConcurrentHashMap.<String>newKeySet());
        return probe.getChunkHashList();
    }

    /* 把每块都指向同一个身份 . */
    private static Map<String, Set<Long>> tableForAllChunks(Path file, Long identity) throws Exception {
        Map<String, Set<Long>> table = new HashMap<>();
        for (String h : chunksOf(file)) {
            table.put(h, Set.of(identity));
        }
        return table;
    }

    /* 带指定历史表真备份一次 , 交回判定出的内部身份 . */
    private static Long identityAfterBackup(Path file, Map<String, Set<Long>> table) throws Exception {
        File target = newFile(file);
        target.initBackUp(file, new AcceptingChunks(), table, java.util.concurrent.ConcurrentHashMap.<String>newKeySet());
        return target.getIntnlFileId();
    }

    private static File newFile(Path file) throws Exception {
        return new File(Path.of("multi.bin"), Files.size(file), Instant.EPOCH,
                Set.of(), "o", "g", List.of(), FILE_ID, FILE_ID, VERSION_ID);
    }

    /* 接受写入的 chunk 桩 : 备份会真的写块 , 故不能一律拒绝 . */
    private static final class AcceptingChunks extends ChunkManagerStub {
        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
        }
    }
}
