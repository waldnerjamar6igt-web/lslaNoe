package com.lsla.lslanoe.Domain.VersionDiff;

/* 组件释意 :
    一次对比的**总账** : 各类变化各有多少 , 以及三个口径的字节量 .
    它是 VersionDiff 的第一眼入口 —— 明细再多 , 先看这一行 .
*/
/* 影射的数据 :
    一 , **按文件计数的六类** :
        added / removed / contentChanged / metadataChanged / unchanged /
        moved / replacedIdentity .
        **七个计数互不重叠** : 一个路径只会落进其中一类 ;
        搬家的路径算在 moved 里 , 不再计入 added 与 removed .
        replacedIdentity 计入"两版同路径但身份不同"的那一类 ,
        不再计入 contentChanged / unchanged .
    二 , **三个字节口径** :
        bytesAdded : 后一版新增内容的文件总量 ( 这些内容要新存 ) ;
        bytesRemoved : 前一版有而后一版没有的文件总量 ( 这些内容可回收 ) ;
        bytesModified : 身份与路径都在 , 但内容变了的文件 , **后一版的大小** .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 .
    2. **计数口径写死在 VersionDiffEngine** : 本记录不自行推导 ,
       免得两个地方各算一遍而分叉 .
    3. 边界 : bytes 是**文件大小** , 不是 chunk 字节数 ;
       chunk 侧的账见 ChunkDelta .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record DiffSummary(
        int added,
        int removed,
        int contentChanged,
        int metadataChanged,
        int unchanged,
        int moved,
        int replacedIdentity,
        long bytesAdded,
        long bytesRemoved,
        long bytesModified) {
}
