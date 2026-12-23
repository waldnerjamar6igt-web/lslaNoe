// 组件释意 :
//    **两版之间在 chunk 层面的账** .
//    它回答的是备份软件才关心的问题 : 这次演进 , 库里真正多存了多少块 , 又能少存多少块 .
//    这份账**直接决定"删掉旧版能省多少空间"** ——
//    只有只在前一版出现的块 , 才是删掉前一版之后可以被收回的 .
//
// 影射的数据 :
//    一 , **chunksBefore / chunksAfter** : 两版各自引用到的**去重**块数 .
//    二 , **sharedChunks** : 两版都引用的块数 —— 这些块无论删哪一版都收不回 .
//    三 , **onlyInBefore** : 只在前一版出现的块数 —— **删掉前一版可回收的量** .
//    四 , **onlyInAfter** : 只在后一版出现的块数 —— **这次演进新存的量** .
//    关系恒成立 : chunksAfter = sharedChunks + onlyInAfter ,
//                chunksBefore = sharedChunks + onlyInBefore .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 .
//
// 职责和边界 :
//    1. 只承载数据 .
//    2. **按块计数 , 不按字节** : 单个块的大小由切分决定 , 并不写进引用表 ,
//       故这里不假装知道字节数 ; 字节侧的近似账见 DiffSummary .
//    3. 边界 : 它是**两版之间**的账 , 不是整仓的账 ;
//       整仓层面还有别的版本引用着这些块 , 那要问库 , 不归本记录 .
//
// 一致性 :
//    竞写 : 不存在 ( 不可变 ) 。
//    原子性 : 构造一次即成定格 .

/* 组件释意 :
    **两版之间在 chunk 层面的账**。
    它回答的是备份软件才关心的问题：这次演进，库里真正多存了多少块，又能少存多少块。

    关系恒成立：chunksAfter = sharedChunks + onlyInAfter，
                chunksBefore = sharedChunks + onlyInBefore。
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct chunkDelta {
    pub chunksBefore: i32,
    pub chunksAfter: i32,
    pub sharedChunks: i32,
    pub onlyInBefore: i32,
    pub onlyInAfter: i32,
}

impl chunkDelta {
    pub fn new(
        chunksBefore: i32,
        chunksAfter: i32,
        sharedChunks: i32,
        onlyInBefore: i32,
        onlyInAfter: i32,
    ) -> Self {
        Self {
            chunksBefore,
            chunksAfter,
            sharedChunks,
            onlyInBefore,
            onlyInAfter,
        }
    }
}
