package com.lsla.lslanoe.domain.repository;

import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.version.Version;

import com.lsla.lslanoe.domain.repository.metainfo.File;
import com.lsla.lslanoe.domain.repository.metainfo.FolderStructure;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证"显式加载"设计 : 三个载入接口都返回 Version ,
    但**装进来的数据量不同** , 且这一点由接口名声明 , 而不是靠调用方猜 .
    目的只有一个 : 不该占的内存不占 .
*/
/* 一致性 :
    本测试不涉及并发 : 只验证同一份数据按三种档位装入后的内容与可做的事 .
*/
class VersionLoadScopeTest {

    /* 职责实现 :
        验证身份档只装身份 : 没有结构 , 没有文件 .
    */
    /* 接口职责 :
        列版本 / 判存在 / 删除前确认 , 都不需要内容 ;
        一个 repo 名下上千个版本时 , 这一档省下的内存就是整件事的意义 .
    */
    @Test
    void 身份档只装身份() {
        Version version = new StubLoaders().getVersionIdentity(7L).orElseThrow();
        assertEquals(Version.LoadScope.IDENTITY, version.getLoadedScope());
        assertEquals(7L, version.getVersionId());
        assertEquals(CommandMapperStub.REPO_ID, version.getRepoId());
        assertEquals(CommandMapperStub.TARGET_PATH, version.getTargetPath(),
                "身份档仍带目标路径 —— 它本来就在版本行上");
    }

    /* 职责实现 :
        验证元信息档装结构与文件元信息 , 但不装 chunk 顺序表 .
    */
    /* 接口职责 :
        回答"这个版本里有哪些目录、哪些文件、各有多大"用不着 chunk 顺序表 ;
        大文件可以切成上千块 , 那一份才是真正的大头 .
    */
    @Test
    void 元信息档不装chunk顺序表() {
        Version version = new StubLoaders().getVersionMetaInfo(7L).orElseThrow();
        assertEquals(Version.LoadScope.META_INFO, version.getLoadedScope());
        assertEquals(1, version.getFiles().size());
        File only = version.getFiles().get(0);
        assertEquals("a.txt", only.getRelativePath().toString());
        assertEquals(42L, only.getSize());
        assertTrue(only.getChunkHashList().isEmpty(), "元信息档不得带 chunk 顺序表");
        assertThrows(IllegalStateException.class,
                () -> version.restoreTo(Path.of("/tmp/out"), new ChunkManagerStub() {
                }), "少了 chunk 顺序表就不能还原");
    }

    /* 职责实现 :
        验证还原档装齐 chunk 顺序表 , 因而可以还原 .
    */
    /* 接口职责 :
        只有这一个档位能交给 restoreTo —— 拼回内容必须知道每块是哪个哈希、按什么顺序 .
    */
    @Test
    void 还原档装齐内容() {
        Version version = new StubLoaders().getVersionForRestore(7L);
        assertEquals(Version.LoadScope.CONTENT, version.getLoadedScope());
        assertEquals(List.of("h1", "h2"), version.getFiles().get(0).getChunkHashList());
    }

    /* 职责实现 :
        验证 initBackUp 把空壳填成还原档 .
    */
    /* 接口职责 :
        generateVersion 交出的空壳只有身份 ;
        initBackUp 扫描并切分之后 , 它就成为 CONTENT 档 ——
        这正是"同一份实例随动作推进而变满"的那一步 .
    */
    @Test
    void initBackUp把空壳填成还原档() throws Exception {
        java.nio.file.Path root = java.nio.file.Files.createTempDirectory("scope-fill");
        java.nio.file.Files.writeString(root.resolve("a.txt"), "hello");
        Version version = new CommandMapperStub() {
        }.newVersionForGenerate(CommandMapperStub.REPO_ID, root, CommandMapperStub.VERSION_ID);
        assertEquals(Version.LoadScope.GENERATED, version.getLoadedScope());

        version.initBackUp(new AcceptingChunkManager());

        assertEquals(Version.LoadScope.CONTENT, version.getLoadedScope());
        assertEquals(1, version.getFiles().size());
    }

    /* 按三种档位产出实例的桩 : 它模拟 Mapper 上三个载入接口的实现 ,
       数据取自同一份内容 , 差别只在装多少 . */
    private static final class StubLoaders extends CommandMapperStub {
        private final FolderStructure structure = new FolderStructure(
                Path.of(""), Instant.now(), Set.of(), null, null, List.of());

        private final File full = new File(Path.of("a.txt"), 42L, Instant.now(), Set.of(),
                null, null, List.of("h1", "h2"), 11L, 7L, REPO_ID);

        private final File metaOnly = new File(Path.of("a.txt"), 42L, Instant.now(), Set.of(),
                null, null, List.of(), 11L, 7L, REPO_ID);

        @Override
        public java.util.Optional<Version> getVersionIdentity(Long versionId) {
            return java.util.Optional.of(
                    com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(REPO_ID, versionId, Instant.now(), TARGET_PATH));
        }

        @Override
        public java.util.Optional<Version> getVersionMetaInfo(Long versionId) {
            return java.util.Optional.of(com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(REPO_ID, versionId, Instant.now(),
                    TARGET_PATH, structure, List.of(metaOnly), Version.LoadScope.META_INFO));
        }

        /* QueryMapper 其余读口 : 本用例用不到 , 一律拒绝 ( 见 QueryMapperStub 的说明 ) . */
        @Override public java.util.List<Repo> listRepos() { throw new UnsupportedOperationException(); }
        @Override public java.util.Optional<Repo> getRepo(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public java.util.List<Long> listVersionIds(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public void requireFromSameRepo(Long a, Long b) { throw new UnsupportedOperationException(); }
        @Override public com.lsla.lslanoe.applicationService.queryService.VersionVO getVersionVOForDiff(Long id) { throw new UnsupportedOperationException(); }
        @Override public java.util.Optional<AutoBackupView> getAutoBackup(Long repoId) { throw new UnsupportedOperationException(); }

        @Override
        public Version getVersionForRestore(Long versionId) {
            return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(REPO_ID, versionId, Instant.now(), TARGET_PATH,
                    structure, List.of(full), Version.LoadScope.CONTENT);
        }
    }

    /* 接受写入的 chunk 桩 : initBackUp 会真的写 chunk . */
    private static final class AcceptingChunkManager extends ChunkManagerStub {
        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            /* 本用例只关心档位变化 , 不关心内容 . */
        }
    }
}
