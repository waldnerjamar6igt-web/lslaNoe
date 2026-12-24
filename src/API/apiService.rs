// API 层标准实现：把统一请求转成对 applicationService 的调用。
//
// 写操作委托给 commandService 用例函数（门锁、事务与业务规则全部保留在核心）；
// 读操作与只读校验用例委托给 queryService（只读、无写权限）；
// 自动备份命令委托给 module::autoBackup 的 autoCli / scheduleService / statusQuery；
// repo generate 默认在创建仓库后触发首次自动备份基线并注册计划；本层不重新实现任何业务判定。
//
// 装配说明：
//   一，mapper 与 queryMapper 必须指向同一份底层存储视图；
//       commandPorts 与本层各持有一份 queryMapper，
//       因此 q 需要实现 Clone（通常是共享状态的轻量克隆）。
//   二，withRepoLock 使用核心默认进程内门锁 repoLockManager；
//       如需替换锁实现，使用 new 传入自定义 lockManager。
//   三，fromServices 接受已经装好的 commandPorts 与 queryMapper，适用于自定义装配场景；
//   四，withAutoBackupRuntime 注入自动备份运行时（默认由 openDefaultApi 装配）；
//       未注入时自动备份命令返回 illegalState，generateRepo 不附加自动备份摘要。

use std::path::{Path, PathBuf};

use crate::module::autoBackup::api::autoCli::{self, AutoCommand};
use crate::module::autoBackup::applicationService::scheduleService;
use crate::module::autoBackup::domain::rule;
use crate::module::autoBackup::AutoBackupRuntime;
use crate::module::Core::applicationService::commandService::{self, commandPorts};
use crate::module::Core::applicationService::lock::lockManager;
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::applicationService::queryService::{
    cmpVersionDiff, getRepo, getRepoStats, getVersion, listRepos, listVersions, page, repoDetail,
    repoStats, repoSummary, repoVerifyReport, verifyRepo, verifyVersion, versionDetail,
    versionSummary, versionVerifyReport,
};
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::versionDiffEngine::others::versionDiff;
use crate::module::Core::Infru::system::time;

use super::apiError;
use super::apiErrorCode;
use super::apiOperations;
use super::apiRequest;
use super::apiResponse;
use super::apiResult;
use super::commandParser;
use super::repoCreatedResult;
use super::repoPathStatusMaintainedResult;
use super::repoRemovedResult;
use super::versionBackedUpResult;
use super::versionRemovedResult;
use super::versionRestoredResult;

pub struct apiService<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager> {
    command: commandPorts<m, q, c, l>,
    queryMapper: q,
    autoBackupRuntime: Option<AutoBackupRuntime>,
}

impl<m: commandMapper, q: queryMapper + Clone, c: chunkManager, l: lockManager>
    apiService<m, q, c, l>
{
    /* 标准装配：四端口齐全，queryMapper 需可 Clone 以同时供写侧与读侧使用；
    tempChunkRoot 由装配层按 XDG / FHS 解析后注入。 */
    pub fn new(
        mapper: m,
        queryMapper: q,
        chunkManager: c,
        lockManager: l,
        tempChunkRoot: PathBuf,
    ) -> Self {
        let queryCopy = queryMapper.clone();
        Self {
            command: commandPorts::new(
                mapper,
                queryMapper,
                chunkManager,
                lockManager,
                tempChunkRoot,
            ),
            queryMapper: queryCopy,
            autoBackupRuntime: None,
        }
    }
}

impl<m: commandMapper, q: queryMapper + Clone, c: chunkManager>
    apiService<m, q, c, repoLockManager>
{
    /* 便捷装配：使用核心默认进程内门锁。 */
    pub fn withRepoLock(
        mapper: m,
        queryMapper: q,
        chunkManager: c,
        tempChunkRoot: PathBuf,
    ) -> Self {
        Self::new(
            mapper,
            queryMapper,
            chunkManager,
            repoLockManager::new(),
            tempChunkRoot,
        )
    }
}

impl<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager> apiService<m, q, c, l> {
    /* 直接接管已经装好的 commandPorts 与只读 queryMapper，不要求 queryMapper: Clone。 */
    pub fn fromServices(command: commandPorts<m, q, c, l>, queryMapper: q) -> Self {
        Self {
            command,
            queryMapper,
            autoBackupRuntime: None,
        }
    }

    pub fn withAutoBackupRuntime(mut self, runtime: AutoBackupRuntime) -> Self {
        self.autoBackupRuntime = Some(runtime);
        self
    }

