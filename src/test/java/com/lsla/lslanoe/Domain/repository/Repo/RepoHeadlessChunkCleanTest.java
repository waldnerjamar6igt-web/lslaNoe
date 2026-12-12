package com.lsla.lslanoe.Domain.repository.Repo;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Version.Version;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.sql.SQLException;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertThrows;

/* 职责实现 :
    钉住"无头 chunk 清理"这个动作当前的状态 : 尚未实现 .
*/
/* 接口释意 :
    无输入 .
*/
/* 接口职责 :
    清理动作的实现尚未落地 , 故本组测试只钉住一件事 :
    调用它必然抛出"实现待补" .
    **将来的行为测试待实现落地后再补** , 届时至少要有 :
    一 , 清无头 chunk 只删该 chunk 的引用与文件 ;
    二 , 表1 里的活 chunk 不被误删 , 且 removeAllRepoRefs 从未被调用 ;
    三 , 仓库目录不存在时清零返回 .
*/
/* 一致性 :
    本组测试只触及"未实现"这一事实 , 不涉及并发 .
*/
class RepoHeadlessChunkCleanTest {

    @Test
    void 无头chunk清理尚未实现() {
        RecordingMapper mapper = new RecordingMapper();
        Repo repo = new Repo(1L, Path.of("/tmp/target"), Path.of("/tmp/chunks"),
                Instant.now(), List.of(), false, 0L, Instant.now(), mapper);

        assertThrows(UnsupportedOperationException.class, repo::cleanHeadlessChunk);
    }

    /* 职责实现 :
        造一个记录型映射器 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        本组测试只关心清理动作是否已实现 ,
        其余接口一概抛"本测试不碰" ;
        但凡清理真要动到表 , 一律记下来 , 以便将来验证它没有误伤 .
    */
    private static final class RecordingMapper implements Mapper {
        /** 若被调用 , 说明清理动到了"整个 repo 的引用" , 那便是误伤 . */
        boolean removeAllRepoRefsCalled;
        /** 被逐 chunk 清除的表2 行 . */
        final List<String> removedFileRefs = new java.util.ArrayList<>();

        @Override public Repo generateRepo(Path targetPath) { throw new UnsupportedOperationException(); }
        @Override public Long generateVersion(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public List<Repo> loadRepos() { throw new UnsupportedOperationException(); }
        @Override public Version get(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void save(Version version) { throw new UnsupportedOperationException(); }
        @Override public void saveRepo(Repo repo) { throw new UnsupportedOperationException(); }
        @Override public void withinTransaction(Runnable action) { action.run(); }
        @Override public RepoStatusState loadRepoStatus(Long repoId) { return null; }
        @Override public void saveRepoStatus(RepoStatusState state) { throw new UnsupportedOperationException(); }
        @Override public void removeRepo(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public boolean isRepoRemoved(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public boolean isVersionRemoved(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public AutoBackupState loadAutoBackupState(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public void saveAutoBackupState(AutoBackupState state) { throw new UnsupportedOperationException(); }
        @Override public List<Long> listVersionIds(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public void writeVersionRef(String chunkHash, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void writeFileRef(String chunkHash, Long intnlFileId) { throw new UnsupportedOperationException(); }
        @Override public void removeVersionRefs(Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void removeFileRefs(String chunkHash) { removedFileRefs.add(chunkHash); }
        @Override public Set<String> listLiveChunkHashes() { return Set.of(); }
        @Override public Map<String, Set<Long>> listAllFileRefs() { return Map.of(); }
        @Override public void removeAllRepoRefs() { removeAllRepoRefsCalled = true; }
    }

}
