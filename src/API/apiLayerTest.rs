// API 层集成测试：覆盖双入口解析、统一调度、错误码映射、文本呈现与抽象 trait。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use crate::error::error;
use crate::error::result;
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::constants::LOCK_FILE_NAME;
use crate::module::autoBackup::AutoBackupRuntime;
use crate::module::autoBackup::Infru::sqlite::schema;
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::Infru::mapper::sqliteRuntime;
use crate::module::Core::Infru::system::appPaths::{appPaths, pathProfile};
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
use super::AutoCommand;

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
            targetPath: PathBuf::from("/tmp/a"),
            intervalSecs: None,
            autoEnabled: true,
        }
    );

    let shell = commandParser::parseShellLine("repo generate \"/tmp/my data\"").unwrap();
    assert_eq!(
        shell,
        apiRequest::generateRepo {
            targetPath: PathBuf::from("/tmp/my data"),
            intervalSecs: None,
            autoEnabled: true,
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
    assert_eq!(
        commandParser::parseShellLine("repo generate /tmp/a --interval 30 --no-auto").unwrap(),
        apiRequest::generateRepo {
            targetPath: PathBuf::from("/tmp/a"),
            intervalSecs: Some(1800),
            autoEnabled: false,
        }
    );
    assert_eq!(
        commandParser::parseShellLine("auto status 3").unwrap(),
        apiRequest::autoCommand {
            command: AutoCommand::Status {
                repoId: Some(3),
                page: 1,
                size: 20,
            },
        }
    );
    assert_eq!(
        commandParser::parseShellLine("auto set-global-interval 45").unwrap(),
        apiRequest::autoCommand {
            command: AutoCommand::SetGlobalInterval { minutes: 45 },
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

    let badAuto = commandParser::parseShellLine("auto set-global-interval 19").unwrap_err();
    assert_eq!(badAuto.code, apiErrorCode::parseError);

    let badGenerate =
        commandParser::parseShellLine("repo generate /tmp/a --interval 19").unwrap_err();
    assert_eq!(badGenerate.code, apiErrorCode::parseError);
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
        autoBackupLines: vec!["自动备份基线: 成功 (版本 1)".to_string()],
    };
    let lines = apiPresenter::render(&apiResponse::repoCreated(created));
    assert!(lines[0].contains("repoId=5"));
    assert!(lines[0].contains("targetPath=/tmp/repo"));
    assert_eq!(lines[1], "自动备份基线: 成功 (版本 1)");
    let autoLines = apiPresenter::render(&apiResponse::autoCommandResult(vec![
        "自动备份已启用".to_string()
    ]));
    assert_eq!(autoLines, vec!["自动备份已启用".to_string()]);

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

    let autoHelp = service.executeShellLine("auto help").unwrap();
    assert!(matches!(autoHelp, apiResponse::help(_)));
    let autoError = service.executeShellLine("auto status").unwrap_err();
    assert_eq!(autoError.code, apiErrorCode::illegalState);

    let operations: &mut dyn apiOperations = &mut service;
    let traitHelp = operations.executeCliArgs(&args(&["help"])).unwrap();
    assert!(matches!(traitHelp, apiResponse::help(_)));
    let traitShell = operations.executeShellLine("repo list").unwrap();
    assert!(matches!(
        traitShell,
        apiResponse::reposListed(ref items) if items.is_empty()
    ));
}

#[test]
fn autoBackupRuntimeIntegratesGenerateAndAutoCommands() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("lslaNoe-api-auto-{}-{nanos}", std::process::id()));
    let paths = appPaths {
        profile: pathProfile::user,
        dataDir: root.join("data"),
        configDir: root.join("config"),
        stateDir: root.join("state"),
        cacheDir: root.join("cache"),
        runtimeDir: None,
        dbPath: root.join("data").join("lslaNoe.db"),
        configPath: root.join("config").join("config.toml"),
        logDir: root.join("logs"),
        logPath: root.join("logs").join("lslaNoe.log"),
        tempChunkRoot: root.join("cache").join("temp"),
    };
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::write(root.join("target").join("a.txt"), b"hello").unwrap();
    std::fs::create_dir_all(&paths.stateDir).unwrap();

    let runtime = sqliteRuntime::open(&paths).unwrap();
    let store = AutoBackupStore::open(&paths.dbPath).unwrap();
    schema::initialize(store.connection()).unwrap();
    let gateway = CoreGateway::new(&runtime, paths.tempChunkRoot.clone());
    let autoRuntime = AutoBackupRuntime {
        store,
        gateway,
        lockPath: paths.stateDir.join(LOCK_FILE_NAME),
    };
    let mut service = apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        runtime.chunkManager,
        paths.tempChunkRoot.clone(),
    )
    .withAutoBackupRuntime(autoRuntime);

    let target = root.join("target");
    let response = service
        .executeCliArgs(&args(&[
            "repo",
            "generate",
            target.to_str().unwrap(),
            "--interval",
            "30",
            "--no-auto",
        ]))
        .unwrap();
    let created = match &response {
        apiResponse::repoCreated(created) => created,
        other => panic!("unexpected response: {other:?}"),
    };
    assert_eq!(created.repoId, 1);
    assert!(created
        .autoBackupLines
        .iter()
        .any(|line| line.contains("自动备份基线: 成功")));
    assert!(created
        .autoBackupLines
        .iter()
        .any(|line| line.contains("开关=停用")));

    let statusLines = apiPresenter::render(&service.executeShellLine("auto status 1").unwrap());
    assert!(statusLines.iter().any(|line| line.contains("repoId=1")));
    assert!(statusLines
        .iter()
        .any(|line| line.contains("单独间隔 30 分钟")));
    assert!(statusLines.iter().any(|line| line.contains("开关: 停用")));

    let enabledLines = apiPresenter::render(&service.executeShellLine("auto enable 1").unwrap());
    assert!(enabledLines
        .iter()
        .any(|line| line.contains("自动备份已启用")));
    let disabledLines = apiPresenter::render(
        &service
            .executeCliArgs(&args(&["auto", "disable", "1"]))
            .unwrap(),
    );
    assert!(disabledLines
        .iter()
        .any(|line| line.contains("自动备份已停用")));

    let hugeMinutes = service
        .runAutoCommand(AutoCommand::SetGlobalInterval { minutes: i64::MAX })
        .unwrap_err();
    assert_eq!(hugeMinutes.code, apiErrorCode::illegalArgument);

    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute("DELETE FROM ab_schedule", []).unwrap();
    drop(conn);
    let legacyStatus = apiPresenter::render(&service.executeShellLine("auto status 1").unwrap());
    assert!(legacyStatus.iter().any(|line| line.contains("repoId=1")));
    assert!(legacyStatus.iter().any(|line| line.contains("开关: 停用")));
    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    let scheduleCount: i64 = conn
        .query_row("SELECT COUNT(*) FROM ab_schedule", [], |row| row.get(0))
        .unwrap();
    assert_eq!(scheduleCount, 0);
    let _ = std::fs::remove_dir_all(&root);
}
