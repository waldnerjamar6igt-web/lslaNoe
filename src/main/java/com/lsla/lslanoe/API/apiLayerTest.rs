// API 层集成测试：覆盖双入口解析、统一调度、错误码映射、文本呈现与抽象 trait。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use crate::error::error;
use crate::error::result;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::mapper::autoBackupView;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::Infru::system::time::epoch;

use super::apiError;
use super::apiErrorCode;
use super::apiOperations;
use super::apiPresenter;
use super::apiRequest;
use super::apiResponse;
use super::apiService;
use super::commandParser;
use super::pathStatus;
use super::repoCreatedResult;

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

#[derive(Clone, Default)]
struct fakeCommandMapper {
    removedRepos: Arc<Mutex<Vec<i64>>>,
}

impl commandMapper for fakeCommandMapper {
    fn generateRepo(&mut self) -> result<repo> {
        Err(error::illegalStateOf("模拟 generateRepo 失败"))
    }

    fn getRepoForCleanChunk(&mut self, _repoId: i64) -> result<repo> {
        Err(error::illegalArgumentOf("模拟仓库缺失"))
    }

    fn save(&mut self, _repo: &repo) -> result<()> {
        Ok(())
    }

    fn generateVersion(&mut self, _repoId: i64) -> result<version> {
        Err(error::illegalStateOf("模拟 generateVersion 失败"))
    }

    fn getVersionForRestore(&mut self, _versionId: i64) -> result<version> {
        Err(error::illegalArgumentOf("模拟版本缺失"))
    }

    fn finishGenerateVersion(&mut self, _version: &version) -> result<()> {
        Ok(())
    }

    fn removeVersion(&mut self, _versionId: i64) -> result<i64> {
        Ok(1)
    }

    fn removeRepo(&mut self, repoId: i64) -> result<()> {
        if let Ok(mut list) = self.removedRepos.lock() {
            list.push(repoId);
        }
        Ok(())
    }

    fn saveForCleanHeadLessChunk(&mut self, _repo: &mut repo) -> result<()> {
        Ok(())
    }

    fn beginTransaction(&mut self) -> result<()> {
        Ok(())
    }

    fn commitTransaction(&mut self) -> result<()> {
        Ok(())
    }

    fn rollbackTransaction(&mut self) -> result<()> {
        Ok(())
    }

    fn getRepoForMaintainPath(&mut self, _repoId: i64) -> result<repo> {
        Err(error::illegalArgumentOf("模拟仓库缺失"))
    }

    fn getRepoForMaintainPathStatus(&mut self, _repoId: i64) -> result<repo> {
        Err(error::illegalArgumentOf("模拟仓库缺失"))
    }

    fn saveForMaintPthSts(&mut self, _repo: &repo) -> result<()> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct fakeQueryMapper;

impl queryMapper for fakeQueryMapper {
    fn listRepos(&self) -> result<Vec<repo>> {
        Ok(Vec::new())
    }

    fn getRepo(&self, _repoId: i64) -> result<Option<repo>> {
        Ok(None)
    }

    fn listVersionIds(&self, _repoId: i64) -> result<Vec<i64>> {
        Ok(Vec::new())
    }

    fn getVersionIdentity(&self, _versionId: i64) -> result<Option<version>> {
        Ok(None)
    }

    fn getVersionMetaInfo(&self, _versionId: i64) -> result<Option<version>> {
        Ok(None)
    }

    fn requireFromSameRepo(&self, _versionId1: i64, _versionId2: i64) -> result<()> {
        Ok(())
    }

    fn getVersionVoForDiff(&self, _versionId: i64) -> result<versionVO> {
        Err(error::illegalArgumentOf("模拟快照缺失"))
    }

    fn getAutoBackup(&self, _repoId: i64) -> result<Option<autoBackupView>> {
        Ok(None)
    }

    fn getRepoIdForVersion(&self, _versionId: i64) -> result<i64> {
        Ok(1)
    }
}

#[derive(Clone, Default)]
struct fakeChunkManager {
    removedRepos: Arc<Mutex<Vec<i64>>>,
}

impl chunkManager for fakeChunkManager {
    fn writeChunk(&self, _repoId: i64, _chunkHash: &str, _content: &[u8]) -> result<()> {
        Ok(())
    }

    fn readChunk(&self, _repoId: i64, _chunkHash: &str) -> result<Vec<u8>> {
        Err(error::illegalArgumentOf("模拟 chunk 缺失"))
    }

    fn insertChunk(&self, _repoId: i64, _tempChunkFolderPath: &std::path::Path) -> result<()> {
        Ok(())
    }

    fn saveForCleanHeadLessChunk(&self, _repo: &repo) -> result<()> {
        Ok(())
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        if let Ok(mut list) = self.removedRepos.lock() {
            list.push(repoId);
        }
        Ok(())
    }

    fn listHashesFor(&self, _repoId: i64) -> result<HashSet<String>> {
        Ok(HashSet::new())
    }

