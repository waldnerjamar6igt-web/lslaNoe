package com.lsla.lslanoe.domain.repository;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.mapper.QueryMapper;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.RepoFactory;
import com.lsla.lslanoe.domain.repository.version.Version;
import com.lsla.lslanoe.domain.repository.version.VersionFactory;

import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/* 组件释意 :
    用例六 的假库 : 把"装载两张表"与"save 兑现身份行删除"这两件事都做真 .
    它住在 repository 包 , 因为 Repo 的装载与记账是**包级私有**的 ——
    这正是"只有 Mapper 能造出带表的 Repo"这条边界的直接体现 .
*/
/* 一致性 :
    单线程 .
*/
public final class CleanChunkMapperStub extends CommandMapperStub {

    /* 表1 : versionId → 该版引用的 chunkHash . */
    public final Map<Long, Set<String>> refByVersion = new LinkedHashMap<>();
    /* chunk 仓库里现存哪些 chunk ( 哈希清单 ) . */
    public final Set<String> chunkStore = new LinkedHashSet<>();
    /* 表2 : 现存身份行哈希 . */
    public final Set<String> identities = new LinkedHashSet<>();
    /* 观察 : saveForCleanHeadLessChunk 剔掉的哈希 . */
    public final List<String> droppedIdentities = new ArrayList<>();
    /* 观察 : save 被调用了几次 . */
    public int saveCount;

    @Override
    public Repo getRepoForCleanChunk(Long repoId) {
        return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepoForCleanChunk(repoId, Path.of("/tmp/x"), Instant.now(), List.of(),
                PathStatus.REACHABLE, refByVersion, chunkStore);
    }

    /* 用例六 的落库 : 把清单里的哈希从表2 与 chunk 仓库里一并剔掉 . */
    @Override
    public void saveForCleanHeadLessChunk(Repo repo) {
        saveCount++;
        List<String> dropping = new ArrayList<>(repo.headlessChunkHashList());
        droppedIdentities.addAll(dropping);
        dropping.forEach(hash -> {
            identities.remove(hash);
            chunkStore.remove(hash);
        });
        repo.markHeadlessChunksPersisted();
    }
}
