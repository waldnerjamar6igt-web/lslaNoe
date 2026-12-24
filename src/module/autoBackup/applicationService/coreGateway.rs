use std::path::PathBuf;

use crate::error::result;
use crate::module::Core::applicationService::commandService::{
    backUpRepo, commandPorts, maintainRepoPathStatus,
};
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::applicationService::queryService;
use crate::module::Core::domain::repository::repo::{pathStatus, pathStatusChange};
use crate::module::Core::Infru::mapper::{sqliteChunkManager, sqliteMapper, sqliteRuntime};
use crate::module::Core::Infru::system::logging;

pub struct CoreGateway {
    pub command: commandPorts<sqliteMapper, sqliteMapper, sqliteChunkManager, repoLockManager>,
    pub queryMapper: sqliteMapper,
}

impl CoreGateway {
    pub fn new(runtime: &sqliteRuntime, tempChunkRoot: PathBuf) -> Self {
        Self {
            command: commandPorts::new(
                runtime.mapper.clone(),
                runtime.mapper.clone(),
                runtime.chunkManager.clone(),
                repoLockManager::new(),
                tempChunkRoot,
            ),
            queryMapper: runtime.mapper.clone(),
        }
    }

    pub fn backUpRepo(&mut self, repoId: i64) -> result<i64> {
        logging::withExpectedDeferral(|| backUpRepo(&mut self.command, repoId))
    }

    pub fn maintainPathStatus(&mut self, repoId: i64) -> result<pathStatusChange> {
        logging::withExpectedDeferral(|| maintainRepoPathStatus(&mut self.command, repoId))
    }

    pub fn listRepoIdsAndStatus(&self) -> result<Vec<(i64, pathStatus)>> {
        Ok(queryService::listRepos(&self.queryMapper)?
            .into_iter()
            .map(|summary| (summary.repoId, summary.pathStatus))
            .collect())
    }

    pub fn listReposBasic(&self) -> result<Vec<(i64, pathStatus, Option<PathBuf>)>> {
        Ok(queryService::listRepos(&self.queryMapper)?
            .into_iter()
            .map(|summary| (summary.repoId, summary.pathStatus, summary.targetPath))
            .collect())
    }

    pub fn getRepoPathStatus(&self, repoId: i64) -> result<Option<pathStatus>> {
        if !self.repoExists(repoId)? {
            return Ok(None);
        }
        Ok(Some(
            queryService::getRepo(&self.queryMapper, repoId)?
                .summary
                .pathStatus,
        ))
    }

    pub fn latestVersionTimeMs(&self, repoId: i64) -> result<Option<i64>> {
        if !self.repoExists(repoId)? {
            return Ok(None);
        }
        Ok(queryService::getRepo(&self.queryMapper, repoId)?
            .latestVersionTime
            .map(|instant| instant.timestamp_millis()))
    }

    fn repoExists(&self, repoId: i64) -> result<bool> {
        Ok(queryService::listRepos(&self.queryMapper)?
            .iter()
            .any(|summary| summary.repoId == repoId))
    }
}
