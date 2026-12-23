// API 层标准实现：把统一请求转成对 applicationService 的调用。
//
// 写操作委托给 commandService（门锁、事务与业务规则全部保留在核心）；
// 读操作委托给 queryService（只读、无写权限）；本层不重新实现任何业务判定。
//
// 装配说明：
//   一，mapper 与 queryMapper 必须指向同一份底层存储视图；
//       commandService 持有 mapper 与 queryMapper，queryService 持有 queryMapper 的副本，
//       因此 q 需要实现 Clone（通常是共享状态的轻量克隆）。
//   二，withRepoLock 使用核心默认进程内门锁 repoLockManager；
//       如需替换锁实现，使用 new 传入自定义 lockManager。
//   三，fromServices 接受已经装好的两个应用服务，适用于自定义装配场景。

use std::path::{Path, PathBuf};

use crate::module::Core::applicationService::commandService::commandService;
use crate::module::Core::applicationService::lock::lockManager;
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::applicationService::queryService::page;
use crate::module::Core::applicationService::queryService::queryService;
use crate::module::Core::applicationService::queryService::repoDetail;
use crate::module::Core::applicationService::queryService::repoStats;
use crate::module::Core::applicationService::queryService::repoSummary;
use crate::module::Core::applicationService::queryService::versionDetail;
use crate::module::Core::applicationService::queryService::versionSummary;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::versionDiffEngine::others::versionDiff;

use super::apiError;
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
    command: commandService<m, q, c, l>,
    query: queryService<q>,
}

impl<m: commandMapper, q: queryMapper + Clone, c: chunkManager, l: lockManager>
    apiService<m, q, c, l>
{
    /* 标准装配：四端口齐全，queryMapper 需可 Clone 以构造只读查询服务；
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
            command: commandService::new(
                mapper,
                queryMapper,
                chunkManager,
                lockManager,
                tempChunkRoot,
            ),
            query: queryService::new(queryCopy),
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
    /* 直接接管已经装好的两个应用服务，不要求 queryMapper: Clone。 */
    pub fn fromServices(command: commandService<m, q, c, l>, query: queryService<q>) -> Self {
        Self { command, query }
    }

    /* ------------------------------------------------------------------ */
    /* 写用例                                                              */
    /* ------------------------------------------------------------------ */

    pub fn generateRepo(&mut self, targetPath: &Path) -> apiResult<repoCreatedResult> {
        let repo = self
            .command
            .generateRepo(targetPath)
            .map_err(apiError::from)?;
        Ok(repoCreatedResult {
            repoId: repo.getRepoId(),
            targetPath: repo.getTargetPath().map(|path| path.to_path_buf()),
            pathStatus: repo.getPathStatus(),
            generateTime: repo.getGenerateTime(),
        })
    }

    pub fn backUpRepo(&mut self, repoId: i64) -> apiResult<versionBackedUpResult> {
        let versionId = self.command.backUpRepo(repoId).map_err(apiError::from)?;
        Ok(versionBackedUpResult { repoId, versionId })
    }

    pub fn restoreVersionTo(
        &mut self,
        versionId: i64,
        targetPath: &Path,
    ) -> apiResult<versionRestoredResult> {
        self.command
            .restoreVersionTo(versionId, targetPath)
            .map_err(apiError::from)?;
        Ok(versionRestoredResult {
            versionId,
            targetPath: targetPath.to_path_buf(),
        })
    }

    pub fn removeVersion(&mut self, versionId: i64) -> apiResult<versionRemovedResult> {
        self.command
            .removeVersion(versionId)
            .map_err(apiError::from)?;
        Ok(versionRemovedResult { versionId })
    }

    pub fn removeRepo(&mut self, repoId: i64) -> apiResult<repoRemovedResult> {
        self.command.removeRepo(repoId).map_err(apiError::from)?;
        Ok(repoRemovedResult { repoId })
    }

    pub fn maintainRepoPathStatus(
        &mut self,
        repoId: i64,
    ) -> apiResult<repoPathStatusMaintainedResult> {
        let change = self
            .command
            .maintainRepoPathStatus(repoId)
            .map_err(apiError::from)?;
        Ok(repoPathStatusMaintainedResult { repoId, change })
    }

    /* ------------------------------------------------------------------ */
    /* 查询用例                                                            */
    /* ------------------------------------------------------------------ */

    pub fn listRepos(&self) -> apiResult<Vec<repoSummary>> {
        self.query.listRepos().map_err(apiError::from)
    }

    pub fn getRepo(&self, repoId: i64) -> apiResult<repoDetail> {
        self.query.getRepo(repoId).map_err(apiError::from)
    }

    pub fn listVersions(
        &self,
        repoId: i64,
        page: i32,
        size: i32,
    ) -> apiResult<page<versionSummary>> {
        self.query
            .listVersions(repoId, page, size)
            .map_err(apiError::from)
    }

    pub fn getVersion(&self, versionId: i64) -> apiResult<versionDetail> {
        self.query.getVersion(versionId).map_err(apiError::from)
    }

    pub fn getRepoStats(&self, repoId: i64) -> apiResult<repoStats> {
        self.query.getRepoStats(repoId).map_err(apiError::from)
    }

    pub fn cmpVersionDiff(
        &self,
        versionIdBefore: i64,
        versionIdAfter: i64,
    ) -> apiResult<versionDiff> {
        self.query
            .cmpVersionDiff(versionIdBefore, versionIdAfter)
            .map_err(apiError::from)
    }

    /* ------------------------------------------------------------------ */
    /* 统一执行入口：CLI 与 Shell 共用                                      */
    /* ------------------------------------------------------------------ */

    pub fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse> {
        match request {
            apiRequest::help => Ok(apiResponse::help(commandParser::usageLines())),
            apiRequest::generateRepo { targetPath } => {
                Ok(apiResponse::repoCreated(self.generateRepo(&targetPath)?))
            }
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
