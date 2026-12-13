package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.chunk.ChunkStore;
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
        验证备份动作不再接收窗口 , 也不再接收任何文件系统路径 .
    */
    /* 接口职责 :
        备份窗口的概念已被删除 ;
        chunk 字节已改存数据库 , 故备份动作只接收身份快照与储存端口两样 ,
        不再有一个 chunk 仓库路径参数 .
    */
    @Test
    void 备份动作只接收身份快照与储存端口() {
        ChunkCacheSnapshot snapshot = new ChunkCacheSnapshot(Map.of());
        ChunkStore store = new MapperStub() {
        };
        Version version = new MapperStub() {
        }.newVersion(1L);
        assertThrows(UnsupportedOperationException.class,
                () -> version.backUp(snapshot, store));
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
        ChunkStore store = new ByteChunkStore();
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

        version.restoreTo(outputRoot, store);

        assertTrue(Files.isRegularFile(outputRoot), "文件应恰好落在还原根上: " + outputRoot);
        assertArrayEquals("abc".getBytes(), Files.readAllBytes(outputRoot));
        assertTrue(Files.isDirectory(chosen));
        try (var entries = Files.list(chosen)) {
            assertEquals(List.of(outputRoot), entries.toList(),
                    "指定位置下只应出现那一个文件 , 不应多一层同名目录");
        }
    }

    /* 职责实现 :
        一个只认固定内容的 chunk 储存端口 .
    */
    /* 接口职责 :
        还原只读 chunk , 故这里只需要 readChunk 给出与写入时一致的字节 ;
        其余两个动作属备份路径 , 本测试用不到 , 直接拒绝 .
    */
    private static final class ByteChunkStore implements ChunkStore {
        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            throw new UnsupportedOperationException();
        }

        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            return "abc".getBytes();
        }

        @Override
        public void writeRef(Long repoId, String chunkHash, Long intnlFileId, Long versionId) {
            throw new UnsupportedOperationException();
        }
    }
}
