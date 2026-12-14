package com.lsla.lslanoe.domain.repository;

import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.version.Version;

import com.lsla.lslanoe.domain.repository.chunk.ChunkManager;
import com.lsla.lslanoe.domain.repository.metainfo.File;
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
        Version version = new CommandMapperStub() {
        }.newVersionForGenerate(CommandMapperStub.REPO_ID, root, CommandMapperStub.VERSION_ID);

        version.initBackUp(chunkManager);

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
        验证空壳版本只装到身份档 , 且不许被当成装了内容 .
    */
    /* 接口职责 :
        由 generateVersion 造出的实例只有身份 ;
        此时去问它的文件夹结构 , 必须明确失败 ——
        否则会得到一个"看起来是空"的答案 , 而空与没载入是两回事 .
    */
    @Test
    void 空壳版本只装到身份档() {
        Version version = new CommandMapperStub() {
        }.newVersion(1L);
        assertEquals(Version.LoadScope.IDENTITY, version.getLoadedScope());
        assertThrows(IllegalStateException.class, version::getFolderStructure);
        assertThrows(IllegalStateException.class, version::getFiles);
    }

    /* 职责实现 :
        验证元信息档的版本可以呈现内容 , 但不能拿去还原 .
    */
    /* 接口职责 :
        这是"载多载少由接口名声明"的实际后果 :
        getVersionMetaInfo 交出的实例能回答"有哪些文件" ,
        却没有 chunk 顺序表 ; 故 restoreTo 必须当场失败 ,
        而不是写出一堆空文件 .
    */
    @Test
    void 元信息档可以呈现内容但不能还原() throws Exception {
        Path root = Files.createTempDirectory("metainfo-scope");
        Files.writeString(root.resolve("a.txt"), "hello");
        Version version = new CommandMapperStub() {
        }.newVersionForGenerate(CommandMapperStub.REPO_ID, root, CommandMapperStub.VERSION_ID);
        version.initBackUp(new RecordingChunkManager());

        /* 把同一份内容降级成"只带元信息"的实例 ( chunk 顺序表清空 ) ,
           模拟 getVersionMetaInfo 的产出 . */
        java.util.List<File> metaOnly = version.getFiles().stream()
                .map(f -> new File(f.getRelativePath(), f.getSize(), f.getLastModifiedTime(),
                        f.getPermissions(), f.getOwner(), f.getGroup(), List.of(),
                        f.getFileId(), f.getVersionId(), f.getRepoId()))
                .toList();
        Version downgraded = new CommandMapperStub() {
        }.newVersion(CommandMapperStub.REPO_ID, version.getFolderStructure(), metaOnly,
                Version.LoadScope.META_INFO);

        assertEquals(Version.LoadScope.META_INFO, downgraded.getLoadedScope());
        assertEquals(1, downgraded.getFiles().size(), "元信息档仍能呈现文件清单");
        assertTrue(downgraded.getFiles().get(0).getChunkHashList().isEmpty(),
                "元信息档不含 chunk 顺序表");
        assertThrows(IllegalStateException.class,
                () -> downgraded.restoreTo(root.resolve("out"), new RecordingChunkManager()));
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
        Repo repo = new CommandMapperStub() {
        }.newRepo(Path.of("/a/b/notes.txt"));
        assertEquals(Repo.RepoType.FILE, repo.getRepoType());

        File only = new File(Path.of(""), 3L, Instant.now(), Set.of(), null, null,
                List.of("h-notes"), 7L, CommandMapperStub.VERSION_ID, CommandMapperStub.REPO_ID);
        Version version = new CommandMapperStub() {
        }.newVersion(CommandMapperStub.REPO_ID, null, List.of(only));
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
        /* 并发 : 备份时多线程同时写块 */
        private final Map<String, byte[]> stored =
                new java.util.concurrent.ConcurrentHashMap<>();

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
            Version single = new CommandMapperStub() {
            }.newVersionForGenerate(CommandMapperStub.REPO_ID, file, CommandMapperStub.VERSION_ID);
            single.initBackUp(new ChunkManagerStub() {
                @Override
                public void writeChunk(Long repoId, String chunkHash, byte[] content) {
                    stored.putIfAbsent(chunkHash, content);
                }
            });
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            for (String hash : single.getFiles().get(0).getChunkHashList()) {
                out.write(readChunk(CommandMapperStub.REPO_ID, hash));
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
