package com.lsla.lslanoe.Domain.Repo.chunk;

import java.nio.file.Path;

/* 组件释意 :
    一次备份操作的 chunk 会话 .
    它把"本次备份期间所需的全部 chunk 协作对象"捆成一件 , 一次性交给 Version ,
    由 Version 借给各 File 使用 , 备份结束即整体丢弃 .
    原话 : "只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache ,
            并且维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" .
    **它解决的是"谁在什么时刻持有谁"的问题** :
    一 , File 不再持有任何 chunk 部件 , 它在 init() 期间经由本会话短暂借用 ;
    二 , 会话去重集由本会话创建 , 它的生命周期**恰好等于本次 version 整体备份操作** ,
        备份一结束 , 它连同其内容一并被丢弃 , 绝不跨备份留存 ;
    三 , chunk 仓库的路径不在本会话中出现 —— 它由 ChunkRepository 独占 ,
        外部无从得知 chunk 仓库在磁盘上的位置 .
*/
/* 持有的数据 :
    一 , 切分器 . 各 File 用它把自身切成 chunk .
    二 , chunk 文件仓库 . 各 File 用它写入新 chunk , 读回旧 chunk .
    三 , chunk 内存缓存的**只读视图** . 各 File 用它统计身份命中 .
        它是上一次备份留下的身份快照 , 在本次备份期间不变 .
    四 , 身份判定器 . 各 File 用它依票数判定应沿用哪个内部身份 .
    五 , 会话去重集 . 本次备份期间新出现的 chunk 的原子认领凭据 .
*/
/* 拥有的状态 :
    会话去重集的内容 . 它随备份进程不断增长 , 会话结束即整体废弃 .
*/
/* 职责和边界 :
    1. 为本次备份提供所需的全部 chunk 协作对象 , 使各 File 无需自行持有它们 .
    2. 承载本次备份专属的会话去重集 .
    边界 :
    1. **由 ChunkRepository 产出** . 只有它知道本 Repo 的 chunk 部件 ,
       故会话的装配权也在它那里 .
    2. 生命周期仅限一次 version 备份操作 , 不得跨版本复用 .
    3. 不暴露 chunk 仓库路径 . 该路径归 ChunkRepository 独占 ,
       读 chunk 经 chunk 文件仓库 , 无需外部知道路径 .
    4. 不触碰数据库 , 不认识 Version , 不认识 Repo .
    5. 各 File 对本会话所持对象均为**只读借用** , 不得改写其中的缓存 .
*/
public final class ChunkBackupSession {

    /* 切分器 . */
    private final Chunker chunker;

    /* chunk 文件仓库 . */
    private final ChunkFileRepository chunkFileRepository;

    /* chunk 内存缓存的只读视图 . 上一次备份留下的身份快照 . */
    private final ChunkCacheInRAM chunkCacheInRAM;

    /* 身份判定器 . */
    private final IntnlFileIdVoter voter;

    /* 会话去重集 . 本次备份专属 , 会话结束即整体废弃 . */
    private final ChunkDedupSet dedupSet = new ChunkDedupSet();

    /* 职责实现 :
        构造一次备份的 chunk 会话 .
    */
    /* 接口释意 :
        输入切分器 , chunk 文件仓库 , chunk 内存缓存与身份判定器 .
    */
    /* 接口职责 :
        把本次备份所需的 chunk 协作对象收在一处 , 使调用方无需逐个转交 .
        **会话去重集在此新建** , 不接受外部注入 :
        它必须与本次备份操作同生共死 , 注入一个跨备份存活的实例 ,
        恰恰违背它的性质 .
    */
    public ChunkBackupSession(Chunker chunker, ChunkFileRepository chunkFileRepository,
            ChunkCacheInRAM chunkCacheInRAM, IntnlFileIdVoter voter) {
        this.chunker = java.util.Objects.requireNonNull(chunker, "chunker");
        this.chunkFileRepository = java.util.Objects.requireNonNull(chunkFileRepository,
                "chunkFileRepository");
        this.chunkCacheInRAM = java.util.Objects.requireNonNull(chunkCacheInRAM, "chunkCacheInRAM");
        this.voter = java.util.Objects.requireNonNull(voter, "voter");
    }

    /* 职责实现 :
        取得本次备份的切分器 .
    */
    /* 接口释意 :
        无输入 , 输出切分器 .
    */
    /* 接口职责 :
        供各 File 把自身切成 chunk .
    */
    public Chunker chunker() {
        return chunker;
    }

    /* 职责实现 :
        取得本 Repo 的 chunk 文件仓库 .
    */
    /* 接口释意 :
        无输入 , 输出 chunk 文件仓库 .
    */
    /* 接口职责 :
        供各 File 把新切出的 chunk 写入其中 .
    */
    public ChunkFileRepository chunkFileRepository() {
        return chunkFileRepository;
    }

    /* 职责实现 :
        取得 chunk 内存缓存的只读视图 .
    */
    /* 接口释意 :
        无输入 , 输出内存缓存 .
    */
    /* 接口职责 :
        供各 File 统计身份命中 . 各 File **不得改写**它 :
        它是上一次备份留下的身份快照 , 在本次备份期间必须保持不变 ,
        否则一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
    */
    public ChunkCacheInRAM chunkCacheInRAM() {
        return chunkCacheInRAM;
    }

    /* 职责实现 :
        取得身份判定器 .
    */
    /* 接口释意 :
        无输入 , 输出身份判定器 .
    */
    /* 接口职责 :
        供各 File 依票数判定应沿用哪个内部身份 .
    */
    public IntnlFileIdVoter voter() {
        return voter;
    }

    /* 职责实现 :
        取得本次备份的会话去重集 .
    */
    /* 接口释意 :
        无输入 , 输出会话去重集 .
    */
    /* 接口职责 :
        供各 File 原子地认领"本次新出现的 chunk" .
        它是本次备份期间的唯一写盘凭据来源 , 备份结束即整体废弃 .
    */
    public ChunkDedupSet dedupSet() {
        return dedupSet;
    }

    /* 职责实现 :
        取得本次备份中新增的 chunk 数量 .
    */
    /* 接口释意 :
        无输入 , 输出新增 chunk 数 .
    */
    /* 接口职责 :
        供调用方掌握本次备份实际写入了多少新 chunk .
    */
    public int newChunkCount() {
        return dedupSet.size();
    }

}
