// API 层：lslaNoe 对外统一操作抽象，服务于 CLI 前端与 Shell 指令调用。
//
// 本模块位于 core crate 的 API 包（src/API/），
// 不修改核心 domain / applicationService 的业务逻辑。核心保持纯业务逻辑与业务编排，本层负责：
//   一，统一请求 / 响应模型（apiRequest / apiResponse）；
//   二，统一错误出口（apiError，把核心 error 收敛为稳定错误码）；
//   三，CLI 参数与 Shell 单行命令的统一解析（commandParser）；
//   四，统一执行入口与面向两种前端的抽象契约（apiOperations / apiService）；
//   五，统一文本呈现（apiPresenter），前端可直接打印，也可读取结构化响应自行渲染；
//   六，默认运行时装配（apiBootstrap / openDefaultApi），按 XDG / FHS 解析路径并打开 SQLite 与自动备份运行时。

//! lslaNoe API 抽象操作层。
//!
//! API 层只做适配与抽象，不承载业务规则：
//! - 写用例委托给 applicationService::commandService；
//! - 查询用例委托给 applicationService::queryService；
//! - 自动备份命令委托给 module::autoBackup（autoCli / scheduleService / statusQuery）；
//! - 领域对象、门锁、事务边界仍归核心与自动备份组件。

#[path = "apiError.rs"]
mod apiErrorModule;
pub use apiErrorModule::apiError;
pub use apiErrorModule::apiErrorCode;
pub use apiErrorModule::apiResult;

#[path = "apiRequest.rs"]
mod apiRequestModule;
pub use crate::module::autoBackup::api::autoCli::AutoCommand;
pub use crate::module::autoBackup::AutoBackupRuntime;
pub use apiRequestModule::apiRequest;

#[path = "apiResponse.rs"]
mod apiResponseModule;
pub use apiResponseModule::apiResponse;
pub use apiResponseModule::repoCreatedResult;
pub use apiResponseModule::repoPathStatusMaintainedResult;
pub use apiResponseModule::repoRemovedResult;
pub use apiResponseModule::versionBackedUpResult;
pub use apiResponseModule::versionRemovedResult;
pub use apiResponseModule::versionRestoredResult;

#[path = "apiOperations.rs"]
mod apiOperationsModule;
pub use apiOperationsModule::apiOperations;

#[path = "apiService.rs"]
mod apiServiceModule;
pub use apiServiceModule::apiService;

#[path = "apiBootstrap.rs"]
mod apiBootstrapModule;
pub use apiBootstrapModule::openDefaultApi;

#[path = "commandParser.rs"]
pub mod commandParser;

#[path = "apiPresenter.rs"]
pub mod apiPresenter;

// 统一重导出核心读侧模型与外部装配所需端口，调用方通过 crate::API 使用。
pub use crate::module::Core::applicationService::commandService::commandPorts;
pub use crate::module::Core::applicationService::lock::lockManager;
pub use crate::module::Core::applicationService::lock::repoLockManager;
pub use crate::module::Core::applicationService::queryService::chunkIssueKind;
pub use crate::module::Core::applicationService::queryService::chunkIssueVO;
pub use crate::module::Core::applicationService::queryService::chunkUsageVO;
pub use crate::module::Core::applicationService::queryService::damagedFileSummary;
pub use crate::module::Core::applicationService::queryService::damagedVersionSummary;
pub use crate::module::Core::applicationService::queryService::fileSummary;
pub use crate::module::Core::applicationService::queryService::folderNodeView;
pub use crate::module::Core::applicationService::queryService::page;
pub use crate::module::Core::applicationService::queryService::repoDetail;
pub use crate::module::Core::applicationService::queryService::repoStats;
pub use crate::module::Core::applicationService::queryService::repoSummary;
pub use crate::module::Core::applicationService::queryService::repoVerifyReport;
pub use crate::module::Core::applicationService::queryService::versionDetail;
pub use crate::module::Core::applicationService::queryService::versionSummary;
pub use crate::module::Core::applicationService::queryService::versionVerifyReport;
pub use crate::module::Core::domain::mapper::chunkManager;
pub use crate::module::Core::domain::mapper::commandMapper;
pub use crate::module::Core::domain::mapper::queryMapper;
pub use crate::module::Core::domain::repository::repo::pathStatus;
pub use crate::module::Core::domain::repository::repo::pathStatusChange;
pub use crate::module::Core::domain::versionDiffEngine::others::versionDiff;
pub use crate::module::Core::Infru::system::time::instant;

#[cfg(test)]
#[path = "apiLayerTest.rs"]
mod apiLayerTest;
