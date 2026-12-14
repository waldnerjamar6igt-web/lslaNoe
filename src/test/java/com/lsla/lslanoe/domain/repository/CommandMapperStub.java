package com.lsla.lslanoe.domain.repository;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.mapper.QueryMapper;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.RepoFactory;
import com.lsla.lslanoe.domain.repository.version.Version;
import com.lsla.lslanoe.domain.repository.version.VersionFactory;

import com.lsla.lslanoe.domain.repository.metainfo.File;
import com.lsla.lslanoe.domain.repository.metainfo.FolderStructure;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.Set;

/* 组件释意 :
    **两个端口共用的测试桩基类** .
    它同时提供 CommandMapper 与 QueryMapper 的默认实现 ( 后者继承自 QueryMapperStub ) ——
    多数假件要同时扮演"能写"与"能读" , 若硬要分两个基类 ,
    每个假件都得自己拼一遍 , 拼漏一个方法就是一次编译错 .
    把两条默认实现放在一条继承链上 , 子类只覆写它真正要驱动的那些 ;
    而"这个假件两边都要"这件事 , 由继承关系一眼可见 .
    如此 , 接口日后若新增方法 , 本桩会立刻编译失败 , 提醒测试补齐 ;
    这比留一排空实现更安全 .
*/
/* 一致性 :
    本桩不持有任何跨用例共享的状态 ;
    唯一的状态是各测试自己声明的记录字段 .
*/
public abstract class CommandMapperStub extends QueryMapperStub implements CommandMapper {

    /* 桩件使用的 repoId . */
    public static final Long REPO_ID = 1L;

    /* 桩件使用的版本 id . */
    public static final Long VERSION_ID = 100L;

    /* 桩件使用的目标路径 . */
    static final Path TARGET_PATH = Path.of("/tmp/target");

    @Override
    public Repo generateRepo() {
        return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(REPO_ID, null, Instant.now(),
                List.of(), PathStatus.REACHABLE);
    }

    @Override
    public void save(Repo repo) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Version generateVersion(Long repoId) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersionForGenerate(repoId, VERSION_ID, Instant.now(), TARGET_PATH,
                java.util.Map.of());
    }

    @Override
    public Version getVersionForRestore(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void finishGenerateVersion(Version version) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Repo getRepoForMaintainPath(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Repo getRepoForCleanChunk(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void saveForCleanHeadLessChunk(Repo repo) {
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
    public Repo getRepoForMaintainPathStatus(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void saveForMaintPthSts(Repo repo) {
        throw new UnsupportedOperationException();
    }


    /* 经由 Mapper 装配出一个 Repo . 这是 Repo 在生产路径上的唯一来源 ,
       测试也须走同一条路 . */
    public Repo newRepo(Path targetPath) {
        return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(REPO_ID, targetPath, Instant.now(),
                List.of(), PathStatus.REACHABLE);
    }

    /* 经由 Mapper 装配出一个**刚生成、等待备份**的 Version ( GENERATED 档 ) ,
       供 backup 用例跑真实的扫描与切分与身份投票 ;
       不带历史身份识别表 —— 等价于"该仓库还没有任何历史身份" . */
    public Version newVersionForGenerate(Long repoId, Path targetPath, Long versionId,
            java.util.Map<String, java.util.Set<Long>> identityVerification) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersionForGenerate(repoId, versionId, Instant.now(), targetPath,
                identityVerification);
    }

    /* 同上 , 无历史身份 . */
    public Version newVersionForGenerate(Long repoId, Path targetPath, Long versionId) {
        return newVersionForGenerate(repoId, targetPath, versionId, java.util.Map.of());
    }

    /* 经由 Mapper 装配出一个指向真实目标的空壳 Version ( IDENTITY 档 ) ,
       用于"已存在的历史版本"这一类用例 . */
    public Version newVersionFor(Long repoId, Path targetPath, Long versionId) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(repoId, versionId, Instant.now(), targetPath);
    }

    /* 经由 Mapper 装配出一个空壳 Version . */
    Version newVersion(Long repoId) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH);
    }

    /* 经由 Mapper 装配出一个已持有元信息的 Version . */
    Version newVersion(Long repoId, FolderStructure folderStructure, List<File> files,
            Version.LoadScope scope) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(repoId, VERSION_ID, Instant.now(), TARGET_PATH,
                folderStructure, files, scope);
    }

    /* 已装到 CONTENT 档的版本 —— 还原类用例用它 . */
    Version newVersion(Long repoId, FolderStructure folderStructure, List<File> files) {
        return newVersion(repoId, folderStructure, files, Version.LoadScope.CONTENT);
    }
}
