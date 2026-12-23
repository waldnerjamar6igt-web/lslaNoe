// 包释意 :
//    **版本对比引擎** .
//    一个层 = 一个包 : 对比这件事的全部件都在这里 ——
//    引擎 ( VersionDiffEngine ) , 结论模型 ( VersionDiff ) ,
//    以及结论里的各个口径 ( FileDiff / FolderDiff / DiffSummary /
//    MetadataChange / ContentChange / ChunkDelta ) .
//
//    **它为什么叫 "Engine"** :
//    因为它对外只有一件事 : 一个静态函数 cmpDiff( 前 , 后 ) .
//    它没有状态 , 不读库 , 不取锁 —— 输入两份快照 , 输出一份结论 .
//    原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用" .
//    故包名与类名同名 : 讲"包"时指的是这台引擎的那一套件 .
//    原话 : "将 versionDiff 包 改为 versionDiffEngine 包" .
//
//    **它的输入是只读快照 , 不是 Version 实例** :
//    VersionVO / FileVO / FolderNodeVO 由查询侧 ( QueryService 包 ) 产出 ——
//    它们是一次装载的产物 , 装载完即与业务对象脱钩 .
//    本包因此不依赖 repository 的实例 , 只依赖那几种形状 .
//    这样"比对"可以脱离数据库被单独测试 ( 见 VersionDiffEngineTest ) .
//
//    **它的四种口径** ( 判据全在本包 , 不散在调用方 ) :
//        一 , **路径口径** : 同一相对路径 → 未变 ;
//        二 , **身份口径** : 路径变了但内部身份相同 → 搬家 ( 改名 / 换目录 ) ,
//             而不是"一删一增" —— 这是文件历史身份识别存在的直接收益 ;
//        三 , **目录口径** : 目录只判增删 , 判不了"改" ;
//        四 , **空间账** : 哪些块共用 / 哪些只在一边 ,
//             决定"这次备份实际要多存多少" .
//
//    **本包的边界** :
//    1. **不读库 , 不写库** : 输入输出都是内存里的记录 .
//    2. **不决定取哪两版** : 那是调用方的选择 ; 跨仓拦截也在调用方 ( 查询侧 ) 之前完成 .
//    3. **不呈现** : 结论是记录 , 排成人看的文字归 QueryFormatter .

pub mod others;
#[path = "versionDiffEngine.rs"]
mod versionDiffEngineModule;
pub use versionDiffEngineModule::versionDiffEngine;
