// 包释意 :
//    **读那一路的编排** : 纯查询请求的唯一清单 .
//    一 , **QueryService** —— 六个查询 :
//        列仓库 / 仓库详情 / 版本分页 / 版本内容 / 仓库体量 / 两版对比 .
//        它只认识 **QueryMapper** , 不认识 CommandMapper .
//    二 , **QueryFormatter** —— 把记录排成给人看的文字 ; 纯静态 , 不写终端 .
//    三 , **VersionVO / FileVO / FolderNodeVO** —— 对比与呈现用的**只读模型** :
//        装载完即与 Version 实例脱钩 . 由 QueryMapper 产出 , 故归读侧 .
//
//    **它为什么拿不到写权限** :
//    本包只依赖 QueryMapper , 而那个接口**一个写方法都没有** .
//    于是"查询不会改数据"这件事不需要靠纪律维持 —— 类型上就做不到 .
//    原话 : "因为我现在这个mapper 既便利了 command 用例 也便利了 query用例" ——
//    拆开之后 , 便利不再需要以"交出写权限"为代价 .
//
//    **本包只做编排 , 不做判定** :
//    "什么叫内容变了""怎么分页""哪里算磁盘实占" 各有归属
//    ( VersionDiffEngine / QueryMapper / 调用方 ) , 本包只负责次序与形状 .

#[path = "fileVO.rs"]
mod fileVOModule;
pub use fileVOModule::fileVO;
#[path = "folderNodeVO.rs"]
mod folderNodeVOModule;
pub use folderNodeVOModule::folderNodeVO;
#[path = "queryFormatter.rs"]
mod queryFormatterModule;
pub use queryFormatterModule::queryFormatter;
#[path = "queryService.rs"]
mod queryServiceModule;
pub use queryServiceModule::fileSummary;
pub use queryServiceModule::folderNodeView;
pub use queryServiceModule::page;
pub use queryServiceModule::queryService;
pub use queryServiceModule::repoDetail;
pub use queryServiceModule::repoStats;
pub use queryServiceModule::repoSummary;
pub use queryServiceModule::versionDetail;
pub use queryServiceModule::versionSummary;
#[path = "versionVO.rs"]
mod versionVOModule;
pub use versionVOModule::versionVO;
