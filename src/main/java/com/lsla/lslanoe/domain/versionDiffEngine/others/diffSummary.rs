// 组件释意 :
//    一次对比的**总账** : 各类文件操作各有多少 , 以及三个口径的字节量 .
//    原话 : "重点在显示文件的变化" .
//    **它只数文件的操作 , 不数目录的变化** :
//    目录的增删已在 VersionDiff.folders 里逐条列出 , 不另设总账 ——
//    本用例的重点在文件 .
//
// 影射的数据 :
//    一 , **add / removed / moved / contentChanged / metadataChanged / unchanged** :
//        六类文件操作的条数 ;
//        **互不重叠** : 搬家即使同时改了内容 , 也只计入 moved ,
//        不重复计入 contentChanged .
//    二 , **renamed / relocated** : moved 里的两种形态各多少条 ,
//        二者相加可能小于 moved —— 文件名与目录同时变的那些 ,
//        计入 moved 但不计入这两栏 ( 它们既非纯改名也非纯换目录 ) .
//    三 , **bytesAdded / bytesRemoved / bytesModified** :
//        bytesAdded : 后一版新增文件的总量 ( 这些内容要新存 ) ;
//        bytesRemoved : 前一版有而后一版没有的文件总量 ( 可回收 ) ;
//        bytesModified : 内容变了的文件 , **后一版的大小** .
//        搬家**不计入**这三栏 : 它的内容本来就是库里已有的 ( 至少有一部分是 ) ,
//        算进来会虚报"新存了多少" .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 .
//
// 职责和边界 :
//    1. 只承载数据 ; 计数口径写死在 VersionDiffEngine 一处 .
//    2. 边界 : bytes 是**文件大小** , 不是 chunk 字节数 ; chunk 侧的账见 ChunkDelta .
//
// 一致性 :
//    竞写 : 不存在 ( 不可变 ) .
//    原子性 : 构造一次即成定格 .

/* 组件释意 :
    **一次对比的总账**：各类文件操作各有多少，以及三个口径的字节量。

    只数文件的操作，不数目录的变化。
    计数互不重叠：搬家即使同时改了内容，也只计入 moved。
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct diffSummary {
    pub added: i32,
    pub removed: i32,
    pub moved: i32,
    pub renamed: i32,
    pub relocated: i32,
    pub contentChanged: i32,
    pub metadataChanged: i32,
    pub unchanged: i32,
    pub bytesAdded: i64,
    pub bytesRemoved: i64,
    pub bytesModified: i64,
}

impl diffSummary {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        added: i32,
        removed: i32,
        moved: i32,
        renamed: i32,
        relocated: i32,
        contentChanged: i32,
        metadataChanged: i32,
        unchanged: i32,
        bytesAdded: i64,
        bytesRemoved: i64,
        bytesModified: i64,
    ) -> Self {
        Self {
            added,
            removed,
            moved,
            renamed,
            relocated,
            contentChanged,
            metadataChanged,
            unchanged,
            bytesAdded,
            bytesRemoved,
            bytesModified,
        }
    }
}
