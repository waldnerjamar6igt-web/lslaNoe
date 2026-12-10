package com.lsla.lslanoe.Domain.Repo.repoImplChildComponent;

import java.util.List;
import java.util.Map;

/* 组件释意 :
    内部文件身份投票器 .
    它是 Repo 的实现子组件 .
    它解决的问题是 : 一次备份中的某个文件 , 到底是某个已有文件的演进版本 , 还是一个全新的文件 ?
    判据是 chunk 命中率 : 若本次文件的 chunk 中 , 超过一半都能命中同一个已有内部文件身份 ,
    就认为它是那个文件的演进 ; 否则它是新文件 .
    原话 : "function VoteOutIntnlFileId(cacheInRAM , chunkOdrList) return intnlFileId :
            cacheInRAM just like a hashTable , meaning evry chunkHash is used by which intnlFile .
            and let versionFile's chunk's chunkHash to hit cache , to count which intnlFile ocr most frquently .
            get the intnlFileId / if the intnlFileId ocred most frquently count / versionFile's chunk count > 50 % ,
            we thk this version file is evolved form that intnlFile . else auto create a intnlFile" .
*/
/* 持有的数据 :
    无 . 本组件无状态 , 其判定完全依赖传入的内存缓存与候选 id .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 依据内存缓存统计本次文件 chunk 的命中 , 得出应当使用的内部文件身份 .
    2. 边界 : 不写内存缓存 . 登记由调用方在结果确定后进行 .
    3. 边界 : 不分配 id . 新身份的候选 id 由调用方提供 .
    4. 边界 : 不触碰文件系统与数据库 .
*/
final class IntnlFileIdVoter {

    /* 阈值 : 命中数占比严格大于此值 , 才判定为已有文件的演进 . 原话 : "> 50 %" . */
    private static final double EVOLUTION_THRESHOLD = 0.5;

    /* 职责实现 :
        实现原话中的 VoteOutIntnlFileId : 投票得出内部文件身份 .
    */
    /* 接口释意 :
        输入内存缓存 , 本次文件的 chunk 哈希顺序表 , 以及一个新身份的候选 id .
    */
    /* 接口职责 :
        统计本次文件的每个 chunk 命中了哪些已有内部文件身份 ,
        取命中次数最多者 ; 若其命中数占 chunk 总数的比例严格大于 50 % , 判定本次文件是该身份文件的演进 , 沿用该身份 ;
        否则判定为新文件 , 返回调用方给出的候选 id .
        空 chunk 顺序表 ( 空文件 ) 不进入投票 , 直接返回候选 id .
    */
    Long voteOut(ChunkCacheInRAM cacheInRAM, List<String> chunkHashes, Long newIntnlFileIdCandidate) {
        throw new UnsupportedOperationException("投票实现待补");
    }

}
