package com.lsla.lslanoe.Domain.Repo.chunkManager;

import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/* 组件释意 :
    单个 repo 在 chunk 引擎中所占的分区 .
    它把"这个 repo 的 chunk 世界"收在一处 : 该 repo 的 chunk 仓库路径 ,
    它的两张引用表的内存镜像 , 以及它的"chunk 文件已存在"并发缓存 .
    放在本包内 , 与 ChunkEngine 同包 , 是因为它直接触碰 ChunkEngine 的内部状态 .
    **它只记录单个 repo 的状态** : 不同 repo 的分区彼此独立 ,
    一个 repo 的备份与清理不会牵动另一个 repo .
    依据 : "每个Repo只能和管理维护 自身的 chunk仓库 , 无法察觉其他repo的chunk仓库 ,
            所以在设计数据库的时 , 应当把 repoId作为 主键" .
*/
/* 持有的数据 :
    一 , 本分区所属的 repoId .
    二 , 本 repo 的 chunk 仓库路径 . 即 备份库/<repoId>/chunks/ .
    三 , chunk 引用关系表组件 . repoId 在其构造时注入 ,
        使两张表的查询天然限定在本 repo 的作用域内 .
    四 , chunk 哈希 -> 使用该 chunk 的内部文件身份集合 . 表2 的内存镜像 .
    五 , 内部文件身份 -> 该身份使用的 chunk 哈希集合 . 表2 的反向索引 .
    六 , chunk 哈希 -> 引用了它的版本 id 集合 . 表1 的内存镜像 .
    七 , 版本 id -> 该版本引用的 chunk 哈希集合 . 表1 的反向索引 .
    八 , 已存在于本仓库中的 chunk 哈希集合 . 以并发集合承载 ,
        使读路径与写路径都不必依赖外部加锁 .
*/
/* 拥有的状态 :
    四张索引的内容与并发缓存的内容 . 它们随备份与清理不断增减 .
*/
/* 职责和边界 :
    1. 承载单个 repo 的全部 chunk 状态 , 使 ChunkEngine 的实现得以按 repoId 分区 .
    2. 边界 : 不做任何业务动作 , 只承载状态 ;
       一切对外接口都由 ChunkEngine 提供 , 分区本身不对外暴露 .
    3. 边界 : 不认识 Version , 不认识 File , 不认识 Repo .
*/
class RepoChunkContext {

    /* 本分区所属的 repoId . */
    private final Long repoId;

    /* 本 repo 的 chunk 仓库路径 . */
    private final Path chunkRepoPath;

    /* chunk 引用关系表组件 . 两张表的实际读写由它完成 ,
       使表与内存镜像的改动永远发生在同一处 . */
    private final ChunkCacheInDB cacheInDB;

    /* chunk 哈希 -> 使用该 chunk 的内部文件身份集合 . 表2 的内存镜像 . */
    private final Map<String, Set<Long>> chunkToIntnlFileIds = new HashMap<>();

    /* 内部文件身份 -> 该身份使用的 chunk 哈希集合 . 表2 的反向索引 , 用于按身份清理 . */
    private final Map<Long, Set<String>> intnlFileIdToChunkHashes = new HashMap<>();

    /* chunk 哈希 -> 引用了它的版本 id 集合 . 表1 的内存镜像 . 表1 是 chunk 存活性的唯一权威判据 . */
    private final Map<String, Set<Long>> chunkToVersionIds = new HashMap<>();

    /* 版本 id -> 该版本引用的 chunk 哈希集合 . 表1 的反向索引 , 用于按版本清理 . */
    private final Map<Long, Set<String>> versionToChunkHashes = new HashMap<>();

    /* 已存在于本仓库中的 chunk 哈希 . 以并发集合承载 , 使并发的新增判断是原子的 . */
    private final Set<String> existingChunkHashes = ConcurrentHashMap.newKeySet();

    /* 职责实现 :
        构造一个 repo 的 chunk 分区 .
    */
    /* 接口释意 :
        输入所属 repoId , 该 repo 的 chunk 仓库根路径 , 以及数据库连接来源 .
    */
    /* 接口职责 :
        把"本分区只服务于一个 Repo"这一约束固化在构造期 ,
        而非依赖调用方每次传参 .
        引用关系表组件在此一并装配 , 使两张表与内存镜像始终同步 .
    */
    RepoChunkContext(Long repoId, Path chunkRepoPath, javax.sql.DataSource dataSource) {
        this.repoId = java.util.Objects.requireNonNull(repoId, "repoId");
        this.chunkRepoPath = java.util.Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        this.cacheInDB = new ChunkCacheInDB(dataSource, repoId);
    }

    Long getRepoId() {
        return repoId;
    }

    Path getChunkRepoPath() {
        return chunkRepoPath;
    }

    ChunkCacheInDB getCacheInDB() {
        return cacheInDB;
    }

    Map<String, Set<Long>> getChunkToIntnlFileIds() {
        return chunkToIntnlFileIds;
    }

    Map<Long, Set<String>> getIntnlFileIdToChunkHashes() {
        return intnlFileIdToChunkHashes;
    }

    Map<String, Set<Long>> getChunkToVersionIds() {
        return chunkToVersionIds;
    }

    Map<Long, Set<String>> getVersionToChunkHashes() {
        return versionToChunkHashes;
    }

    Set<String> getExistingChunkHashes() {
        return existingChunkHashes;
    }

    /* 职责实现 :
        得出某个 chunk 在本仓库中的实际路径 .
    */
    /* 接口释意 :
        输入 chunk 哈希 , 输出其文件路径 .
    */
    /* 接口职责 :
        使写入与读取对同一 chunk 的寻址方式保持一致 .
    */
    Path chunkPath(String chunkHash) {
        return chunkRepoPath.resolve(ChunkNaming.chunkFileName(chunkHash));
    }

}
