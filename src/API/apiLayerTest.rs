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
use crate::module::Core::applicationService::queryService::formatRepoVerify;
use crate::module::Core::applicationService::queryService::formatVersionVerify;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::Infru::hash::chunkHashes;
use crate::module::Core::Infru::mapper::sqliteChunkManager;
use crate::module::Core::Infru::mapper::sqliteMapper;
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
use super::chunkIssueKind;
use super::chunkIssueVO;
use super::chunkUsageVO;
use super::commandParser;
use super::damagedFileSummary;
use super::damagedVersionSummary;
use super::pathStatus;
use super::repoCreatedResult;
use super::repoLockManager;
use super::repoVerifyReport;
use super::versionVerifyReport;
use super::AutoCommand;

fn args(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn assertCleanVerifyOutput(lines: &[String]) {
    for line in lines {
        assert!(!line.contains("[]"), "输出含空数组: {line}");
        assert!(
            !line.contains("检验通过") && !line.contains("检验失败"),
            "输出含旧中文摘要: {line}"
        );
        assert!(
            !line.contains("孤儿块") && !line.contains("风险块"),
            "输出含风险段: {line}"
        );
        assert!(!line.contains("chunk="), "输出含 chunk 哈希: {line}");
        for kind in ["[missing]", "[hashMismatch]", "[unreadable]"] {
            assert!(!line.contains(kind), "输出含受损等级 {kind}: {line}");
        }
        let bytes = line.as_bytes();
        if bytes.len() >= 64 {
            for start in 0..=bytes.len() - 64 {
                assert!(
                    !bytes[start..start + 64]
                        .iter()
                        .all(|b| b.is_ascii_hexdigit()),
                    "输出含 64 位 chunk 哈希: {line}"
                );
            }
        }
    }
}

fn countRows(conn: &rusqlite::Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
        row.get(0)
    })
    .unwrap()
}

fn snapshotCounts(dbPath: &std::path::Path) -> [i64; 4] {
    let conn = rusqlite::Connection::open(dbPath).unwrap();
    let counts = [
        countRows(&conn, "versions"),
        countRows(&conn, "chunks"),
        countRows(&conn, "file_chunks"),
        countRows(&conn, "version_chunk_refs"),
    ];
    drop(conn);
    counts
}

fn snapshotChunkContents(dbPath: &std::path::Path) -> Vec<(i64, String, Vec<u8>)> {
    let conn = rusqlite::Connection::open(dbPath).unwrap();
    let mut stmt = conn
        .prepare("SELECT repo_id, chunk_hash, content FROM chunks ORDER BY repo_id, chunk_hash")
        .unwrap();
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap();
    let mut out = Vec::new();
    for row in rows {
        out.push(row.unwrap());
    }
    out
}

fn snapshotAllRows(dbPath: &std::path::Path) -> Vec<(String, Vec<Vec<Option<String>>>)> {
    let conn = rusqlite::Connection::open(dbPath).unwrap();
    let mut tableStmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap();
    let tables: Vec<String> = tableStmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    drop(tableStmt);
    tables
        .into_iter()
        .map(|table| {
            let sql = format!("SELECT * FROM \"{table}\"");
            let mut stmt = conn.prepare(&sql).unwrap();
            let columnCount = stmt.column_count();
            let rows = stmt
                .query_map([], |row| {
                    let mut values = Vec::with_capacity(columnCount);
                    for index in 0..columnCount {
                        let value = match row.get_ref(index)? {
                            rusqlite::types::ValueRef::Null => None,
                            rusqlite::types::ValueRef::Integer(v) => Some(format!("i:{v}")),
                            rusqlite::types::ValueRef::Real(v) => Some(format!("r:{v}")),
                            rusqlite::types::ValueRef::Text(v) => {
                                Some(format!("t:{}", String::from_utf8_lossy(v)))
                            }
                            rusqlite::types::ValueRef::Blob(v) => {
                                let hex: String =
                                    v.iter().map(|byte| format!("{byte:02x}")).collect();
                                Some(format!("b:{hex}"))
                            }
                        };
                        values.push(value);
                    }
                    Ok(values)
                })
                .unwrap();
            let allRows = rows.map(|row| row.unwrap()).collect();
            (table, allRows)
        })
        .collect()
}

struct unreadableChunkManager {
    inner: sqliteChunkManager,
    unreadable: Arc<Mutex<HashSet<String>>>,
}

