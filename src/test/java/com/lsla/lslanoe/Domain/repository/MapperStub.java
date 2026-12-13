package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.metainfo.File;
import com.lsla.lslanoe.Domain.repository.metainfo.FolderStructure;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.Set;

/* 组件释意 :
    Mapper 接口的测试桩基类 .
    它把接口上所有"本测试用不到"的方法一律设为抛异常 ,
    只留下测试真正要驱动的那几个方法供子类覆写 .
    如此 , 接口日后若新增方法 , 本桩会立刻编译失败 , 提醒测试补齐 ;
    这比留一排空实现更安全 .
*/
/* 一致性 :
    本桩不持有任何跨用例共享的状态 ;
    唯一的状态是各测试自己声明的记录字段 .
*/
abstract class MapperStub implements Mapper {

    /* 桩件使用的 repoId . */
    static final Long REPO_ID = 1L;

    /* 桩件使用的版本 id . */
    static final Long VERSION_ID = 100L;

    /* 桩件使用的目标路径 . */
    static final Path TARGET_PATH = Path.of("/tmp/target");

    @Override
    public Repo generateRepo(Path targetPath) {
        return newRepo(targetPath);
    }

    @Override
    public List<Repo> loadRepos() {
        throw new UnsupportedOperationException();
    }

    @Override
    public void saveRepo(Repo repo) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Version generateVersion(Long repoId) {
        return Mapper.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH);
    }

    @Override
    public Version loadVersion(Long repoId, Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void saveVersion(Version version) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void withinTransaction(Runnable action) {
        action.run();
    }

    @Override
    public RepoStatusState loadRepoStatus(Long repoId) {
        return null;
    }

    @Override
    public void saveRepoStatus(RepoStatusState state) {
        throw new UnsupportedOperationException();
    }

    @Override
    public AutoBackupState loadAutoBackupState(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void saveAutoBackupState(AutoBackupState state) {
        throw new UnsupportedOperationException();
    }

    @Override
    public List<Long> listVersionIds(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void writeRef(Long repoId, String chunkHash, Long intnlFileId, Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void writeChunk(Long repoId, String chunkHash, byte[] content) {
        throw new UnsupportedOperationException();
    }

    @Override
    public byte[] readChunk(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Set<String> listChunkHashes(Long repoId) {
        return Set.of();
    }

    @Override
    public void removeFileRefs(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Set<String> listLiveChunkHashes(Long repoId) {
        return Set.of();
    }

    @Override
    public Map<String, Set<Long>> listAllFileRefs(Long repoId) {
        return Map.of();
    }

    /* 经由 Mapper 装配出一个 Repo . 这是 Repo 在生产路径上的唯一来源 ,
       测试也须走同一条路 . */
    Repo newRepo(Path targetPath) {
        return Mapper.newRepo(REPO_ID, targetPath, Instant.now(),
                List.of(), new RepoStatusState(REPO_ID, false, 0L, Instant.now()),
                Map.of(), this);
    }

    /* 经由 Mapper 装配出一个空壳 Version . */
    Version newVersion(Long repoId) {
        return Mapper.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH);
    }

    /* 经由 Mapper 装配出一个已持有元信息的 Version . */
    Version newVersion(Long repoId, FolderStructure folderStructure, List<File> files) {
        return Mapper.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH,
                folderStructure, files);
    }
}
