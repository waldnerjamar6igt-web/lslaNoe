package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.metainfo.File;
import com.lsla.lslanoe.Domain.repository.metainfo.FolderStructure;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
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
public abstract class MapperStub implements Mapper {

    /* 桩件使用的 repoId . */
    public static final Long REPO_ID = 1L;

    /* 桩件使用的版本 id . */
    public static final Long VERSION_ID = 100L;

    /* 桩件使用的目标路径 . */
    static final Path TARGET_PATH = Path.of("/tmp/target");

    @Override
    public Repo generateRepo() {
        return Mapper.newRepo(REPO_ID, null, Instant.now(),
                List.of(), new RepoStatusState(REPO_ID, false, 0L, Instant.now()), this);
    }

    @Override
    public List<Repo> loadRepos() {
        throw new UnsupportedOperationException();
    }

    @Override
    public void save(Repo repo) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Version generateVersion(Long repoId) {
        return Mapper.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH);
    }

    @Override
    public Version getVersionIdentity(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Version getVersionMetaInfo(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Version getVersionForRestore(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void save(Version version) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void removeFileRefs(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Set<String> listLiveChunkHashes(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void removeVersion(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void removeRepo(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public <T> T withinTransaction(java.util.function.Supplier<T> action) {
        return action.get();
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

    /* 经由 Mapper 装配出一个 Repo . 这是 Repo 在生产路径上的唯一来源 ,
       测试也须走同一条路 . */
    public Repo newRepo(Path targetPath) {
        return Mapper.newRepo(REPO_ID, targetPath, Instant.now(),
                List.of(), new RepoStatusState(REPO_ID, false, 0L, Instant.now()), this);
    }

    /* 经由 Mapper 装配出一个指向真实目标的空壳 Version ,
       供 backup 用例跑真实的扫描与切分 . */
    public Version newVersionFor(Long repoId, Path targetPath, Long versionId) {
        return Mapper.newVersion(repoId, versionId, Instant.now(), targetPath);
    }

    /* 经由 Mapper 装配出一个空壳 Version . */
    Version newVersion(Long repoId) {
        return Mapper.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH);
    }

    /* 经由 Mapper 装配出一个已持有元信息的 Version . */
    Version newVersion(Long repoId, FolderStructure folderStructure, List<File> files,
            Version.LoadScope scope) {
        return Mapper.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH,
                folderStructure, files, scope);
    }

    /* 已装到 CONTENT 档的版本 —— 还原类用例用它 . */
    Version newVersion(Long repoId, FolderStructure folderStructure, List<File> files) {
        return newVersion(repoId, folderStructure, files, Version.LoadScope.CONTENT);
    }
}