impl chunkManager for unreadableChunkManager {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        if self.unreadable.lock().unwrap().contains(chunkHash) {
            return Err(error::io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "模拟 chunk 不可读",
            )));
        }
        self.inner.readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &std::path::Path) -> result<()> {
        self.inner.insertChunk(repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        self.inner.saveForCleanHeadLessChunk(repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        self.inner.removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        self.inner.bytesOfRepo(repoId)
    }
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
        commandParser::parseCliArgs(&args(&["repo", "verify", "12"])).unwrap(),
        apiRequest::verifyRepo { repoId: 12 }
    );
    assert_eq!(
        commandParser::parseShellLine("repo verify 12").unwrap(),
        apiRequest::verifyRepo { repoId: 12 }
    );
    assert_eq!(
        commandParser::parseCliArgs(&args(&["version", "verify", "9"])).unwrap(),
        apiRequest::verifyVersion { versionId: 9 }
    );
    assert_eq!(
        commandParser::parseShellLine("version verify 9").unwrap(),
        apiRequest::verifyVersion { versionId: 9 }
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

    for bad in [
        "repo verify",
        "repo verify 1 2",
        "repo verify abc",
        "version verify",
        "version verify 1 2",
        "version verify abc",
    ] {
        assert_eq!(
            commandParser::parseShellLine(bad).unwrap_err().code,
            apiErrorCode::parseError
        );
    }
    for bad in [
        args(&["repo", "verify"]),
        args(&["repo", "verify", "1", "2"]),
        args(&["repo", "verify", "abc"]),
        args(&["version", "verify"]),
        args(&["version", "verify", "1", "2"]),
        args(&["version", "verify", "abc"]),
    ] {
        assert_eq!(
            commandParser::parseCliArgs(&bad).unwrap_err().code,
            apiErrorCode::parseError
        );
    }
}

#[test]
fn presenterRendersResponsesAndErrors() {
    let help = apiPresenter::render(&apiResponse::help(commandParser::usageLines()));
    assert!(help.iter().any(|line| line.contains("repo generate")));
    assert!(help
        .iter()
        .any(|line| line.contains("repo verify <repoId>")));
    assert!(help
        .iter()
        .any(|line| line.contains("version verify <versionId>")));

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

    let unreadable = versionVerifyReport {
        versionId: 3,
        repoId: 1,
        checkedAt: epoch(),
        referencedChunkCount: 1,
        healthy: false,
        issues: vec![chunkIssueVO {
            chunkHash: "bad-hash".to_string(),
            kind: chunkIssueKind::unreadable,
            detail: Some("读取失败".to_string()),
            affected: vec![chunkUsageVO {
                versionId: 3,
                relativePath: PathBuf::from("a.txt"),
                chunkHash: "bad-hash".to_string(),
            }],
        }],
        damagedFiles: vec![damagedFileSummary {
            relativePath: PathBuf::from("a.txt"),
            fileChunks: 1,
            damagedChunks: 1,
        }],
    };
    let unreadableLines = apiPresenter::render(&apiResponse::versionVerified(unreadable));
    assert_eq!(
        unreadableLines,
        vec![
            "{",
            "  versionId: 3  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 1  damagedChunks: 1",
            "  files: {",
            "    file: a.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&unreadableLines);

    let repoDamaged = repoVerifyReport {
        repoId: 1,
        checkedAt: epoch(),
        checkedVersionCount: 3,
        referencedChunkCount: 4096,
        storedChunkCount: 4096,
        healthy: false,
        damagedVersions: vec![1],
        issues: vec![
            chunkIssueVO {
                chunkHash: "bad-hash-1".to_string(),
                kind: chunkIssueKind::unreadable,
                detail: Some("读取失败".to_string()),
                affected: vec![chunkUsageVO {
                    versionId: 1,
                    relativePath: PathBuf::from("programs/qdrant/storage/aliases/data.json"),
                    chunkHash: "bad-hash-1".to_string(),
                }],
            },
            chunkIssueVO {
                chunkHash: "bad-hash-2".to_string(),
                kind: chunkIssueKind::unreadable,
                detail: Some("读取失败".to_string()),
                affected: vec![chunkUsageVO {
                    versionId: 1,
                    relativePath: PathBuf::from("programs/hound-venv/.gitignore"),
                    chunkHash: "bad-hash-2".to_string(),
                }],
            },
        ],
        orphanChunks: Vec::new(),
        unprotectedChunks: Vec::new(),
        damagedVersionSummaries: vec![damagedVersionSummary {
            versionId: 1,
            versionChunks: 1200,
            damagedChunks: 2,
            files: vec![
                damagedFileSummary {
                    relativePath: PathBuf::from("programs/qdrant/storage/aliases/data.json"),
                    fileChunks: 1,
                    damagedChunks: 1,
                },
                damagedFileSummary {
                    relativePath: PathBuf::from("programs/hound-venv/.gitignore"),
                    fileChunks: 1,
                    damagedChunks: 1,
                },
            ],
        }],
    };
    let repoDamagedLines = apiPresenter::render(&apiResponse::repoVerified(repoDamaged));
    assert_eq!(
        repoDamagedLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: damaged",
            "  versions: 3  damagedVersions: 1",
            "  repoChunks: 4096  damagedChunks: 2",
            "  versions: {",
            "    versionId: 1  versionChunks: 1200  damagedChunks: 2",
            "    files: {",
            "      file: programs/qdrant/storage/aliases/data.json  fileChunks: 1  damagedChunks: 1",
            "      file: programs/hound-venv/.gitignore  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&repoDamagedLines);

    let healthyVersion = versionVerifyReport {
        versionId: 1,
        repoId: 1,
        checkedAt: epoch(),
        referencedChunkCount: 1200,
        healthy: true,
        issues: Vec::new(),
        damagedFiles: Vec::new(),
    };
    let healthyVersionLines =
        apiPresenter::render(&apiResponse::versionVerified(healthyVersion.clone()));
    assert_eq!(healthyVersionLines, formatVersionVerify(&healthyVersion));
    assert_eq!(
        healthyVersionLines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: healthy",
            "  versionChunks: 1200  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&healthyVersionLines);

    let healthyRepo = repoVerifyReport {
        repoId: 1,
        checkedAt: epoch(),
        checkedVersionCount: 3,
        referencedChunkCount: 4096,
        storedChunkCount: 4096,
        healthy: true,
        damagedVersions: Vec::new(),
        issues: Vec::new(),
        orphanChunks: Vec::new(),
        unprotectedChunks: Vec::new(),
        damagedVersionSummaries: Vec::new(),
    };
    let healthyRepoLines = apiPresenter::render(&apiResponse::repoVerified(healthyRepo.clone()));
    assert_eq!(healthyRepoLines, formatRepoVerify(&healthyRepo));
    assert_eq!(
        healthyRepoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: healthy",
            "  versions: 3  damagedVersions: 0",
            "  repoChunks: 4096  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&healthyRepoLines);

    let rootPath = PathBuf::new();
    let rootVersion = versionVerifyReport {
        versionId: 1,
        repoId: 1,
        checkedAt: epoch(),
        referencedChunkCount: 1,
        healthy: false,
        issues: vec![chunkIssueVO {
            chunkHash: "bad-hash".to_string(),
            kind: chunkIssueKind::missing,
            detail: None,
            affected: vec![chunkUsageVO {
                versionId: 1,
                relativePath: rootPath.clone(),
                chunkHash: "bad-hash".to_string(),
            }],
        }],
        damagedFiles: vec![damagedFileSummary {
            relativePath: rootPath,
            fileChunks: 1,
            damagedChunks: 1,
        }],
    };
    let rootVersionLines = apiPresenter::render(&apiResponse::versionVerified(rootVersion.clone()));
    assert_eq!(rootVersionLines, formatVersionVerify(&rootVersion));
    assert_eq!(
        rootVersionLines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 1  damagedChunks: 1",
            "  files: {",
            "    file: (根)  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&rootVersionLines);

    let rootRepo = repoVerifyReport {
        repoId: 1,
        checkedAt: epoch(),
        checkedVersionCount: 1,
        referencedChunkCount: 1,
        storedChunkCount: 1,
        healthy: false,
        damagedVersions: vec![1],
        issues: rootVersion.issues.clone(),
        orphanChunks: Vec::new(),
        unprotectedChunks: Vec::new(),
        damagedVersionSummaries: vec![damagedVersionSummary {
            versionId: 1,
            versionChunks: 1,
            damagedChunks: 1,
            files: rootVersion.damagedFiles.clone(),
        }],
    };
    let rootRepoLines = apiPresenter::render(&apiResponse::repoVerified(rootRepo.clone()));
    assert_eq!(rootRepoLines, formatRepoVerify(&rootRepo));
    assert_eq!(
        rootRepoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: damaged",
            "  versions: 1  damagedVersions: 1",
            "  repoChunks: 1  damagedChunks: 1",
            "  versions: {",
            "    versionId: 1  versionChunks: 1  damagedChunks: 1",
            "    files: {",
            "      file: (根)  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&rootRepoLines);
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
fn verifyErrorContractAndHelpAcrossEntrypoints() {
    let tempChunkRoot =
        std::env::temp_dir().join(format!("lslaNoe-api-verify-err-{}", std::process::id()));
    let mut service = apiService::withRepoLock(
        fakeCommandMapper::default(),
        fakeQueryMapper,
        fakeChunkManager::default(),
        tempChunkRoot,
    );

    for response in [
        service.executeCliArgs(&args(&["--help"])).unwrap(),
        service.executeShellLine("help").unwrap(),
        service.execute(apiRequest::help).unwrap(),
    ] {
        let lines = apiPresenter::render(&response);
        assert!(lines
            .iter()
            .any(|line| line.contains("repo verify <repoId>")));
        assert!(lines
            .iter()
            .any(|line| line.contains("version verify <versionId>")));
    }

    for (command, expectedMessage) in [
        ("repo verify", "repo verify <repoId>"),
        ("repo verify 1 2", "参数个数不正确"),
        ("repo verify abc", "repoId 不是合法整数 : abc"),
        ("version verify", "version verify <versionId>"),
        ("version verify 1 2", "参数个数不正确"),
        ("version verify abc", "versionId 不是合法整数 : abc"),
    ] {
        let parts: Vec<&str> = command.split_whitespace().collect();
        let shellErr = service.executeShellLine(command).unwrap_err();
        let cliErr = service.executeCliArgs(&args(&parts)).unwrap_err();
        assert_eq!(shellErr, cliErr);
        assert_eq!(shellErr.code, apiErrorCode::parseError);
        assert!(shellErr.message.contains(expectedMessage));
        assert!(apiPresenter::renderError(&shellErr)[0].contains("parseError"));
    }

    for id in [0, -1, 999_999] {
        let idText = id.to_string();
        let repoTyped = service.verifyRepo(id).unwrap_err();
        assert_eq!(
            service
                .executeCliArgs(&args(&["repo", "verify", &idText]))
                .unwrap_err(),
            repoTyped
        );
        assert_eq!(
            service
                .executeShellLine(&format!("repo verify {id}"))
                .unwrap_err(),
            repoTyped
        );
        assert_eq!(repoTyped.code, apiErrorCode::illegalArgument);
        assert!(repoTyped.message.contains(&format!("没有这个仓库 : {id}")));

        let versionTyped = service.verifyVersion(id).unwrap_err();
        assert_eq!(
            service
                .executeCliArgs(&args(&["version", "verify", &idText]))
                .unwrap_err(),
            versionTyped
        );
        assert_eq!(
            service
                .executeShellLine(&format!("version verify {id}"))
                .unwrap_err(),
            versionTyped
        );
        assert_eq!(versionTyped.code, apiErrorCode::illegalArgument);
        assert!(versionTyped
            .message
            .contains(&format!("没有这个版本 : {id}")));
    }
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

#[test]
fn verifyIntegratesWithSqliteRuntimeAndDetectsTamperedChunks() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("lslaNoe-api-verify-{}-{nanos}", std::process::id()));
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
    let target = root.join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("shared.txt"), b"shared content").unwrap();
    std::fs::write(target.join("only_v1.txt"), b"only in v1").unwrap();

    let runtime = sqliteRuntime::open(&paths).unwrap();
    let mut service = apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        runtime.chunkManager,
        paths.tempChunkRoot.clone(),
    );

    let created = service
        .executeCliArgs(&args(&[
            "repo",
            "generate",
            target.to_str().unwrap(),
            "--no-auto",
        ]))
        .unwrap();
    assert!(matches!(created, apiResponse::repoCreated(ref c) if c.repoId == 1));
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 1
    ));

    std::fs::remove_file(target.join("only_v1.txt")).unwrap();
    std::fs::write(target.join("only_v2.txt"), b"only in v2").unwrap();
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 2
    ));

    std::fs::remove_file(target.join("shared.txt")).unwrap();
    std::fs::remove_file(target.join("only_v2.txt")).unwrap();
    std::fs::write(target.join("only_v3.txt"), b"only in v3").unwrap();
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 3
    ));

    let countsBefore = snapshotCounts(&paths.dbPath);

    let typedVersion = service.verifyVersion(1).unwrap();
    assert!(typedVersion.healthy);
    assert_eq!(typedVersion.referencedChunkCount, 2);
    assert!(typedVersion.issues.is_empty());
    assert!(typedVersion.damagedFiles.is_empty());

    let typedRepo = service.verifyRepo(1).unwrap();
    assert!(typedRepo.healthy);
    assert_eq!(typedRepo.checkedVersionCount, 3);
    assert_eq!(typedRepo.referencedChunkCount, 4);
    assert_eq!(typedRepo.storedChunkCount, 4);
    assert!(typedRepo.damagedVersions.is_empty());
    assert!(typedRepo.damagedVersionSummaries.is_empty());

    let versionResponse = service.executeShellLine("version verify 1").unwrap();
    let versionLines = apiPresenter::render(&versionResponse);
    match versionResponse {
        apiResponse::versionVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.versionId, 1);
            assert_eq!(report.referencedChunkCount, 2);
            assert!(report.damagedFiles.is_empty());
            assert_eq!(versionLines, formatVersionVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        versionLines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: healthy",
            "  versionChunks: 2  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&versionLines);

    let repoResponse = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let repoLines = apiPresenter::render(&repoResponse);
    match repoResponse {
        apiResponse::repoVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.checkedVersionCount, 3);
            assert_eq!(report.referencedChunkCount, 4);
            assert_eq!(report.storedChunkCount, 4);
            assert!(report.damagedVersionSummaries.is_empty());
            assert_eq!(repoLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        repoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: healthy",
            "  versions: 3  damagedVersions: 0",
            "  repoChunks: 4  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&repoLines);

    let sharedHash = chunkHashes::sha256(b"shared content");
    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = 1 AND chunk_hash = ?2",
        rusqlite::params![b"tampered content".as_slice(), sharedHash],
    )
    .unwrap();
    drop(conn);
    let chunksAfterTamper = snapshotChunkContents(&paths.dbPath);

    let expectedUsage = |versionId: i64| chunkUsageVO {
        versionId,
        relativePath: PathBuf::from("shared.txt"),
        chunkHash: sharedHash.clone(),
    };

    let expectedDamagedFiles = vec![damagedFileSummary {
        relativePath: PathBuf::from("shared.txt"),
        fileChunks: 1,
        damagedChunks: 1,
    }];

    let tamperedV1 = service.executeShellLine("version verify 1").unwrap();
    let v1Lines = apiPresenter::render(&tamperedV1);
    match tamperedV1 {
        apiResponse::versionVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.issues.len(), 1);
            assert_eq!(report.issues[0].kind, chunkIssueKind::hashMismatch);
            assert_eq!(report.issues[0].affected, vec![expectedUsage(1)]);
            assert_eq!(report.damagedFiles, expectedDamagedFiles);
            assert_eq!(v1Lines, formatVersionVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        v1Lines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 2  damagedChunks: 1",
            "  files: {",
            "    file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&v1Lines);

    let tamperedV2 = service.executeShellLine("version verify 2").unwrap();
    match tamperedV2 {
        apiResponse::versionVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.issues[0].kind, chunkIssueKind::hashMismatch);
            assert_eq!(report.issues[0].affected, vec![expectedUsage(2)]);
            assert_eq!(report.damagedFiles, expectedDamagedFiles);
        }
        other => panic!("unexpected response: {other:?}"),
    }
    let healthyV3 = service.verifyVersion(3).unwrap();
    assert!(healthyV3.healthy);
    assert!(healthyV3.damagedFiles.is_empty());

    let damagedRepo = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let repoFailLines = apiPresenter::render(&damagedRepo);
    match damagedRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.damagedVersions, vec![1, 2]);
            assert_eq!(report.issues.len(), 1);
            assert_eq!(report.issues[0].kind, chunkIssueKind::hashMismatch);
            assert_eq!(
                report.issues[0].affected,
                vec![expectedUsage(1), expectedUsage(2)]
            );
            assert_eq!(
                report.damagedVersionSummaries,
                vec![
                    damagedVersionSummary {
                        versionId: 1,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: expectedDamagedFiles.clone(),
                    },
                    damagedVersionSummary {
                        versionId: 2,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: expectedDamagedFiles.clone(),
                    },
                ]
            );
            assert_eq!(repoFailLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        repoFailLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: damaged",
            "  versions: 3  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 1",
            "  versions: {",
            "    versionId: 1  versionChunks: 2  damagedChunks: 1",
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "    versionId: 2  versionChunks: 2  damagedChunks: 1",
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&repoFailLines);

    let missingVersion = service.verifyVersion(999_999).unwrap_err();
    assert_eq!(missingVersion.code, apiErrorCode::illegalArgument);
    assert!(missingVersion.message.contains("没有这个版本"));
    let missingRepo = service.executeShellLine("repo verify 999999").unwrap_err();
    assert_eq!(missingRepo.code, apiErrorCode::illegalArgument);
    assert!(missingRepo.message.contains("没有这个仓库"));

    assert_eq!(snapshotCounts(&paths.dbPath), countsBefore);
    assert_eq!(snapshotChunkContents(&paths.dbPath), chunksAfterTamper);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn verifyRiskReportsAndMultiRepoIsolationAreReadOnly() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "lslaNoe-api-verify-risk-{}-{nanos}",
        std::process::id()
    ));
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
    let target1 = root.join("target1");
    let target2 = root.join("target2");
    std::fs::create_dir_all(&target1).unwrap();
    std::fs::create_dir_all(&target2).unwrap();
    std::fs::write(target1.join("shared.txt"), b"shared content").unwrap();
    std::fs::write(target1.join("only_v1.txt"), b"only in v1").unwrap();
    std::fs::write(target2.join("repo2.txt"), b"repo2 content").unwrap();

    let runtime = sqliteRuntime::open(&paths).unwrap();
    let mut service = apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        runtime.chunkManager,
        paths.tempChunkRoot.clone(),
    );
    let generate = |service: &mut apiService<
        sqliteMapper,
        sqliteMapper,
        sqliteChunkManager,
        repoLockManager,
    >,
                    target: &std::path::Path| {
        let response = service
            .executeCliArgs(&args(&[
                "repo",
                "generate",
                target.to_str().unwrap(),
                "--no-auto",
            ]))
            .unwrap();
        match response {
            apiResponse::repoCreated(created) => created.repoId,
            other => panic!("unexpected response: {other:?}"),
        }
    };
    assert_eq!(generate(&mut service, &target1), 1);
    assert_eq!(generate(&mut service, &target2), 2);

    let backUp = |service: &mut apiService<
        sqliteMapper,
        sqliteMapper,
        sqliteChunkManager,
        repoLockManager,
    >,
                  repoId: &str| {
        let response = service
            .executeShellLine(&format!("repo backUp {repoId}"))
            .unwrap();
        match response {
            apiResponse::versionBackedUp(backedUp) => backedUp.versionId,
            other => panic!("unexpected response: {other:?}"),
        }
    };
    let v1 = backUp(&mut service, "1");
    std::fs::remove_file(target1.join("only_v1.txt")).unwrap();
    std::fs::write(target1.join("only_v2.txt"), b"only in v2").unwrap();
    let v2 = backUp(&mut service, "1");
    std::fs::remove_file(target1.join("shared.txt")).unwrap();
    std::fs::remove_file(target1.join("only_v2.txt")).unwrap();
    std::fs::write(target1.join("independent.txt"), b"independent content").unwrap();
    let v3 = backUp(&mut service, "1");
    let v4 = backUp(&mut service, "2");
    assert_eq!((v1, v2, v3, v4), (1, 2, 3, 4));

    let sharedHash = chunkHashes::sha256(b"shared content");
    let orphanContent = b"orphan chunk content";
    let orphanHash = chunkHashes::sha256(orphanContent);
    let insertChunk = |hash: &str, content: &[u8]| {
        let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
        conn.execute(
            "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (1, ?1, ?2, ?3)",
            rusqlite::params![hash, content, content.len() as i64],
        )
        .unwrap();
    };
    let deleteChunk = |hash: &str| {
        let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
        conn.execute(
            "DELETE FROM chunks WHERE repo_id = 1 AND chunk_hash = ?1",
            rusqlite::params![hash],
        )
        .unwrap();
    };
    let deleteLedger = |versionId: i64, hash: &str| {
        let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
        conn.execute(
            "DELETE FROM version_chunk_refs WHERE version_id = ?1 AND chunk_hash = ?2",
            rusqlite::params![versionId, hash],
        )
        .unwrap();
    };
    let restoreLedger = |versionId: i64, hash: &str| {
        let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
        conn.execute(
            "INSERT INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
            rusqlite::params![versionId, hash],
        )
        .unwrap();
    };

    let healthyReadOnly = (
        snapshotCounts(&paths.dbPath),
        snapshotChunkContents(&paths.dbPath),
    );
    let healthyRepo = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let healthyLines = apiPresenter::render(&healthyRepo);
    let expectedHealthyRepoLines = vec![
        "{".to_string(),
        "  repoId: 1".to_string(),
        "  checked".to_string(),
        "  status: healthy".to_string(),
        "  versions: 3  damagedVersions: 0".to_string(),
        "  repoChunks: 4  damagedChunks: 0".to_string(),
        "  versions: {}".to_string(),
        "}".to_string(),
    ];
    match &healthyRepo {
        apiResponse::repoVerified(report) => {
            assert!(report.healthy);
            assert_eq!(report.checkedVersionCount, 3);
            assert!(report.damagedVersionSummaries.is_empty());
            assert_eq!(apiPresenter::render(&healthyRepo), formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(healthyLines, expectedHealthyRepoLines);
    assertCleanVerifyOutput(&healthyLines);

    match service.execute(apiRequest::verifyRepo { repoId: 2 }) {
        Ok(apiResponse::repoVerified(report)) => assert!(report.healthy),
        other => panic!("unexpected response: {other:?}"),
    }
    match service.execute(apiRequest::verifyVersion { versionId: v1 }) {
        Ok(apiResponse::versionVerified(report)) => assert!(report.healthy),
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        (
            snapshotCounts(&paths.dbPath),
            snapshotChunkContents(&paths.dbPath)
        ),
        healthyReadOnly
    );

    insertChunk(&orphanHash, orphanContent);
    let orphanReadOnly = (
        snapshotCounts(&paths.dbPath),
        snapshotChunkContents(&paths.dbPath),
    );
    let orphanResponse = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let orphanLines = apiPresenter::render(&orphanResponse);
    match &orphanResponse {
        apiResponse::repoVerified(report) => {
            assert!(report.healthy);
            assert!(report.issues.is_empty());
            assert_eq!(report.orphanChunks, vec![orphanHash.clone()]);
            assert!(report.unprotectedChunks.is_empty());
            assert_eq!(
                apiPresenter::render(&orphanResponse),
                formatRepoVerify(report)
            );
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(orphanLines, expectedHealthyRepoLines);
    assertCleanVerifyOutput(&orphanLines);

    let otherRepo = service.executeShellLine("repo verify 2").unwrap();
    match otherRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.checkedVersionCount, 1);
            assert!(report.orphanChunks.is_empty());
            assert!(report.unprotectedChunks.is_empty());
        }
        other => panic!("unexpected response: {other:?}"),
    }

    assert_eq!(
        (
            snapshotCounts(&paths.dbPath),
            snapshotChunkContents(&paths.dbPath)
        ),
        orphanReadOnly
    );

    deleteChunk(&orphanHash);
    deleteLedger(v1, &sharedHash);
    deleteLedger(v2, &sharedHash);
    let unprotectedReadOnly = (
        snapshotCounts(&paths.dbPath),
        snapshotChunkContents(&paths.dbPath),
    );
    let unprotectedResponse = service.executeShellLine("repo verify 1").unwrap();
    let unprotectedLines = apiPresenter::render(&unprotectedResponse);
    match &unprotectedResponse {
        apiResponse::repoVerified(report) => {
            assert!(report.healthy);
            assert!(report.issues.is_empty());
            assert!(report.orphanChunks.is_empty());
            assert_eq!(report.unprotectedChunks, vec![sharedHash.clone()]);
            assert_eq!(
                apiPresenter::render(&unprotectedResponse),
                formatRepoVerify(report)
            );
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(unprotectedLines, expectedHealthyRepoLines);
    assertCleanVerifyOutput(&unprotectedLines);
    assert!(service.verifyRepo(2).unwrap().healthy);
    assert_eq!(
        (
            snapshotCounts(&paths.dbPath),
            snapshotChunkContents(&paths.dbPath)
        ),
        unprotectedReadOnly
    );

    insertChunk(&orphanHash, orphanContent);
    deleteChunk(&sharedHash);
    let mixedReadOnly = (
        snapshotCounts(&paths.dbPath),
        snapshotChunkContents(&paths.dbPath),
    );
    let mixedResponse = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let mixedLines = apiPresenter::render(&mixedResponse);
    let expectedDamagedFiles = vec![damagedFileSummary {
        relativePath: PathBuf::from("shared.txt"),
        fileChunks: 1,
        damagedChunks: 1,
    }];
    let expectedDamagedRepoLines = vec![
        "{".to_string(),
        "  repoId: 1".to_string(),
        "  checked".to_string(),
        "  status: damaged".to_string(),
        "  versions: 3  damagedVersions: 2".to_string(),
        "  repoChunks: 4  damagedChunks: 1".to_string(),
        "  versions: {".to_string(),
        "    versionId: 1  versionChunks: 2  damagedChunks: 1".to_string(),
        "    files: {".to_string(),
        "      file: shared.txt  fileChunks: 1  damagedChunks: 1".to_string(),
        "    }".to_string(),
        "    versionId: 2  versionChunks: 2  damagedChunks: 1".to_string(),
        "    files: {".to_string(),
        "      file: shared.txt  fileChunks: 1  damagedChunks: 1".to_string(),
        "    }".to_string(),
        "  }".to_string(),
        "}".to_string(),
    ];
    match &mixedResponse {
        apiResponse::repoVerified(report) => {
            assert!(!report.healthy);
            assert_eq!(report.issues.len(), 1);
            assert_eq!(report.issues[0].kind, chunkIssueKind::missing);
            assert_eq!(report.issues[0].chunkHash, sharedHash);
            assert_eq!(report.damagedVersions, vec![v1, v2]);
            assert_eq!(report.orphanChunks, vec![orphanHash.clone()]);
            assert_eq!(report.unprotectedChunks, vec![sharedHash.clone()]);
            assert_eq!(
                report.damagedVersionSummaries,
                vec![
                    damagedVersionSummary {
                        versionId: v1,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: expectedDamagedFiles.clone(),
                    },
                    damagedVersionSummary {
                        versionId: v2,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: expectedDamagedFiles.clone(),
                    },
                ]
            );
            assert_eq!(
                apiPresenter::render(&mixedResponse),
                formatRepoVerify(report)
            );
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(mixedLines, expectedDamagedRepoLines);
    assertCleanVerifyOutput(&mixedLines);

    let affectedVersion = service.executeShellLine("version verify 1").unwrap();
    let affectedLines = apiPresenter::render(&affectedVersion);
    match &affectedVersion {
        apiResponse::versionVerified(report) => {
            assert!(!report.healthy);
            assert_eq!(report.issues.len(), 1);
            assert_eq!(report.issues[0].kind, chunkIssueKind::missing);
            assert_eq!(
                report.issues[0].affected,
                vec![chunkUsageVO {
                    versionId: v1,
                    relativePath: PathBuf::from("shared.txt"),
                    chunkHash: sharedHash.clone(),
                }]
            );
            assert_eq!(report.damagedFiles, expectedDamagedFiles);
            assert_eq!(
                apiPresenter::render(&affectedVersion),
                formatVersionVerify(report)
            );
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        affectedLines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 2  damagedChunks: 1",
            "  files: {",
            "    file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&affectedLines);
    let healthyV3 = service.verifyVersion(v3).unwrap();
    assert!(healthyV3.healthy);
    assert!(healthyV3.damagedFiles.is_empty());
    assert!(service
        .verifyRepo(2)
        .unwrap()
        .damagedVersionSummaries
        .is_empty());
    let healthyV4 = service.verifyVersion(v4).unwrap();
    assert!(healthyV4.healthy);
    assert!(healthyV4.damagedFiles.is_empty());
    assert_eq!(
        (
            snapshotCounts(&paths.dbPath),
            snapshotChunkContents(&paths.dbPath)
        ),
        mixedReadOnly
    );

    insertChunk(&sharedHash, b"shared content");
    restoreLedger(v1, &sharedHash);
    restoreLedger(v2, &sharedHash);
    deleteChunk(&orphanHash);
    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = 1 AND chunk_hash = ?2",
        rusqlite::params![b"tampered content".as_slice(), sharedHash],
    )
    .unwrap();
    drop(conn);

    let readOnlyBefore = (
        snapshotCounts(&paths.dbPath),
        snapshotChunkContents(&paths.dbPath),
    );
    let tamperedRepo = service.executeShellLine("repo verify 1").unwrap();
    let tamperedLines = apiPresenter::render(&tamperedRepo);
    match &tamperedRepo {
        apiResponse::repoVerified(report) => {
            assert!(!report.healthy);
            assert_eq!(report.damagedVersions, vec![v1, v2]);
            assert_eq!(report.issues[0].kind, chunkIssueKind::hashMismatch);
            assert!(report.orphanChunks.is_empty());
            assert!(report.unprotectedChunks.is_empty());
            assert_eq!(
                report.damagedVersionSummaries,
                vec![
                    damagedVersionSummary {
                        versionId: v1,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: expectedDamagedFiles.clone(),
                    },
                    damagedVersionSummary {
                        versionId: v2,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: expectedDamagedFiles.clone(),
                    },
                ]
            );
            assert_eq!(tamperedLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(tamperedLines, expectedDamagedRepoLines);
    assertCleanVerifyOutput(&tamperedLines);
    let isolatedRepo = service
        .executeCliArgs(&args(&["repo", "verify", "2"]))
        .unwrap();
    match isolatedRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(report.healthy);
            assert!(report.issues.is_empty());
            assert!(report.orphanChunks.is_empty());
            assert!(report.unprotectedChunks.is_empty());
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert!(!service.verifyVersion(v1).unwrap().healthy);
    assert!(service.verifyVersion(v4).unwrap().healthy);
    assert_eq!(
        (
            snapshotCounts(&paths.dbPath),
            snapshotChunkContents(&paths.dbPath)
        ),
        readOnlyBefore
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn verifyRealSqliteMultiFileDamageAndSharedChunkDedup() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "lslaNoe-api-verify-multi-{}-{nanos}",
        std::process::id()
    ));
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
    let target = root.join("target");
    std::fs::create_dir_all(target.join("nested")).unwrap();
    std::fs::write(target.join("alpha.txt"), b"alpha shared payload").unwrap();
    std::fs::write(target.join("nested/beta.txt"), b"alpha shared payload").unwrap();
    std::fs::write(target.join("gamma.txt"), b"gamma payload").unwrap();

    let runtime = sqliteRuntime::open(&paths).unwrap();
    let mut service = apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        runtime.chunkManager,
        paths.tempChunkRoot.clone(),
    );
    let created = service
        .executeCliArgs(&args(&[
            "repo",
            "generate",
            target.to_str().unwrap(),
            "--no-auto",
        ]))
        .unwrap();
    assert!(matches!(created, apiResponse::repoCreated(ref c) if c.repoId == 1));
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 1
    ));

    std::fs::remove_file(target.join("nested/beta.txt")).unwrap();
    std::fs::write(target.join("delta.txt"), b"delta payload").unwrap();
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 2
    ));

    std::fs::remove_file(target.join("alpha.txt")).unwrap();
    std::fs::remove_file(target.join("gamma.txt")).unwrap();
    std::fs::write(target.join("omega.txt"), b"omega payload").unwrap();
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 3
    ));

    let healthyRepoReport = service.verifyRepo(1).unwrap();
    assert!(healthyRepoReport.healthy);
    assert_eq!(healthyRepoReport.checkedVersionCount, 3);
    assert_eq!(healthyRepoReport.referencedChunkCount, 4);
    assert_eq!(healthyRepoReport.storedChunkCount, 4);

    let alphaHash = chunkHashes::sha256(b"alpha shared payload");
    let gammaHash = chunkHashes::sha256(b"gamma payload");
    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = 1 AND chunk_hash = ?2",
        rusqlite::params![b"tampered alpha payload".as_slice(), alphaHash],
    )
    .unwrap();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = 1 AND chunk_hash = ?1",
        rusqlite::params![gammaHash],
    )
    .unwrap();
    drop(conn);
    let readOnlyBefore = (
        snapshotCounts(&paths.dbPath),
        snapshotChunkContents(&paths.dbPath),
    );

    let v1Files = vec![
        damagedFileSummary {
            relativePath: PathBuf::from("alpha.txt"),
            fileChunks: 1,
            damagedChunks: 1,
        },
        damagedFileSummary {
            relativePath: PathBuf::from("gamma.txt"),
            fileChunks: 1,
            damagedChunks: 1,
        },
        damagedFileSummary {
            relativePath: PathBuf::from("nested/beta.txt"),
            fileChunks: 1,
            damagedChunks: 1,
        },
    ];
    let v2Files = vec![
        damagedFileSummary {
            relativePath: PathBuf::from("alpha.txt"),
            fileChunks: 1,
            damagedChunks: 1,
        },
        damagedFileSummary {
            relativePath: PathBuf::from("gamma.txt"),
            fileChunks: 1,
            damagedChunks: 1,
        },
    ];

    let v1Lines = apiPresenter::render(&service.executeShellLine("version verify 1").unwrap());
    assert_eq!(
        v1Lines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 2  damagedChunks: 2",
            "  files: {",
            "    file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "    file: gamma.txt  fileChunks: 1  damagedChunks: 1",
            "    file: nested/beta.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&v1Lines);
    let v1Report = service.verifyVersion(1).unwrap();
    assert!(!v1Report.healthy);
    assert_eq!(v1Report.referencedChunkCount, 2);
    assert_eq!(v1Report.issues.len(), 2);
    assert_eq!(v1Report.damagedFiles, v1Files);
    assert_eq!(v1Lines, formatVersionVerify(&v1Report));

    let v2Lines = apiPresenter::render(&service.executeShellLine("version verify 2").unwrap());
    assert_eq!(
        v2Lines,
        vec![
            "{",
            "  versionId: 2  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 3  damagedChunks: 2",
            "  files: {",
            "    file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "    file: gamma.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&v2Lines);
    let v2Report = service.verifyVersion(2).unwrap();
    assert!(!v2Report.healthy);
    assert_eq!(v2Report.referencedChunkCount, 3);
    assert_eq!(v2Report.damagedFiles, v2Files);
    assert_eq!(v2Lines, formatVersionVerify(&v2Report));

    let v3Response = service
        .execute(apiRequest::verifyVersion { versionId: 3 })
        .unwrap();
    let v3Lines = apiPresenter::render(&v3Response);
    match v3Response {
        apiResponse::versionVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.referencedChunkCount, 2);
            assert!(report.damagedFiles.is_empty());
            assert_eq!(v3Lines, formatVersionVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        v3Lines,
        vec![
            "{",
            "  versionId: 3  repoId: 1  checked",
            "  status: healthy",
            "  versionChunks: 2  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&v3Lines);

    let cliResponse = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let shellResponse = service.executeShellLine("repo verify 1").unwrap();
    let repoLines = apiPresenter::render(&cliResponse);
    assert_eq!(repoLines, apiPresenter::render(&shellResponse));
    assert_eq!(
        repoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: damaged",
            "  versions: 3  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 2",
            "  versions: {",
            "    versionId: 1  versionChunks: 2  damagedChunks: 2",
            "    files: {",
            "      file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "      file: gamma.txt  fileChunks: 1  damagedChunks: 1",
            "      file: nested/beta.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "    versionId: 2  versionChunks: 3  damagedChunks: 2",
            "    files: {",
            "      file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "      file: gamma.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&repoLines);
    match cliResponse {
        apiResponse::repoVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.checkedVersionCount, 3);
            assert_eq!(report.referencedChunkCount, 4);
            assert_eq!(report.damagedVersions, vec![1, 2]);
            assert_eq!(report.issues.len(), 2);
            assert_eq!(
                report.damagedVersionSummaries,
                vec![
                    damagedVersionSummary {
                        versionId: 1,
                        versionChunks: 2,
                        damagedChunks: 2,
                        files: v1Files.clone(),
                    },
                    damagedVersionSummary {
                        versionId: 2,
                        versionChunks: 3,
                        damagedChunks: 2,
                        files: v2Files,
                    },
                ]
            );
            assert_eq!(repoLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        (
            snapshotCounts(&paths.dbPath),
            snapshotChunkContents(&paths.dbPath)
        ),
        readOnlyBefore
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn verifyEmptyAndNoFileVersionsThroughApi() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "lslaNoe-api-verify-empty-{}-{nanos}",
        std::process::id()
    ));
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
    let target = root.join("target");
    std::fs::create_dir_all(&target).unwrap();

    let runtime = sqliteRuntime::open(&paths).unwrap();
    let mut service = apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        runtime.chunkManager,
        paths.tempChunkRoot.clone(),
    );
    let created = service
        .executeCliArgs(&args(&[
            "repo",
            "generate",
            target.to_str().unwrap(),
            "--no-auto",
        ]))
        .unwrap();
    assert!(matches!(created, apiResponse::repoCreated(ref c) if c.repoId == 1));
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 1
    ));

    let beforeEmptyVerify = snapshotAllRows(&paths.dbPath);
    let emptyVersion = service
        .executeCliArgs(&args(&["version", "verify", "1"]))
        .unwrap();
    let emptyVersionLines = apiPresenter::render(&emptyVersion);
    match emptyVersion {
        apiResponse::versionVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.referencedChunkCount, 0);
            assert!(report.issues.is_empty());
            assert!(report.damagedFiles.is_empty());
            assert_eq!(emptyVersionLines, formatVersionVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        emptyVersionLines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: healthy",
            "  versionChunks: 0  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&emptyVersionLines);

    let emptyRepo = service.executeShellLine("repo verify 1").unwrap();
    let emptyRepoLines = apiPresenter::render(&emptyRepo);
    match emptyRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.checkedVersionCount, 1);
            assert_eq!(report.referencedChunkCount, 0);
            assert_eq!(report.storedChunkCount, 0);
            assert_eq!(emptyRepoLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        emptyRepoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: healthy",
            "  versions: 1  damagedVersions: 0",
            "  repoChunks: 0  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&emptyRepoLines);
    assert_eq!(snapshotAllRows(&paths.dbPath), beforeEmptyVerify);

    std::fs::write(target.join("only_v2.txt"), b"only in v2").unwrap();
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 2
    ));
    let onlyV2Hash = chunkHashes::sha256(b"only in v2");
    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = 1 AND chunk_hash = ?1",
        rusqlite::params![onlyV2Hash],
    )
    .unwrap();
    drop(conn);
    let beforeDamagedVerify = snapshotAllRows(&paths.dbPath);

    let damagedRepo = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let damagedShellRepo = service.executeShellLine("repo verify 1").unwrap();
    let damagedLines = apiPresenter::render(&damagedRepo);
    assert_eq!(damagedLines, apiPresenter::render(&damagedShellRepo));
    match damagedRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.checkedVersionCount, 2);
            assert_eq!(report.damagedVersions, vec![2]);
            assert_eq!(report.issues.len(), 1);
            assert_eq!(report.damagedVersionSummaries.len(), 1);
            assert_eq!(report.damagedVersionSummaries[0].versionId, 2);
            assert_eq!(damagedLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        damagedLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: damaged",
            "  versions: 2  damagedVersions: 1",
            "  repoChunks: 1  damagedChunks: 1",
            "  versions: {",
            "    versionId: 2  versionChunks: 1  damagedChunks: 1",
            "    files: {",
            "      file: only_v2.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&damagedLines);
    let stillHealthyEmptyVersion = service.verifyVersion(1).unwrap();
    assert!(stillHealthyEmptyVersion.healthy);
    assert_eq!(stillHealthyEmptyVersion.referencedChunkCount, 0);
    assert_eq!(snapshotAllRows(&paths.dbPath), beforeDamagedVerify);

    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute(
        "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (1, ?1, ?2, ?3)",
        rusqlite::params![onlyV2Hash, b"only in v2".as_slice(), 10_i64],
    )
    .unwrap();
    drop(conn);
    let beforeRecoveredVerify = snapshotAllRows(&paths.dbPath);

    let recoveredRepo = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let recoveredLines = apiPresenter::render(&recoveredRepo);
    match recoveredRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.damagedVersions.len(), 0);
            assert_eq!(recoveredLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        recoveredLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: healthy",
            "  versions: 2  damagedVersions: 0",
            "  repoChunks: 1  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&recoveredLines);
    assert_eq!(snapshotAllRows(&paths.dbPath), beforeRecoveredVerify);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn verifyMixedDamageKindsUnreadableDedupAndMultiRepoIsolation() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "lslaNoe-api-verify-mixed-{}-{nanos}",
        std::process::id()
    ));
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
    let target1 = root.join("target1");
    let target2 = root.join("target2");
    std::fs::create_dir_all(&target1).unwrap();
    std::fs::create_dir_all(&target2).unwrap();
    std::fs::write(target1.join("alpha.txt"), b"alpha payload").unwrap();
    std::fs::write(target1.join("dup.txt"), b"alpha payload").unwrap();
    std::fs::write(target1.join("beta.txt"), b"beta payload").unwrap();
    std::fs::write(target1.join("gamma.txt"), b"gamma payload").unwrap();
    std::fs::write(target1.join("shared.txt"), b"shared payload").unwrap();
    std::fs::write(target2.join("repo2.txt"), b"repo2 payload").unwrap();

    let runtime = sqliteRuntime::open(&paths).unwrap();
    let unreadable: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let wrappedChunks = unreadableChunkManager {
        inner: runtime.chunkManager,
        unreadable: unreadable.clone(),
    };
    let mut service = apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        wrappedChunks,
        paths.tempChunkRoot.clone(),
    );
    let generate = |service: &mut apiService<
        sqliteMapper,
        sqliteMapper,
        unreadableChunkManager,
        repoLockManager,
    >,
                    target: &std::path::Path| {
        let response = service
            .executeCliArgs(&args(&[
                "repo",
                "generate",
                target.to_str().unwrap(),
                "--no-auto",
            ]))
            .unwrap();
        match response {
            apiResponse::repoCreated(created) => created.repoId,
            other => panic!("unexpected response: {other:?}"),
        }
    };
    assert_eq!(generate(&mut service, &target1), 1);
    assert_eq!(generate(&mut service, &target2), 2);
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 1
    ));

    std::fs::remove_file(target1.join("dup.txt")).unwrap();
    std::fs::remove_file(target1.join("beta.txt")).unwrap();
    std::fs::remove_file(target1.join("gamma.txt")).unwrap();
    std::fs::write(target1.join("delta.txt"), b"delta payload").unwrap();
    assert!(matches!(
        service.executeShellLine("repo backUp 1").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 2
    ));
    assert!(matches!(
        service.executeShellLine("repo backUp 2").unwrap(),
        apiResponse::versionBackedUp(ref b) if b.versionId == 3
    ));

    let alphaHash = chunkHashes::sha256(b"alpha payload");
    let betaHash = chunkHashes::sha256(b"beta payload");
    let gammaHash = chunkHashes::sha256(b"gamma payload");
    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    let alphaFileIndex: i64 = conn
        .query_row(
            "SELECT file_index FROM version_files WHERE version_id = 1 AND relative_path = 'alpha.txt'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    conn.execute(
        "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (1, ?1, 99, ?2)",
        rusqlite::params![alphaFileIndex, alphaHash],
    )
    .unwrap();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = 1 AND chunk_hash = ?2",
        rusqlite::params![b"tampered alpha payload".as_slice(), alphaHash],
    )
    .unwrap();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = 1 AND chunk_hash = ?1",
        rusqlite::params![betaHash],
    )
    .unwrap();
    drop(conn);
    unreadable.lock().unwrap().insert(gammaHash.clone());
    let beforeMixedVerify = snapshotAllRows(&paths.dbPath);

    let v1Response = service
        .executeCliArgs(&args(&["version", "verify", "1"]))
        .unwrap();
    let v1Lines = apiPresenter::render(&v1Response);
    match v1Response {
        apiResponse::versionVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.referencedChunkCount, 4);
            assert_eq!(report.issues.len(), 3);
            assert!(report
                .issues
                .iter()
                .any(|i| i.kind == chunkIssueKind::hashMismatch));
            assert!(report
                .issues
                .iter()
                .any(|i| i.kind == chunkIssueKind::missing));
            assert!(report
                .issues
                .iter()
                .any(|i| i.kind == chunkIssueKind::unreadable));
            assert_eq!(v1Lines, formatVersionVerify(report));
            let publicFiles: &[crate::API::damagedFileSummary] = &report.damagedFiles;
            assert_eq!(publicFiles.len(), 4);
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        v1Lines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 4  damagedChunks: 3",
            "  files: {",
            "    file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "    file: beta.txt  fileChunks: 1  damagedChunks: 1",
            "    file: dup.txt  fileChunks: 1  damagedChunks: 1",
            "    file: gamma.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&v1Lines);

    let v2Lines = apiPresenter::render(&service.executeShellLine("version verify 2").unwrap());
    assert_eq!(
        v2Lines,
        vec![
            "{",
            "  versionId: 2  repoId: 1  checked",
            "  status: damaged",
            "  versionChunks: 3  damagedChunks: 1",
            "  files: {",
            "    file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&v2Lines);

    let repoCli = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let repoShell = service.executeShellLine("repo verify 1").unwrap();
    let repoLines = apiPresenter::render(&repoCli);
    assert_eq!(repoLines, apiPresenter::render(&repoShell));
    match repoCli {
        apiResponse::repoVerified(ref report) => {
            assert!(!report.healthy);
            assert_eq!(report.checkedVersionCount, 2);
            assert_eq!(report.referencedChunkCount, 5);
            assert_eq!(report.damagedVersions, vec![1, 2]);
            assert_eq!(report.issues.len(), 3);
            assert_eq!(repoLines, formatRepoVerify(report));
            let publicVersions: &[crate::API::damagedVersionSummary] =
                &report.damagedVersionSummaries;
            assert_eq!(publicVersions.len(), 2);
            assert_eq!(publicVersions[0].damagedChunks, 3);
            assert_eq!(publicVersions[1].damagedChunks, 1);
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        repoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: damaged",
            "  versions: 2  damagedVersions: 2",
            "  repoChunks: 5  damagedChunks: 3",
            "  versions: {",
            "    versionId: 1  versionChunks: 4  damagedChunks: 3",
            "    files: {",
            "      file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "      file: beta.txt  fileChunks: 1  damagedChunks: 1",
            "      file: dup.txt  fileChunks: 1  damagedChunks: 1",
            "      file: gamma.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "    versionId: 2  versionChunks: 3  damagedChunks: 1",
            "    files: {",
            "      file: alpha.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanVerifyOutput(&repoLines);

    let repo2Lines = apiPresenter::render(
        &service
            .executeCliArgs(&args(&["repo", "verify", "2"]))
            .unwrap(),
    );
    assert_eq!(
        repo2Lines,
        vec![
            "{",
            "  repoId: 2",
            "  checked",
            "  status: healthy",
            "  versions: 1  damagedVersions: 0",
            "  repoChunks: 1  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&repo2Lines);
    let repo2Report: crate::API::repoVerifyReport = service.verifyRepo(2).unwrap();
    assert!(repo2Report.healthy);
    assert!(repo2Report.damagedVersionSummaries.is_empty());
    assert_eq!(snapshotAllRows(&paths.dbPath), beforeMixedVerify);

    let conn = rusqlite::Connection::open(&paths.dbPath).unwrap();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = 1 AND chunk_hash = ?2",
        rusqlite::params![b"alpha payload".as_slice(), alphaHash],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (1, ?1, ?2, ?3)",
        rusqlite::params![betaHash, b"beta payload".as_slice(), 12_i64],
    )
    .unwrap();
    drop(conn);
    unreadable.lock().unwrap().remove(&gammaHash);
    let beforeRecoveredVerify = snapshotAllRows(&paths.dbPath);

    let recoveredV1 = service.executeShellLine("version verify 1").unwrap();
    let recoveredV1Lines = apiPresenter::render(&recoveredV1);
    match recoveredV1 {
        apiResponse::versionVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.referencedChunkCount, 4);
            assert_eq!(recoveredV1Lines, formatVersionVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        recoveredV1Lines,
        vec![
            "{",
            "  versionId: 1  repoId: 1  checked",
            "  status: healthy",
            "  versionChunks: 4  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&recoveredV1Lines);

    let recoveredRepo = service
        .executeCliArgs(&args(&["repo", "verify", "1"]))
        .unwrap();
    let recoveredRepoLines = apiPresenter::render(&recoveredRepo);
    match recoveredRepo {
        apiResponse::repoVerified(ref report) => {
            assert!(report.healthy);
            assert_eq!(report.referencedChunkCount, 5);
            assert_eq!(recoveredRepoLines, formatRepoVerify(report));
        }
        other => panic!("unexpected response: {other:?}"),
    }
    assert_eq!(
        recoveredRepoLines,
        vec![
            "{",
            "  repoId: 1",
            "  checked",
            "  status: healthy",
            "  versions: 2  damagedVersions: 0",
            "  repoChunks: 5  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanVerifyOutput(&recoveredRepoLines);
    assert_eq!(snapshotAllRows(&paths.dbPath), beforeRecoveredVerify);
    let _ = std::fs::remove_dir_all(&root);
}