    /* ------------------------------------------------------------------ */
    /* 写用例                                                              */
    /* ------------------------------------------------------------------ */

    pub fn generateRepo(&mut self, targetPath: &Path) -> apiResult<repoCreatedResult> {
        self.generateRepoWithOptions(targetPath, None, true)
    }

    pub fn generateRepoWithOptions(
        &mut self,
        targetPath: &Path,
        intervalSecs: Option<i64>,
        autoEnabled: bool,
    ) -> apiResult<repoCreatedResult> {
        if let Some(intervalSecs) = intervalSecs {
            rule::validateIntervalSecs(intervalSecs).map_err(apiError::from)?;
        }
        let repo =
            commandService::generateRepo(&mut self.command, targetPath).map_err(apiError::from)?;
        let repoId = repo.getRepoId();
        let targetPathValue = repo.getTargetPath().map(|path| path.to_path_buf());
        let pathStatus = repo.getPathStatus();
        let generateTime = repo.getGenerateTime();
        let mut autoBackupLines = Vec::new();
        if let Some(runtime) = self.autoBackupRuntime.as_mut() {
            let nowMs = time::now().timestamp_millis();
            let summary = scheduleService::onRepoCreated(
                &runtime.store,
                &mut runtime.gateway,
                repoId,
                intervalSecs,
                Some(autoEnabled),
                nowMs,
            )
            .map_err(apiError::from)?;
            autoBackupLines = autoCli::formatRunSummary(&summary, &runtime.store, repoId)
                .map_err(apiError::from)?;
        }
        Ok(repoCreatedResult {
            repoId,
            targetPath: targetPathValue,
            pathStatus,
            generateTime,
            autoBackupLines,
        })
    }

    pub fn backUpRepo(&mut self, repoId: i64) -> apiResult<versionBackedUpResult> {
        let versionId =
            commandService::backUpRepo(&mut self.command, repoId).map_err(apiError::from)?;
        Ok(versionBackedUpResult { repoId, versionId })
    }

    pub fn restoreVersionTo(
        &mut self,
        versionId: i64,
        targetPath: &Path,
    ) -> apiResult<versionRestoredResult> {
        commandService::restoreVersionTo(&mut self.command, versionId, targetPath)
            .map_err(apiError::from)?;
        Ok(versionRestoredResult {
            versionId,
            targetPath: targetPath.to_path_buf(),
        })
    }

    pub fn removeVersion(&mut self, versionId: i64) -> apiResult<versionRemovedResult> {
        commandService::removeVersion(&mut self.command, versionId).map_err(apiError::from)?;
        Ok(versionRemovedResult { versionId })
    }

    pub fn removeRepo(&mut self, repoId: i64) -> apiResult<repoRemovedResult> {
        commandService::removeRepo(&mut self.command, repoId).map_err(apiError::from)?;
        Ok(repoRemovedResult { repoId })
    }

    pub fn maintainRepoPathStatus(
        &mut self,
        repoId: i64,
    ) -> apiResult<repoPathStatusMaintainedResult> {
        let change = commandService::maintainRepoPathStatus(&mut self.command, repoId)
            .map_err(apiError::from)?;
        Ok(repoPathStatusMaintainedResult { repoId, change })
    }

    pub fn runAutoCommand(&mut self, command: AutoCommand) -> apiResult<Vec<String>> {
        if matches!(&command, AutoCommand::Help) {
            return Ok(autoCli::helpLines());
        }
        let runtime = self.autoBackupRuntime.as_mut().ok_or_else(|| {
            apiError::of(
                apiErrorCode::illegalState,
                "当前 API 服务未装配自动备份运行时",
            )
        })?;
        autoCli::runAutoCommand(
            command,
            &runtime.store,
            &mut runtime.gateway,
            &runtime.lockPath,
        )
        .map_err(apiError::from)
    }

    /* ------------------------------------------------------------------ */
    /* 查询用例                                                            */
    /* ------------------------------------------------------------------ */

    pub fn listRepos(&self) -> apiResult<Vec<repoSummary>> {
        listRepos(&self.queryMapper).map_err(apiError::from)
    }

    pub fn getRepo(&self, repoId: i64) -> apiResult<repoDetail> {
        getRepo(&self.queryMapper, repoId).map_err(apiError::from)
    }

    pub fn listVersions(
        &self,
        repoId: i64,
        page: i32,
        size: i32,
    ) -> apiResult<page<versionSummary>> {
        listVersions(&self.queryMapper, repoId, page, size).map_err(apiError::from)
    }

