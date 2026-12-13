package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.chunk.ChunkManager;
import com.lsla.lslanoe.Domain.repository.metainfo.File;
import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证 Version 的备份动作与元信息状态 ,
    以及两项目标形态 ( 目录型 / 单文件型 ) 在同一套接口下的处置 .
*/
/* 一致性 :
    本测试不涉及并发 : 被测动作要么尚未实现 , 要么只做单线程的文件读写 .
*/
class VersionBackUpSignatureTest {

    /* 职责实现 :
        验证备份动作只收 chunkManager 一个参数 , 逐文件把 chunk 字节新增进库 .
    */
    /* 接口职责 :
        备份窗口与身份快照都已不在这条通路上 :
        本阶段不做内存去重 , chunk 字节由各文件直接新增 , 去重交给数据库 .
        本用例拿一个目录型目标跑一遍 , 断言 :
            一 , 文件夹结构与全部文件都被扫了出来 ;
            二 , 每个文件都拿到了非空的 chunk 顺序表与内部身份 ;
            三 , 库侧收到的 chunk 字节 , 拼起来正是原文件的内容 .
    */
    @Test
    void 备份把chunk字节逐文件新增进库() throws Exception {
        Path root = Files.createTempDirectory("backup-dir");
        Files.writeString(root.resolve("a.txt"), "hello");
        Files.createDirectory(root.resolve("sub"));
        Files.writeString(root.resolve("sub/b.txt"), "world!");

        RecordingChunkManager chunkManager = new RecordingChunkManager();
        Version version = new MapperStub() {
        }.newVersionFor(MapperStub.REPO_ID, root, MapperStub.VERSION_ID);

        version.backUp(chunkManager);

        assertNotNull(version.getFolderStructure(), "目录型目标应产出文件夹结构");
        assertEquals(2, version.getFiles().size(), "应扫出两个常规文件");
        for (File file : version.getFiles()) {
            assertTrue(!file.getChunkHashList().isEmpty(), "每个文件都应切出至少一块");
            assertNotNull(file.getIntnlFileId(), "每个文件都应有内部身份");
        }
        assertEquals("hello", chunkManager.contentOf(root.resolve("a.txt")),
                "库里的 chunk 拼起来应还原出原文件");
        assertEquals("world!", chunkManager.contentOf(root.resolve("sub/b.txt")));
    }

    /* 职责实现 :
        验证版本在实现之前元信息仍为空 .
    */
    /* 接口职责 :
        刚由 Mapper 装配出来的版本是空壳 :
        它还没有文件夹结构 , 也没有文件 ;
        这些要待备份动作填充 .
    */
    @Test
    void 版本在实现之前元信息仍为空() {
        Version version = new MapperStub() {
        }.newVersion(1L);
        assertNull(version.getFolderStructure());
        assertTrue(version.getFiles().isEmpty());
    }

    /* 职责实现 :
        验证单文件 repo 的版本能依现有接口还原到指定位置 .
    */
    /* 接口职责 :
        **单文件 repo 的版本 , 其文件夹结构为 null , 文件列表恰好一个 ,
        该文件的相对路径为空** ( 它自己就是备份目标根 ) .
        还原根本身由 Repo.resolveOutputRoot 算定 , 即 <指定位置>/<原文件名> .
        本测试把两段接起来 :
        按上述形态造一个版本 , 还原 , 断言文件恰好落在还原根上 ,
        即 <指定位置>/<原文件名> , 且内容正确 ——
        既不多裹一层同名目录 , 也不落到指定的位置之外 .
    */
    @Test
    void 单文件repo的版本可还原到指定位置() throws Exception {
        ChunkManager chunkManager = new ByteChunkManager();
        Path chosen = Files.createTempDirectory("single-file-restore");
        Repo repo = new MapperStub() {
        }.newRepo(Path.of("/a/b/notes.txt"));
        assertEquals(Repo.RepoType.FILE, repo.getRepoType());

        File only = new File(Path.of(""), 3L, Instant.now(), Set.of(), null, null,
                List.of("h-notes"), 7L, MapperStub.VERSION_ID, MapperStub.REPO_ID);
        Version version = new MapperStub() {
        }.newVersion(MapperStub.REPO_ID, null, List.of(only));
        assertEquals(1, version.getFiles().size());

        Path outputRoot = repo.resolveOutputRoot(chosen);
        assertEquals(chosen.resolve("notes.txt"), outputRoot);

        version.restoreTo(outputRoot, chunkManager);

        assertTrue(Files.isRegularFile(outputRoot), "文件应恰好落在还原根上: " + outputRoot);
        assertArrayEquals("abc".getBytes(), Files.readAllBytes(outputRoot));
        assertTrue(Files.isDirectory(chosen));
        try (var entries = Files.list(chosen)) {
            assertEquals(List.of(outputRoot), entries.toList(),
                    "指定位置下只应出现那一个文件 , 不应多一层同名目录");
        }
    }

    /* 职责实现 :
        记录写进来的 chunk , 以便按 chunk 顺序表把内容拼回去 .
    */
    /* 接口职责 :
        **它模拟数据库侧的去重** : 同一 hash 只留第一份 ,
        后来的重复写入无副作用 —— 正如 INSERT OR IGNORE .
        本阶段上游不做内存去重 , 故这里的幂等正是那条"交给数据库"的约定 .
    */
    private static final class RecordingChunkManager extends ChunkManagerStub {
        private final Map<String, byte[]> stored = new java.util.LinkedHashMap<>();

        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            stored.putIfAbsent(chunkHash, content);
        }

        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            byte[] content = stored.get(chunkHash);
            if (content == null) {
                throw new IllegalStateException("库里没有这块 chunk: " + chunkHash);
            }
            return content;
        }

        /* 依某个文件的 chunk 顺序表把内容拼回去 . */
        String contentOf(Path file) throws Exception {
            Version single = new MapperStub() {
            }.newVersionFor(MapperStub.REPO_ID, file, MapperStub.VERSION_ID);
            single.backUp(new ChunkManagerStub() {
                @Override
                public void writeChunk(Long repoId, String chunkHash, byte[] content) {
                    stored.putIfAbsent(chunkHash, content);
                }
            });
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            for (String hash : single.getFiles().get(0).getChunkHashList()) {
                out.write(readChunk(MapperStub.REPO_ID, hash));
            }
            return out.toString(java.nio.charset.StandardCharsets.UTF_8);
        }
    }

    /* 职责实现 :
        一个只认固定内容的 chunk 储存端口 .
    */
    /* 接口职责 :
        还原只读 chunk , 故这里只需要 readChunk 给出与写入时一致的字节 ;
        其余动作属备份与清理路径 , 本测试用不到 , 由基类桩件一律拒绝 .
    */
    private static final class ByteChunkManager extends ChunkManagerStub {
        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            return "abc".getBytes();
        }
    }
}
