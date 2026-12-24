// API 层统一响应模型。
//
// 写用例返回 API 层自己的结果记录（只抽取调用方需要的事实）；
// 查询用例直接复用 queryService 的只读呈现模型，避免重复定义与口径漂移。
// 所有响应都通过 apiPresenter::render 转成文本行，CLI 与 Shell 共用同一套呈现。

use std::path::PathBuf;

use crate::module::Core::applicationService::queryService::page;
use crate::module::Core::applicationService::queryService::repoDetail;
use crate::module::Core::applicationService::queryService::repoStats;
use crate::module::Core::applicationService::queryService::repoSummary;
use crate::module::Core::applicationService::queryService::repoVerifyReport;
use crate::module::Core::applicationService::queryService::versionDetail;
use crate::module::Core::applicationService::queryService::versionSummary;
use crate::module::Core::applicationService::queryService::versionVerifyReport;
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::domain::repository::repo::pathStatusChange;
use crate::module::Core::domain::versionDiffEngine::others::versionDiff;
use crate::module::Core::Infru::system::time::instant;

/* 创建仓库的响应快照。 */
#[derive(Debug, Clone)]
pub struct repoCreatedResult {
    pub repoId: i64,
    pub targetPath: Option<PathBuf>,
    pub pathStatus: pathStatus,
    pub generateTime: instant,
    pub autoBackupLines: Vec<String>,
}

/* 备份仓库的响应。 */
#[derive(Debug, Clone)]
pub struct versionBackedUpResult {
    pub repoId: i64,
    pub versionId: i64,
}

/* 还原版本的响应。 */
#[derive(Debug, Clone)]
pub struct versionRestoredResult {
    pub versionId: i64,
    pub targetPath: PathBuf,
}

/* 删除版本的响应。 */
#[derive(Debug, Clone)]
pub struct versionRemovedResult {
    pub versionId: i64,
}

/* 删除仓库的响应。 */
#[derive(Debug, Clone)]
pub struct repoRemovedResult {
    pub repoId: i64,
}

/* 维护路径状态的响应：给出本次检查带来的变化方向。 */
#[derive(Debug, Clone)]
pub struct repoPathStatusMaintainedResult {
    pub repoId: i64,
    pub change: pathStatusChange,
}

/* 统一响应枚举。每个变体对应 apiRequest 的一个操作结果。
versionDiff 自身较大，保留直接持有以避免要求调用方解包 Box。 */
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum apiResponse {
    help(Vec<String>),
    repoCreated(repoCreatedResult),
    versionBackedUp(versionBackedUpResult),
    versionRestored(versionRestoredResult),
    versionRemoved(versionRemovedResult),
    repoRemoved(repoRemovedResult),
    repoPathStatusMaintained(repoPathStatusMaintainedResult),
    reposListed(Vec<repoSummary>),
    repoFetched(repoDetail),
    versionsListed(page<versionSummary>),
    versionFetched(versionDetail),
    repoStatsFetched(repoStats),
    versionDiffed(versionDiff),
    versionVerified(versionVerifyReport),
    repoVerified(repoVerifyReport),
    autoCommandResult(Vec<String>),
}
