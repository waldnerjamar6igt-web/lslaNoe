package com.lsla.lslanoe.Domain.Repo.chunk;

/* 组件释意 :
    内部文件身份判定器 .
    它是 Repo 的实现子组件 .
    它解决的问题是 : 一次备份中的某个文件 , 到底是某个已有文件的演进版本 , 还是一个全新的文件 ?
    判据是 chunk 命中率 : 若本次文件的 chunk 中 , 超过一半都能命中同一个已有内部文件身份 ,
    就认为它是那个文件的演进 ; 否则它是新文件 .
    原话 : "function VoteOutIntnlFileId(cacheInRAM , chunkOdrList) return intnlFileId :
            cacheInRAM just like a hashTable , meaning evry chunkHash is used by which intnlFile .
            and let versionFile's chunk's chunkHash to hit cache , to count which intnlFile ocr most frquently .
            get the intnlFileId / if the intnlFileId ocred most frquently count / versionFile's chunk count > 50 % ,
            we thk this version file is evolved form that intnlFile . else auto create a intnlFile" .
    **计票本身不在本组件内** : 切分是逐块串行的 , 每切出一块便要立刻拿它的哈希去问内存缓存并记一票 ,
    这必须与切分过程交织进行 , 无法在切分结束后再回头统计 .
    故计票由 File 在切分过程中完成 , 本组件只负责最后的判定 :
    "票数最高者是否过半 , 决定了沿用它还是另起新身份" .
*/
/* 持有的数据 :
    无 . 本组件无状态 , 其判定完全依赖传入的票数与候选 id .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 依据票数占比 , 判定本次文件应沿用既有身份还是另起新身份 .
    2. 边界 : 不计票 . 计票由 File 在切分过程中完成 ,
       计数用的 VoteCounter 是该文件切分过程中的局部对象 , 由该线程独占 .
    3. 边界 : 不查内存缓存 . 命中与否的判断由 File 完成 , 本组件只接收结果 .
    4. 边界 : 不分配 id . 新身份的候选 id 由调用方提供 .
    5. 边界 : 不触碰文件系统与数据库 .
    6. 边界 : **无状态 , 线程安全** . 它只做一次纯计算 ,
       各文件可并发使用同一实例 .
    7. 它由 ChunkRepository 持有 ( per-Repo ) , 备份时经由备份会话交给各 File .
*/
public final class IntnlFileIdVoter {

    /* 阈值 : 命中数占比严格大于此值 , 才判定为已有文件的演进 . 原话 : "> 50 %" . */
    private static final double EVOLUTION_THRESHOLD = 0.5;

    /* 职责实现 :
        判定本次文件应沿用哪个内部身份 .
    */
    /* 接口释意 :
        输入票数最多的身份 , 该身份所得票数 , 本次文件的 chunk 总数 , 以及一个新身份的候选 id .
    */
    /* 接口职责 :
        若票数最多的身份存在 , 且其票数占 chunk 总数的比例**严格大于** 50 % ,
        则判定本次文件是该身份文件的演进 , 返回该身份 ;
        否则判定为新文件 , 返回调用方给出的候选 id .
        严格大于而非大于等于 , 依原话 "> 50 %" .
        chunk 总数为 0 ( 空文件 ) 时无票可投 , 直接返回候选 id .
    */
    public Long decide(Long topIdentity, int topVotes, int chunkCount, Long newIntnlFileIdCandidate) {
        throw new UnsupportedOperationException("身份判定实现待补");
    }

    /* 职责实现 :
        取得判定所用的阈值 .
    */
    /* 接口释意 :
        无输入 , 输出阈值 .
    */
    /* 接口职责 :
        供调用方了解判定口径 . 阈值为 0.5 , 即票数占比须严格大于它 .
    */
    public double evolutionThreshold() {
        return EVOLUTION_THRESHOLD;
    }

}
