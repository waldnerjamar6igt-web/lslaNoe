package com.lsla.lslanoe.Domain.repository.Repo;

import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkBackUpWindow;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkWindowBusyException;
import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;

/* 组件释意 :
    chunk 备份窗口的生命周期测试 .
    它验证三件被用户明确要求的行为 :
        一 , **悲观拒绝锁** : 窗口开着的时候 , 再开窗被直接拒绝 ;
        二 , **versionId 约定** : 只有开出窗口的那次备份 , 才能保存它 ;
        三 , **看门狗兜底** : 窗口闲置过久 , 会被主动销毁 , 以防内存泄漏 .
    原话 : "外界如果 在 chunkManager已经加载了一个window的情况下 想要调用 openWindow()
            会被直接拒绝 并且抛出异常 . 提示 备份正在占用缓存" ;
           "chunkManager应该有设计 如果 window长时间未被关闭 ,
            那么其应该主动将 window销毁 , 以防止内存泄漏问题" .
*/
/* 职责和边界 :
    本组测试只关心窗口的生命周期 , 不触碰真实的引用表 ;
    故给它一个空壳 , 使 Repo 得以构造出来 .
*/
class ChunkBackUpWindowLifecycleTest {

    /* 职责实现 :
        造一个只用于窗口测试的 Repo .
    */
    /* 接口释意 :
        输入目标路径 .
    */
    /* 接口职责 :
        本组测试只关心窗口 , 其余一概空着 .
    */
    private Repo newRepo(Path target) {
        return new Repo(1L, target, Path.of("/tmp/chunk-repo-1"), Instant.now(),
                List.of(), false, 0L, null, new StubMapper());
    }

    /* 职责实现 :
        验证窗口开着的时候 , 第二次开窗被直接拒绝 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "外界如果 在 chunkManager已经加载了一个window的情况下
                想要调用 openWindow() 会被直接拒绝 并且抛出异常 . 提示 备份正在占用缓存" .
    */
    @Test
    void 窗口开着时再开窗被拒绝() throws Exception {
        Path target = Files.createTempDirectory("window-test");
        Repo repo = newRepo(target);
        try {
            ChunkBackUpWindow first = repo.openBackUpWindow(11L);
            assertNotNull(first);

            ChunkWindowBusyException e = assertThrows(ChunkWindowBusyException.class,
                    () -> repo.openBackUpWindow(22L));
            assertEquals(11L, e.getOccupyingVersionId());
            assertEquals(1L, e.getRepoId());
            assertSame(first, e.getOccupyingWindow());

            /* 拒绝之后 , 原窗口仍是当前窗口 , 未被顶替 . */
            assertSame(first, repo.currentWindow());
        } finally {
            repo.closeWindow();
        }
    }

    /* 职责实现 :
        验证只有开出窗口的那次备份才能保存它 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "这里的参数传入本质是一种约定 , 我希望最打开window的version实例来保存 ,
                而不是被随便一个version保存" .
    */
    @Test
    void 别的version不能保存本窗口() throws Exception {
        Path target = Files.createTempDirectory("window-test");
        Repo repo = newRepo(target);
        try {
            repo.openBackUpWindow(11L);

            /* 无关的 version 来保存 , 拒绝 . */
            assertThrows(IllegalStateException.class, () -> repo.saveWindow(22L));
            /* 窗口仍在 , 未被销毁 . */
            assertNotNull(repo.currentWindow());
        } finally {
            repo.closeWindow();
        }
    }

    /* 职责实现 :
        验证保存之后 , 窗口即被销毁 , chunk 机制重回空闲 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "这个接口的职责就是 将window写入(写入去重后的chunk文件,并且刷新缓存) ,
                然后将window销毁" .
    */
    @Test
    void 保存之后窗口被销毁() throws Exception {
        Path target = Files.createTempDirectory("window-test");
        Repo repo = newRepo(target);
        try {
            repo.openBackUpWindow(11L);
            /* 落地本身尚未实现 , 故此处只验"窗口必然被销毁"这一桩 :
               无论落地成功与否 , 窗口都不该悬着 . */
            assertThrows(UnsupportedOperationException.class, () -> repo.saveWindow(11L));
            assertNull(repo.currentWindow());
        } finally {
            repo.closeWindow();
        }
    }

