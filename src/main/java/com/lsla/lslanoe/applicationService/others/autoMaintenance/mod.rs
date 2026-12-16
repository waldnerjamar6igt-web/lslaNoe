// 包释意 :
//    **定期触发的组件** .
//    本包收集"什么时候该做一次"的来源 : 它们自己不做业务 , 只按时间点去叫编排层 .
//
//    **包内的组件** :
//        一 , **AutoRepoBackUper** —— 按每个 repo 自己设定的间隔 , 定期触发一次备份 .
//             它只管"到点了" , 备份的内在过程归 CommandService.backUpRepo .
//        二 , **AutoRepoMaintainer** —— 定期探一次每个 repo 的目标路径 ,
//             经 CommandService.maintainRepoPathStatus 把结论落库 .
//             它与用户手动触发是同一件事的两个来源 ,
//             区别只在该走"让路"还是"排队" .
//
//    **为什么二者同住一包** :
//    它们是同一类东西 —— 无状态 、 按时间驱动 、 只调用一个用例 .
//    分居两包时 , "项目里有哪些定期组件"这个问题要在目录树里各找一处 ;
//    合到一包 , 答案是 one ls .
//
//    **本包的边界** :
//    1. **不判定 , 不编排** : 判据在业务对象 , 次序在 CommandService .
//    2. **不持有任何业务数据** : 间隔与时刻存在库里 , 由 Mapper 读写 .
//    3. **不管理 repo 生死** : 那归 RepoManageEngine .
//    4. **现状 : 两个类都还是空壳** , 定期逻辑尚未实现 ;
//       它们的存在只是先把"归属"钉下来 .

#[path = "autoRepoBackUper.rs"]
mod autoRepoBackUperModule;
pub use autoRepoBackUperModule::autoRepoBackUper;
#[path = "autoRepoMaintainer.rs"]
mod autoRepoMaintainerModule;
pub use autoRepoMaintainerModule::autoRepoMaintainer;