    fn bytesOfRepo(&self, _repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        Ok(HashMap::new())
    }
}

#[test]
fn cliAndShellParseToSameRequest() {
    let cli = commandParser::parseCliArgs(&args(&["repo", "generate", "/tmp/a"])).unwrap();
    assert_eq!(
        cli,
        apiRequest::generateRepo {
            targetPath: PathBuf::from("/tmp/a")
        }
    );

    let shell = commandParser::parseShellLine("repo generate \"/tmp/my data\"").unwrap();
    assert_eq!(
        shell,
        apiRequest::generateRepo {
            targetPath: PathBuf::from("/tmp/my data")
        }
    );

    let singleQuote = commandParser::parseShellLine("repo generate '/tmp/my data'").unwrap();
    assert_eq!(singleQuote, shell);

    let escaped = commandParser::parseShellLine("repo generate /tmp/my\\ data").unwrap();
    assert_eq!(escaped, shell);

    let versionsDefault = commandParser::parseShellLine("repo versions 3").unwrap();
    assert_eq!(
        versionsDefault,
        apiRequest::listVersions {
            repoId: 3,
            page: 1,
            size: 20
        }
    );

    let versionsPage = commandParser::parseShellLine("repo versions 3 2 50").unwrap();
    assert_eq!(
        versionsPage,
        apiRequest::listVersions {
            repoId: 3,
            page: 2,
            size: 50
        }
    );

    assert_eq!(commandParser::parseCliArgs(&[]).unwrap(), apiRequest::help);
    assert_eq!(
        commandParser::parseShellLine("   ").unwrap(),
        apiRequest::help
    );
    assert_eq!(
        commandParser::parseShellLine("repo detail 12").unwrap(),
        apiRequest::getRepo { repoId: 12 }
    );
    assert_eq!(
        commandParser::parseShellLine("version diff 4 9").unwrap(),
        apiRequest::cmpVersionDiff {
            versionIdBefore: 4,
            versionIdAfter: 9
        }
    );
}

#[test]
fn parserRejectsInvalidCommandsWithParseError() {
    let unknown = commandParser::parseShellLine("repo nope").unwrap_err();
    assert_eq!(unknown.code, apiErrorCode::parseError);

    let missing = commandParser::parseShellLine("repo removeVersion").unwrap_err();
    assert_eq!(missing.code, apiErrorCode::parseError);

    let badId = commandParser::parseShellLine("repo backUp abc").unwrap_err();
    assert_eq!(badId.code, apiErrorCode::parseError);

    let unclosed = commandParser::parseShellLine("repo generate \"unclosed").unwrap_err();
    assert_eq!(unclosed.code, apiErrorCode::parseError);

    let trailingEscape = commandParser::parseShellLine("repo generate /tmp/a\\").unwrap_err();
    assert_eq!(trailingEscape.code, apiErrorCode::parseError);

    let badHelp = commandParser::parseCliArgs(&args(&["help", "extra"])).unwrap_err();
    assert_eq!(badHelp.code, apiErrorCode::parseError);
}

#[test]
fn presenterRendersResponsesAndErrors() {
    let help = apiPresenter::render(&apiResponse::help(commandParser::usageLines()));
    assert!(help.iter().any(|line| line.contains("repo generate")));

    let created = repoCreatedResult {
        repoId: 5,
        targetPath: Some(PathBuf::from("/tmp/repo")),
        pathStatus: pathStatus::reachable,
        generateTime: epoch(),
    };
    let lines = apiPresenter::render(&apiResponse::repoCreated(created));
    assert!(lines[0].contains("repoId=5"));
    assert!(lines[0].contains("targetPath=/tmp/repo"));

    let emptyRepos = apiPresenter::render(&apiResponse::reposListed(Vec::new()));
    assert!(emptyRepos
        .iter()
        .any(|line| line.contains("还没有任何仓库")));

    let error = apiError::parseOf("坏指令");
    let rendered = apiPresenter::renderResult(&Err(error));
    assert!(rendered[0].contains("parseError"));
    assert!(rendered[0].contains("坏指令"));
}

#[test]
fn serviceDispatchesBothEntrypointsAndMapsErrors() {
    let command = fakeCommandMapper::default();
    let removedRepos = command.removedRepos.clone();
    let chunk = fakeChunkManager::default();
    let chunkRemoved = chunk.removedRepos.clone();
    let tempChunkRoot =
        std::env::temp_dir().join(format!("lslaNoe-api-test-{}", std::process::id()));
    let mut service = apiService::withRepoLock(command, fakeQueryMapper, chunk, tempChunkRoot);

    let listResponse = service.executeShellLine("repo list").unwrap();
    assert!(matches!(
        listResponse,
        apiResponse::reposListed(ref items) if items.is_empty()
    ));

    let helpResponse = service.executeShellLine("help").unwrap();
    assert!(matches!(helpResponse, apiResponse::help(_)));

    let removeResponse = service
        .executeCliArgs(&args(&["repo", "remove", "7"]))
        .unwrap();
    assert!(matches!(
        removeResponse,
        apiResponse::repoRemoved(ref removed) if removed.repoId == 7
    ));
    assert_eq!(*removedRepos.lock().unwrap(), vec![7]);
    assert_eq!(*chunkRemoved.lock().unwrap(), vec![7]);

    let detailError = service.executeShellLine("repo detail 99").unwrap_err();
    assert_eq!(detailError.code, apiErrorCode::illegalArgument);
    assert!(detailError.message.contains("没有这个仓库"));

    let generateError = service
        .executeShellLine("repo generate /tmp/x")
        .unwrap_err();
    assert_eq!(generateError.code, apiErrorCode::illegalState);
    assert!(generateError.message.contains("模拟 generateRepo 失败"));

    let restoreError = service
        .executeShellLine("repo restore 5 /tmp/out")
        .unwrap_err();
    assert_eq!(restoreError.code, apiErrorCode::illegalArgument);
    assert!(restoreError.message.contains("模拟版本缺失"));

    let operations: &mut dyn apiOperations = &mut service;
    let traitHelp = operations.executeCliArgs(&args(&["help"])).unwrap();
    assert!(matches!(traitHelp, apiResponse::help(_)));
    let traitShell = operations.executeShellLine("repo list").unwrap();
    assert!(matches!(
        traitShell,
        apiResponse::reposListed(ref items) if items.is_empty()
    ));
}