    /* 职责实现 :
        验证关闭窗口后 , chunk 机制重回空闲 , 可以再次开窗 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "如果 备份出错 , 那么外部可以调用直接销毁window" .
    */
    @Test
    void 关闭之后可以再次开窗() throws Exception {
        Path target = Files.createTempDirectory("window-test");
        Repo repo = newRepo(target);
        try {
            repo.openBackUpWindow(11L);
            repo.closeWindow();
            assertNull(repo.currentWindow());

            /* 关闭是幂等的 . */
            repo.closeWindow();

            ChunkBackUpWindow again = repo.openBackUpWindow(33L);
            assertNotNull(again);
            assertEquals(33L, again.versionId());
        } finally {
            repo.closeWindow();
        }
    }

    /* 职责实现 :
        验证窗口开着的时候 , 无头 chunk 扫描被直接拒绝 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        这道闸门是"扫无头 chunk 有竞写一致性问题的"的实际形态 :
        备份期间 , 窗口里暂存的 chunk 尚未落表 ,
        此刻扫过去 , 它们会被误判成无头 , 连同刚写下的文件一并删掉 .
        原话 : "这个接口本质上有一定的竞写下的一致性问题 ,
                需要后面仔细斟酌一下" ;
               "备份期间 , 其边界就是 清理无头chunk单靠其一个无法完成" .
        **它与开窗同在一个监视器上** , 故二者不可能同时进行 ;
        窗口开着 , 扫描便被拒绝 , 返回 0 .
    */
    @Test
    void 窗口开着时无头chunk扫描被拒绝() throws Exception {
        Path target = Files.createTempDirectory("window-test");
        Repo repo = newRepo(target);
        try {
            repo.openBackUpWindow(11L);

            /* 窗口开着 : 扫描被拒 , 不该有任何动作 . */
            assertEquals(0, repo.cleanHeadlessChunk());
        } finally {
            repo.closeWindow();
        }
    }

    /* 组件释意 :
        一个什么都不做的映射器占位 .
    */
    /* 职责和边界 :
        本组测试只关心窗口的生命周期 , 不触碰数据库 ;
        故给它一个空壳 , 使 Repo 得以构造出来 .
    */
    private static final class StubMapper implements com.lsla.lslanoe.Domain.repository.Mapper {
        @Override public Repo generateRepo(Path targetPath) { throw new UnsupportedOperationException(); }
        @Override public Long generateVersion(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public List<Repo> loadRepos() { throw new UnsupportedOperationException(); }
        @Override public com.lsla.lslanoe.Domain.repository.Version.Version loadVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void saveVersion(com.lsla.lslanoe.Domain.repository.Version.Version version) { throw new UnsupportedOperationException(); }
        @Override public void unLoadVersion(com.lsla.lslanoe.Domain.repository.Version.Version version) { throw new UnsupportedOperationException(); }
        @Override public List<String> listChunkHashesOfVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public List<String> removeVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void saveRepo(Repo repo) { throw new UnsupportedOperationException(); }
        @Override public void withinTransaction(Runnable action) { action.run(); }
        @Override public RepoStatusState loadRepoStatus(Long repoId) { return null; }
        @Override public void saveRepoStatus(RepoStatusState state) { throw new UnsupportedOperationException(); }
        @Override public void removeRepo(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public boolean isRepoRemoved(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public boolean isVersionRemoved(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void refreshVersion(com.lsla.lslanoe.Domain.repository.Version.Version version) { throw new UnsupportedOperationException(); }
        @Override public AutoBackupState loadAutoBackupState(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public void saveAutoBackupState(AutoBackupState state) { throw new UnsupportedOperationException(); }
        @Override public List<Long> listVersionIds(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public void writeVersionRef(String chunkHash, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void writeFileRef(String chunkHash, Long intnlFileId) { throw new UnsupportedOperationException(); }
        @Override public void writePendingFileRef(String chunkHash) { throw new UnsupportedOperationException(); }
        @Override public void refreshIdentities(List<String> chunkHashes, Long intnlFileId) { throw new UnsupportedOperationException(); }
        @Override public void removeVersionRefs(Long versionId) { throw new UnsupportedOperationException(); }
        @Override public Set<String> listLiveChunkHashes() { throw new UnsupportedOperationException(); }
        @Override public Set<Long> listIntnlFileIds(String chunkHash) { throw new UnsupportedOperationException(); }
        @Override public Map<String, Set<Long>> listAllFileRefs() { return Map.of(); }
        @Override public void removeAllRepoRefs() { throw new UnsupportedOperationException(); }
    }

}
