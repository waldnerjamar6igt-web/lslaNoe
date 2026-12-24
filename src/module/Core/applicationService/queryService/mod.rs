// 包释意 :
//    **读那一路的编排** : 纯查询请求的唯一清单 .
//    一 , **queryService 自由函数** —— 六个查询与两个校验用例 :
//        listRepos / getRepo / listVersions / getVersion / getRepoStats / cmpVersionDiff
//        / verifyVersion / verifyRepo .
//        直接接收只读 **QueryMapper** 引用 , 不认识 CommandMapper .
//    二 , **queryFormatter 自由函数** —— 把记录排成给人看的文字 ; 纯函数 , 不写终端 .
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
pub use queryFormatterModule::{
    formatRepoDetail, formatRepoStats, formatRepoVerify, formatRepos, formatVersionDetail,
    formatVersionVerify, formatVersions,
};
#[path = "queryService.rs"]
mod queryServiceModule;
pub use queryServiceModule::{
    cmpVersionDiff, fileSummary, folderNodeView, getRepo, getRepoStats, getVersion, listRepos,
    listVersions, page, repoDetail, repoStats, repoSummary, versionDetail, versionSummary,
};
#[path = "verifyReport.rs"]
mod verifyReportModule;
pub use verifyReportModule::{
    chunkIssueKind, chunkIssueVO, chunkUsageVO, damagedFileSummary, damagedVersionSummary,
    repoVerifyReport, versionVerifyReport,
};
#[path = "verifyEngine.rs"]
mod verifyEngineModule;
#[path = "verifyService.rs"]
mod verifyServiceModule;
pub use verifyServiceModule::{verifyRepo, verifyVersion};
#[cfg(test)]
#[path = "verifyTest.rs"]
mod verifyTestModule;
#[path = "versionVO.rs"]
mod versionVOModule;
pub use versionVOModule::versionVO;