    pub fn getVersion(&self, versionId: i64) -> apiResult<versionDetail> {
        getVersion(&self.queryMapper, versionId).map_err(apiError::from)
    }

    pub fn getRepoStats(&self, repoId: i64) -> apiResult<repoStats> {
        getRepoStats(&self.queryMapper, repoId).map_err(apiError::from)
    }

    pub fn cmpVersionDiff(
        &self,
        versionIdBefore: i64,
        versionIdAfter: i64,
    ) -> apiResult<versionDiff> {
        cmpVersionDiff(&self.queryMapper, versionIdBefore, versionIdAfter).map_err(apiError::from)
    }

    pub fn verifyVersion(&self, versionId: i64) -> apiResult<versionVerifyReport> {
        verifyVersion(&self.queryMapper, &self.command.chunkManager, versionId)
            .map_err(apiError::from)
    }

    pub fn verifyRepo(&self, repoId: i64) -> apiResult<repoVerifyReport> {
        verifyRepo(&self.queryMapper, &self.command.chunkManager, repoId).map_err(apiError::from)
    }

    /* ------------------------------------------------------------------ */
    /* 统一执行入口：CLI 与 Shell 共用                                      */
    /* ------------------------------------------------------------------ */

    pub fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse> {
        match request {
            apiRequest::help => Ok(apiResponse::help(commandParser::usageLines())),
            apiRequest::generateRepo {
                targetPath,
                intervalSecs,
                autoEnabled,
            } => Ok(apiResponse::repoCreated(self.generateRepoWithOptions(
                &targetPath,
                intervalSecs,
                autoEnabled,
            )?)),
            apiRequest::backUpRepo { repoId } => {
                Ok(apiResponse::versionBackedUp(self.backUpRepo(repoId)?))
            }
            apiRequest::restoreVersionTo {
                versionId,
                targetPath,
            } => Ok(apiResponse::versionRestored(
                self.restoreVersionTo(versionId, &targetPath)?,
            )),
            apiRequest::removeVersion { versionId } => {
                Ok(apiResponse::versionRemoved(self.removeVersion(versionId)?))
            }
            apiRequest::removeRepo { repoId } => {
                Ok(apiResponse::repoRemoved(self.removeRepo(repoId)?))
            }
            apiRequest::maintainRepoPathStatus { repoId } => Ok(
                apiResponse::repoPathStatusMaintained(self.maintainRepoPathStatus(repoId)?),
            ),
            apiRequest::listRepos => Ok(apiResponse::reposListed(self.listRepos()?)),
            apiRequest::getRepo { repoId } => Ok(apiResponse::repoFetched(self.getRepo(repoId)?)),
            apiRequest::listVersions { repoId, page, size } => Ok(apiResponse::versionsListed(
                self.listVersions(repoId, page, size)?,
            )),
            apiRequest::getVersion { versionId } => {
                Ok(apiResponse::versionFetched(self.getVersion(versionId)?))
            }
            apiRequest::getRepoStats { repoId } => {
                Ok(apiResponse::repoStatsFetched(self.getRepoStats(repoId)?))
            }
            apiRequest::cmpVersionDiff {
                versionIdBefore,
                versionIdAfter,
            } => Ok(apiResponse::versionDiffed(
                self.cmpVersionDiff(versionIdBefore, versionIdAfter)?,
            )),
            apiRequest::verifyVersion { versionId } => {
                Ok(apiResponse::versionVerified(self.verifyVersion(versionId)?))
            }
            apiRequest::verifyRepo { repoId } => {
                Ok(apiResponse::repoVerified(self.verifyRepo(repoId)?))
            }
            apiRequest::autoCommand { command } => {
                let isHelp = matches!(&command, AutoCommand::Help);
                let lines = self.runAutoCommand(command)?;
                if isHelp {
                    Ok(apiResponse::help(lines))
                } else {
                    Ok(apiResponse::autoCommandResult(lines))
                }
            }
        }
    }

    /* CLI 模式便捷入口：argv → 解析 → 执行。 */
    pub fn executeCliArgs(&mut self, args: &[String]) -> apiResult<apiResponse> {
        let request = commandParser::parseCliArgs(args)?;
        self.execute(request)
    }

    /* Shell 指令便捷入口：单行文本 → 解析 → 执行。 */
    pub fn executeShellLine(&mut self, line: &str) -> apiResult<apiResponse> {
        let request = commandParser::parseShellLine(line)?;
        self.execute(request)
    }
}

impl<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager> apiOperations
    for apiService<m, q, c, l>
{
    fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse> {
        apiService::execute(self, request)
    }
}
