// 组件释意 :
//    一个文件**内容**的变化明细 .
//    它的判据是两块清单 ( chunkHashList ) —— 入参 VO 给出的内容指纹 :
//    两张表逐项相同 , 即视为内容相同 ( 同一份内容切两次得到同一张清单 ) ;
//    两张表若不同 , 还能说出**差在哪些块上** .
//    原话 : "出现内容改变 ( 通过file的metaData应该可以判断)" .
//
//    **它不读字节 , 也不对"怎么切"提任何要求** :
//    切分怎么来 , 是备份时的事 ; 本记录只陈述"两张表怎么样" .
//
// 影射的数据 :
//    一 , **equal** : 前后两块清单是否逐项相同 ( 且本轮可验证 ) .
//    二 , **basis** : 本次判定用的**依据** —— 块清单 , 还是降级到 大小 + 修改时刻 .
//        **它必须写出来** : 两种依据的精度不同 ,
//        看结论的人有权知道"这是逐块比对出来的 , 还是只看了元信息" .
//    三 , **sizeChanged / sizeBefore / sizeAfter** : 大小是否变 / 前后值 .
//        **它与 equal 不总是一致的方向** :
//        内容可以变而大小不变 ( 等长改写 ) , 也可以变且变大小 ;
//        故两者分开报 , 不互相推导 .
//    四 , **chunksBefore / chunksAfter** : 前后切出的块数 .
//    五 , **sharedChunks / onlyInBefore / onlyInAfter** : 前后两张表的集合运算结果 ,
//        即"复用了几块 , 丢了几块 , 新写了几块" —— 这是空间账 .
//    六 , **changedChunkCount** : 按下标逐位比对 , 值不同的位置个数 .
//        它衡量"改动是局部的还是全局重排" :
//        局部改写的文件 , changedChunkCount 远小于 onlyInAfter 。
//    七 , **firstChangedChunkIndexes** : 前若干个不同位置的下标 ( 有上限 ) .
//        用来回答"改在文件的哪一段" .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 , 构造后不可变 .
//
// 职责和边界 :
//    1. 只承载数据 . 计算全在 versionDiffEngine 模块 .
//    2. **不谎报精度** : 它只到"块"这一层 , 报不了字节偏移 ;
//       块内改了哪几个字节 , 光凭哈希看不出来 .
//       降级到元信息时 ( basis = SIZE_AND_MTIME ) , 连"哪块变了"都答不出 ,
//       此时 chunks* 与 changedChunkCount 只是"当时有多少块" , 不是比对结果 .
//    3. 边界 : 不解释业务 , 不格式化 .
//
// 一致性 :
//    竞写 : 不存在 ( 不可变 ) .
//    原子性 : 构造一次即成定格 .
//
// 组件释意 :
//        这次"内容是否相同"是凭什么判的 .
//        **必须写出来 , 因为两种依据的精度差着一个量级** :
//        块清单是逐块比对 , 能指出差在哪 ; 元信息只能给出"大小或时刻变了" .
//
//
// 职责和边界 :
//        1. 两种取值 , 互斥 .
//        2. 边界 : 不表达"依据可不可靠" , 只表达"用的是什么" ——
//           可靠性由 notes 里的降级说明承担 .
//
//
// 一致性 :
//        竞写 : 不涉及 ( 枚举常量 ) .
//        原子性 : 不涉及 .
//
//
// 按 chunk 顺序表逐项比对 : 最精确 , 能报出差异位置 .
//
// 块清单不可用 ( 没装内容 ) , 降级按 大小 + 修改时刻 判断 :
//           只能回答"看起来变没变" , 答不出差在哪 .

/* 组件释意 :
    一个文件**内容**的变化明细。
    判据是两块清单（chunkHashList）—— 两张表逐项相同，即视为内容相同；
    两张表若不同，还能说出**差在哪些块上**。

    它不读字节，也不对"怎么切"提任何要求。
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct contentChange {
    pub equal: bool,
    pub basis: contentBasis,
    pub sizeChanged: bool,
    pub sizeBefore: i64,
    pub sizeAfter: i64,
    pub chunksBefore: i32,
    pub chunksAfter: i32,
    pub sharedChunks: i32,
    pub onlyInBefore: i32,
    pub onlyInAfter: i32,
    pub changedChunkCount: i32,
    pub firstChangedChunkIndexes: Vec<i32>,
}

impl contentChange {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        equal: bool,
        basis: contentBasis,
        sizeChanged: bool,
        sizeBefore: i64,
        sizeAfter: i64,
        chunksBefore: i32,
        chunksAfter: i32,
        sharedChunks: i32,
        onlyInBefore: i32,
        onlyInAfter: i32,
        changedChunkCount: i32,
        firstChangedChunkIndexes: Vec<i32>,
    ) -> Self {
        Self {
            equal,
            basis,
            sizeChanged,
            sizeBefore,
            sizeAfter,
            chunksBefore,
            chunksAfter,
            sharedChunks,
            onlyInBefore,
            onlyInAfter,
            changedChunkCount,
            firstChangedChunkIndexes,
        }
    }
}

/* 组件释意 :
    这次"内容是否相同"是凭什么判的。
    必须写出来，因为两种依据的精度差着一个量级：
    块清单是逐块比对，能指出差在哪；元信息只能给出"大小或时刻变了"。
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum contentBasis {
    /* 按 chunk 顺序表逐项比对：最精确，能报出差异位置。 */
    chunkHashes,
    /* 块清单不可用（没装内容），降级按 大小 + 修改时刻 判断。 */
    sizeAndMtime,
}
