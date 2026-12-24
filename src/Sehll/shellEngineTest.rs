use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::API::{
    apiError, apiErrorCode, apiOperations, apiRequest, apiResponse, apiResult, chunkIssueKind,
    chunkIssueVO, chunkUsageVO, instant, repoVerifyReport, versionVerifyReport,
};
use lslaNoe::module::Core::applicationService::queryService::{
    damagedFileSummary, damagedVersionSummary,
};
use lslaNoe::module::Core::domain::mapper::chunkManager as chunkManagerPort;

const REPO_7_HEALTHY: &str = concat!(
    "{\n",
    "  repoId: 7\n",
    "  checked\n",
    "  status: healthy\n",
    "  versions: 3  damagedVersions: 0\n",
    "  repoChunks: 4096  damagedChunks: 0\n",
    "  versions: {}\n",
    "}\n",
);

const VERSION_9_HEALTHY: &str = concat!(
    "{\n",
    "  versionId: 9  repoId: 7  checked\n",
    "  status: healthy\n",
    "  versionChunks: 1200  damagedChunks: 0\n",
    "  files: {}\n",
    "}\n",
);

const REPO_8_DAMAGED: &str = concat!(
    "{\n",
    "  repoId: 8\n",
    "  checked\n",
    "  status: damaged\n",
    "  versions: 3  damagedVersions: 2\n",
    "  repoChunks: 4096  damagedChunks: 2\n",
    "  versions: {\n",
    "    versionId: 9  versionChunks: 1200  damagedChunks: 1\n",
    "    files: {\n",
    "      file: programs/qdrant/storage/aliases/data.json  fileChunks: 1  damagedChunks: 1\n",
    "    }\n",
    "    versionId: 10  versionChunks: 800  damagedChunks: 2\n",
    "    files: {\n",
    "      file: programs/hound-venv/.gitignore  fileChunks: 1  damagedChunks: 1\n",
    "      file: programs/qdrant/storage/aliases/data.json  fileChunks: 3  damagedChunks: 1\n",
    "    }\n",
    "  }\n",
    "}\n",
);

const VERSION_10_DAMAGED: &str = concat!(
    "{\n",
    "  versionId: 10  repoId: 8  checked\n",
    "  status: damaged\n",
    "  versionChunks: 800  damagedChunks: 2\n",
    "  files: {\n",
    "    file: programs/hound-venv/.gitignore  fileChunks: 1  damagedChunks: 1\n",
    "    file: programs/qdrant/storage/aliases/data.json  fileChunks: 3  damagedChunks: 1\n",
    "  }\n",
    "}\n",
);

const REPO_11_ROOT_SHARED_DAMAGED: &str = concat!(
    "{\n",
    "  repoId: 11\n",
    "  checked\n",
    "  status: damaged\n",
    "  versions: 2  damagedVersions: 1\n",
    "  repoChunks: 10  damagedChunks: 1\n",
    "  versions: {\n",
    "    versionId: 12  versionChunks: 2  damagedChunks: 1\n",
    "    files: {\n",
    "      file: (根)  fileChunks: 1  damagedChunks: 1\n",
    "      file: docs/readme.txt  fileChunks: 2  damagedChunks: 1\n",
    "    }\n",
    "  }\n",
    "}\n",
);

const VERSION_12_ROOT_SHARED_DAMAGED: &str = concat!(
    "{\n",
    "  versionId: 12  repoId: 11  checked\n",
    "  status: damaged\n",
    "  versionChunks: 2  damagedChunks: 1\n",
    "  files: {\n",
    "    file: (根)  fileChunks: 1  damagedChunks: 1\n",
    "    file: docs/readme.txt  fileChunks: 2  damagedChunks: 1\n",
    "  }\n",
    "}\n",
);

static testCounter: AtomicUsize = AtomicUsize::new(0);

fn tempDir(name: &str) -> PathBuf {
    let index = testCounter.fetch_add(1, Ordering::SeqCst);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("shellEngineTest")
        .join(format!("{name}-{index}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

fn listFiles(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn describeRequest(request: &apiRequest) -> String {
    match request {
        apiRequest::help => "help".to_string(),
        apiRequest::listRepos => "listRepos".to_string(),
        apiRequest::generateRepo {
            targetPath,
            intervalSecs,
            autoEnabled,
        } => {
            if intervalSecs.is_none() && *autoEnabled {
                format!("generateRepo({})", targetPath.display())
            } else {
                format!(
                    "generateRepo({},intervalSecs={intervalSecs:?},autoEnabled={autoEnabled})",
                    targetPath.display()
                )
            }
        }
        apiRequest::backUpRepo { repoId } => format!("backUpRepo({repoId})"),
        apiRequest::restoreVersionTo {
            versionId,
            targetPath,
        } => format!("restoreVersionTo({versionId},{})", targetPath.display()),
        apiRequest::removeVersion { versionId } => format!("removeVersion({versionId})"),
        apiRequest::removeRepo { repoId } => format!("removeRepo({repoId})"),
        apiRequest::maintainRepoPathStatus { repoId } => {
            format!("maintainRepoPathStatus({repoId})")
        }
        apiRequest::listVersions { repoId, page, size } => {
            format!("listVersions({repoId},{page},{size})")
        }
        apiRequest::getRepo { repoId } => format!("getRepo({repoId})"),
        apiRequest::getVersion { versionId } => format!("getVersion({versionId})"),
        apiRequest::getRepoStats { repoId } => format!("getRepoStats({repoId})"),
        apiRequest::cmpVersionDiff {
            versionIdBefore,
            versionIdAfter,
        } => format!("cmpVersionDiff({versionIdBefore},{versionIdAfter})"),
        apiRequest::verifyVersion { versionId } => format!("verifyVersion({versionId})"),
        apiRequest::verifyRepo { repoId } => format!("verifyRepo({repoId})"),
        apiRequest::autoCommand { command } => format!("autoCommand({command:?})"),
    }
}

#[derive(Clone, Default)]
struct fakeApi {
    requests: Arc<Mutex<Vec<String>>>,
}

impl fakeApi {
    fn new() -> Self {
        Self::default()
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl apiOperations for fakeApi {
    fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse> {
        self.requests
            .lock()
            .unwrap()
            .push(describeRequest(&request));
        match &request {
            apiRequest::getRepo { repoId: 99 } => {
                return Err(apiError::of(apiErrorCode::illegalArgument, "bad repo"));
            }
            apiRequest::getRepo { repoId: 500 } => {
                return Err(apiError::of(apiErrorCode::io, "disk io"));
            }
            apiRequest::getVersion { versionId: 404 } => {
                return Err(apiError::of(apiErrorCode::unsupported, "no version"));
            }
            apiRequest::verifyRepo { repoId: 99 } => {
                return Err(apiError::of(
                    apiErrorCode::illegalArgument,
                    "没有这个仓库 : 99",
                ));
            }
            apiRequest::verifyRepo { repoId: 7 } => {
                return Ok(apiResponse::repoVerified(repoVerifyReport {
                    repoId: 7,
                    checkedAt: instant::from_timestamp(0, 0).unwrap(),
                    checkedVersionCount: 3,
                    referencedChunkCount: 4096,
                    storedChunkCount: 4096,
                    healthy: true,
                    damagedVersions: Vec::new(),
                    issues: Vec::new(),
                    orphanChunks: Vec::new(),
                    unprotectedChunks: Vec::new(),
                    damagedVersionSummaries: Vec::new(),
                }));
            }
            apiRequest::verifyRepo { repoId: 8 } => {
                return Ok(apiResponse::repoVerified(repoVerifyReport {
                    repoId: 8,
                    checkedAt: instant::from_timestamp(0, 0).unwrap(),
                    checkedVersionCount: 3,
                    referencedChunkCount: 4096,
                    storedChunkCount: 4094,
                    healthy: false,
                    damagedVersions: vec![9, 10],
                    issues: vec![
                        chunkIssueVO {
                            chunkHash: "broken-hash-1".to_string(),
                            kind: chunkIssueKind::missing,
                            detail: None,
                            affected: vec![
                                chunkUsageVO {
                                    versionId: 9,
                                    relativePath: PathBuf::from(
                                        "programs/qdrant/storage/aliases/data.json",
                                    ),
                                    chunkHash: "broken-hash-1".to_string(),
                                },
                                chunkUsageVO {
                                    versionId: 10,
                                    relativePath: PathBuf::from(
                                        "programs/qdrant/storage/aliases/data.json",
                                    ),
                                    chunkHash: "broken-hash-1".to_string(),
                                },
                            ],
                        },
                        chunkIssueVO {
                            chunkHash: "broken-hash-2".to_string(),
                            kind: chunkIssueKind::hashMismatch,
                            detail: None,
                            affected: vec![chunkUsageVO {
                                versionId: 10,
                                relativePath: PathBuf::from("programs/hound-venv/.gitignore"),
                                chunkHash: "broken-hash-2".to_string(),
                            }],
                        },
                    ],
                    orphanChunks: vec!["orphan-hash".to_string()],
                    unprotectedChunks: vec!["unprotected-hash".to_string()],
                    damagedVersionSummaries: vec![
                        damagedVersionSummary {
                            versionId: 9,
                            versionChunks: 1200,
                            damagedChunks: 1,
                            files: vec![damagedFileSummary {
                                relativePath: PathBuf::from(
                                    "programs/qdrant/storage/aliases/data.json",
                                ),
                                fileChunks: 1,
                                damagedChunks: 1,
                            }],
                        },
                        damagedVersionSummary {
                            versionId: 10,
                            versionChunks: 800,
                            damagedChunks: 2,
                            files: vec![
                                damagedFileSummary {
                                    relativePath: PathBuf::from("programs/hound-venv/.gitignore"),
                                    fileChunks: 1,
                                    damagedChunks: 1,
                                },
                                damagedFileSummary {
                                    relativePath: PathBuf::from(
                                        "programs/qdrant/storage/aliases/data.json",
                                    ),
                                    fileChunks: 3,
                                    damagedChunks: 1,
                                },
                            ],
                        },
                    ],
                }));
            }
            apiRequest::verifyRepo { repoId: 11 } => {
                return Ok(apiResponse::repoVerified(repoVerifyReport {
                    repoId: 11,
                    checkedAt: instant::from_timestamp(0, 0).unwrap(),
                    checkedVersionCount: 2,
                    referencedChunkCount: 10,
                    storedChunkCount: 9,
                    healthy: false,
                    damagedVersions: vec![12],
                    issues: vec![chunkIssueVO {
                        chunkHash: "root-shared-hash".to_string(),
                        kind: chunkIssueKind::missing,
                        detail: None,
                        affected: vec![
                            chunkUsageVO {
                                versionId: 12,
                                relativePath: PathBuf::new(),
                                chunkHash: "root-shared-hash".to_string(),
                            },
                            chunkUsageVO {
                                versionId: 12,
                                relativePath: PathBuf::from("docs/readme.txt"),
                                chunkHash: "root-shared-hash".to_string(),
                            },
                        ],
                    }],
                    orphanChunks: vec!["orphan-hash".to_string()],
                    unprotectedChunks: vec!["unprotected-hash".to_string()],
                    damagedVersionSummaries: vec![damagedVersionSummary {
                        versionId: 12,
                        versionChunks: 2,
                        damagedChunks: 1,
                        files: vec![
                            damagedFileSummary {
                                relativePath: PathBuf::new(),
                                fileChunks: 1,
                                damagedChunks: 1,
                            },
                            damagedFileSummary {
                                relativePath: PathBuf::from("docs/readme.txt"),
                                fileChunks: 2,
                                damagedChunks: 1,
                            },
                        ],
                    }],
                }));
            }
            apiRequest::verifyVersion { versionId: 99 } => {
                return Err(apiError::of(
                    apiErrorCode::illegalArgument,
                    "没有这个版本 : 99",
                ));
            }
            apiRequest::verifyVersion { versionId: 12 } => {
                return Ok(apiResponse::versionVerified(versionVerifyReport {
                    versionId: 12,
                    repoId: 11,
                    checkedAt: instant::from_timestamp(0, 0).unwrap(),
                    referencedChunkCount: 2,
                    healthy: false,
                    issues: vec![chunkIssueVO {
                        chunkHash: "root-shared-hash".to_string(),
                        kind: chunkIssueKind::missing,
                        detail: None,
                        affected: vec![
                            chunkUsageVO {
                                versionId: 12,
                                relativePath: PathBuf::new(),
                                chunkHash: "root-shared-hash".to_string(),
                            },
                            chunkUsageVO {
                                versionId: 12,
                                relativePath: PathBuf::from("docs/readme.txt"),
                                chunkHash: "root-shared-hash".to_string(),
                            },
                        ],
                    }],
                    damagedFiles: vec![
                        damagedFileSummary {
                            relativePath: PathBuf::new(),
                            fileChunks: 1,
                            damagedChunks: 1,
                        },
                        damagedFileSummary {
                            relativePath: PathBuf::from("docs/readme.txt"),
                            fileChunks: 2,
                            damagedChunks: 1,
                        },
                    ],
                }));
            }
            apiRequest::verifyVersion { versionId: 9 } => {
                return Ok(apiResponse::versionVerified(versionVerifyReport {
                    versionId: 9,
                    repoId: 7,
                    checkedAt: instant::from_timestamp(0, 0).unwrap(),
                    referencedChunkCount: 1200,
                    healthy: true,
                    issues: Vec::new(),
                    damagedFiles: Vec::new(),
                }));
            }
            apiRequest::verifyVersion { versionId: 10 } => {
                return Ok(apiResponse::versionVerified(versionVerifyReport {
                    versionId: 10,
                    repoId: 8,
                    checkedAt: instant::from_timestamp(0, 0).unwrap(),
                    referencedChunkCount: 800,
                    healthy: false,
                    issues: vec![
                        chunkIssueVO {
                            chunkHash: "broken-hash-1".to_string(),
                            kind: chunkIssueKind::missing,
                            detail: None,
                            affected: vec![chunkUsageVO {
                                versionId: 10,
                                relativePath: PathBuf::from(
                                    "programs/qdrant/storage/aliases/data.json",
                                ),
                                chunkHash: "broken-hash-1".to_string(),
                            }],
                        },
                        chunkIssueVO {
                            chunkHash: "broken-hash-2".to_string(),
                            kind: chunkIssueKind::hashMismatch,
                            detail: None,
                            affected: vec![chunkUsageVO {
                                versionId: 10,
                                relativePath: PathBuf::from("programs/hound-venv/.gitignore"),
                                chunkHash: "broken-hash-2".to_string(),
                            }],
                        },
                    ],
                    damagedFiles: vec![
                        damagedFileSummary {
                            relativePath: PathBuf::from("programs/hound-venv/.gitignore"),
                            fileChunks: 1,
                            damagedChunks: 1,
                        },
                        damagedFileSummary {
                            relativePath: PathBuf::from(
                                "programs/qdrant/storage/aliases/data.json",
                            ),
                            fileChunks: 3,
                            damagedChunks: 1,
                        },
                    ],
                }));
            }
            _ => {}
        }
        Ok(apiResponse::help(vec![format!(
            "fakeApi:{}",
            describeRequest(&request)
        )]))
    }
}

#[derive(Clone, Default)]
struct fakeRunner {
    invocations: Arc<Mutex<Vec<String>>>,
}

impl fakeRunner {
    fn new() -> Self {
        Self::default()
    }

    fn invocations(&self) -> Vec<String> {
        self.invocations.lock().unwrap().clone()
    }
}

impl externalCommandRunner for fakeRunner {
    fn run(&self, invocation: &externalInvocation<'_>) -> Result<externalResult, shellError> {
        let summary = format!(
            "program={} args={:?} cwd={} env={:?} stdin={:?}",
            invocation.program,
            invocation.args,
            invocation.cwd.display(),
            invocation.environment,
            String::from_utf8_lossy(invocation.stdin)
        );
        self.invocations.lock().unwrap().push(summary);

        match invocation.program {
            "tool" => Ok(externalResult {
                stdout: b"tool-output\n".to_vec(),
                stderr: Vec::new(),
                exitCode: 0,
            }),
            "echoArgs" => {
                let input = String::from_utf8_lossy(invocation.stdin);
                Ok(externalResult {
                    stdout: format!("{}|{}", invocation.args.join(","), input).into_bytes(),
                    stderr: Vec::new(),
                    exitCode: 0,
                })
            }
            "fail" => Ok(externalResult {
                stdout: Vec::new(),
                stderr: b"runner failed\n".to_vec(),
                exitCode: 7,
            }),
            "spawnFail" => Err(shellError::external("spawnFail", "spawn denied")),
            "cancelNow" => {
                invocation.cancel.cancel();
                Ok(externalResult {
                    stdout: b"partial".to_vec(),
                    stderr: Vec::new(),
                    exitCode: 130,
                })
            }
            other => Ok(externalResult {
                stdout: Vec::new(),
                stderr: format!("missing:{other}\n").into_bytes(),
                exitCode: 127,
            }),
        }
    }
}

#[derive(Clone, Default)]
struct recordingPolicy {
    requests: Arc<Mutex<Vec<String>>>,
    deny: Option<String>,
}

impl recordingPolicy {
    fn new() -> Self {
        Self::default()
    }

    fn withDeny(deny: &str) -> Self {
        Self {
            requests: Arc::new(Mutex::new(Vec::new())),
            deny: Some(deny.to_string()),
        }
    }

    fn summaries(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl shellPolicy for recordingPolicy {
    fn authorize(&self, request: &policyRequest<'_>) -> policyDecision {
        let summary = format!(
            "{}|argv={:?}|cwd={}|redir={:?}|assign={:?}",
            request.kind.summary(),
            request.argv,
            request.cwd.display(),
            request.redirections,
            request.assignmentNames
        );
        self.requests.lock().unwrap().push(summary.clone());
        if let Some(deny) = &self.deny {
            if summary.contains(deny) {
                return policyDecision::deny {
                    reason: "测试策略拒绝".to_string(),
                };
            }
        }
        policyDecision::allow
    }
}

fn newEngine<P: shellPolicy + 'static>(
    api: fakeApi,
    policy: P,
    runner: fakeRunner,
    cwd: &Path,
) -> shellEngine<fakeApi> {
    let mut engine = shellEngine::withPolicyAndRunner(api, policy, runner);
    engine.sessionMut().cwd = cwd.to_path_buf();
    engine
}

#[test]
fn parsesOperatorsQuotesAndRedirections() {
    let script = shellParser::parse(
        "A=1 repo list && echo \"x y\" || echo 'z' | read line > out 2>&1; help",
    )
    .unwrap();

    assert_eq!(script.items.len(), 2);
    let chain = &script.items[0];
    assert_eq!(chain.first.commands.len(), 1);
    let first = &chain.first.commands[0];
    assert_eq!(first.assignments.len(), 1);
    assert_eq!(first.assignments[0].name, "A");
    let words: Vec<String> = first
        .words
        .iter()
        .flat_map(|word| shellExpansion::expandWordFields(word, &shellSession::withCwd("/tmp")))
        .collect();
    assert_eq!(words, vec!["repo".to_string(), "list".to_string()]);

    assert_eq!(chain.rest.len(), 2);
    assert_eq!(chain.rest[0].operator, shellAndOrOperator::andIf);
    assert_eq!(chain.rest[1].operator, shellAndOrOperator::orIf);
    let secondBranch = &chain.rest[1].pipeline;
    assert_eq!(secondBranch.commands.len(), 2);
    let readCommand = &secondBranch.commands[1];
    assert_eq!(readCommand.redirections.len(), 2);
    assert_eq!(readCommand.redirections[0].fd, 1);
    assert_eq!(
        readCommand.redirections[0].operator,
        shellRedirectionOp::write
    );
    assert_eq!(readCommand.redirections[1].fd, 2);
    assert_eq!(
        readCommand.redirections[1].operator,
        shellRedirectionOp::duplicateOutput
    );

    let secondItem = &script.items[1];
    assert!(secondItem.rest.is_empty());
    let lastCommand = &secondItem.first.commands[0];
    assert_eq!(
        shellExpansion::unquotedLiteralText(&lastCommand.words[0]),
        Some("help".to_string())
    );
}

#[test]
fn rejectsUnsupportedSyntaxAndUnclosedQuotes() {
    let cases = [
        "echo 'unclosed",
        "echo \"bad",
        "echo foo |",
        "echo a &&",
        "echo a &",
        "echo $(pwd)",
        "echo `pwd`",
        "echo <<EOF",
        "2>",
        "echo >",
        "echo a ||",
    ];
    for source in cases {
        let error = match shellParser::parse(source) {
            Ok(_) => panic!("应当解析失败 : {source}"),
            Err(error) => error,
        };
        assert!(!format!("{error}").is_empty(), "错误信息不能为空");
    }

    let quoteError = match shellParser::parse("echo 'x") {
        Err(error) => error,
        Ok(_) => panic!("应当报告引号未闭合"),
    };
    match quoteError {
        shellError::parseError { line, column, .. } => {
            assert_eq!(line, 1);
            assert!(column >= 6);
        }
        other => panic!("错误类型不是 parseError : {other}"),
    }

    let positionalError = shellParser::parse("echo $1").unwrap();
    assert_eq!(positionalError.items.len(), 1);
}

#[test]
fn executesBuiltinsAndApiWithDefaultPolicy() {
    let dir = tempDir("builtinsApi");
    let api = fakeApi::new();
    let runner = fakeRunner::new();
    let mut engine = newEngine(
        api.clone(),
        shellPolicyConfig::default(),
        runner.clone(),
        &dir,
    );

    let result =
        engine.executeLine("echo hello; repo list; repo versions 7 2 10; version diff 3 4");
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert!(result.stderrText().is_empty());
    let stdout = result.stdoutText();
    assert!(stdout.contains("hello"));
    assert!(stdout.contains("fakeApi:listRepos"));
    assert!(stdout.contains("fakeApi:listVersions(7,2,10)"));
    assert!(stdout.contains("fakeApi:cmpVersionDiff(3,4)"));
    assert_eq!(
        api.requests(),
        vec![
            "listRepos".to_string(),
            "listVersions(7,2,10)".to_string(),
            "cmpVersionDiff(3,4)".to_string()
        ]
    );
    assert!(runner.invocations().is_empty());

    let illegal = engine.executeLine("repo detail 99");
    assert_eq!(illegal.exitCode, 2);
    assert!(illegal.stderrText().contains("bad repo"));

    let ioError = engine.executeLine("repo detail 500");
    assert_eq!(ioError.exitCode, 1);
    assert!(ioError.stderrText().contains("disk io"));

    let unsupported = engine.executeLine("version detail 404");
    assert_eq!(unsupported.exitCode, 2);
    assert!(unsupported.stderrText().contains("no version"));

    let requestCount = api.requests().len();
    let parseError = engine.executeLine("repo generate");
    assert_eq!(parseError.exitCode, 2);
    assert!(parseError.stderrText().contains("parseError"));
    assert_eq!(api.requests().len(), requestCount);

    let help = engine.executeLine("help");
    assert!(help.succeeded());
    assert!(help.stdoutText().contains("内建命令"));
    assert!(help.stdoutText().contains("repo generate"));
    assert!(help.stdoutText().contains("repo verify <repoId>"));
    assert!(help.stdoutText().contains("version verify <versionId>"));
    assert!(help.stdoutText().contains("auto status"));
    cleanup(&dir);
}

#[test]
fn verifyCommandsUseApiPolicyAndPresenter() {
    let dir = tempDir("verify");
    let recording = recordingPolicy::new();
    let api = fakeApi::new();
    let runner = fakeRunner::new();
    let mut engine = newEngine(api.clone(), recording.clone(), runner.clone(), &dir);
    let filesBefore = listFiles(&dir);
    let initialPolicyCount = recording.summaries().len();

    let help = engine.executeLine("help");
    assert!(help.succeeded(), "stderr={}", help.stderrText());
    assert!(help.stderrText().is_empty());
    assert!(help.stdoutText().contains("内嵌 Shell (Sehll) 内建命令"));
    assert!(help.stdoutText().contains("lslaNoe API 指令帮助"));
    assert!(help.stdoutText().contains("repo verify <repoId>"));
    assert!(help.stdoutText().contains("version verify <versionId>"));
    assert!(help.stdoutText().contains("auto status"));

    let result = engine.executeLine("repo verify 7; version verify 9");
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert!(result.stderrText().is_empty());
    assert_eq!(
        result.stdoutText(),
        format!("{REPO_7_HEALTHY}{VERSION_9_HEALTHY}")
    );
    assert_eq!(
        api.requests(),
        vec!["verifyRepo(7)".to_string(), "verifyVersion(9)".to_string()]
    );
    assert!(runner.invocations().is_empty());
    let summaries = recording.summaries();
    assert_eq!(summaries.len(), initialPolicyCount + 3);
    assert!(summaries[initialPolicyCount + 1]
        .starts_with("api:verifyRepo { repoId: 7 }|argv=[\"repo\", \"verify\", \"7\"]|"));
    assert!(summaries[initialPolicyCount + 2]
        .starts_with("api:verifyVersion { versionId: 9 }|argv=[\"version\", \"verify\", \"9\"]|"));

    let onlyRepo = engine.executeLine("repo verify 7");
    assert!(onlyRepo.succeeded(), "stderr={}", onlyRepo.stderrText());
    assert!(onlyRepo.stderrText().is_empty());
    assert_eq!(api.requests().last(), Some(&"verifyRepo(7)".to_string()));
    let onlyVersion = engine.executeLine("version verify 9");
    assert!(
        onlyVersion.succeeded(),
        "stderr={}",
        onlyVersion.stderrText()
    );
    assert!(onlyVersion.stderrText().is_empty());
    assert_eq!(api.requests().last(), Some(&"verifyVersion(9)".to_string()));

    let failed = engine.executeLine("repo verify 8; version verify 10");
    assert!(failed.succeeded(), "stderr={}", failed.stderrText());
    assert!(failed.stderrText().is_empty());
    assert_eq!(
        failed.stdoutText(),
        format!("{REPO_8_DAMAGED}{VERSION_10_DAMAGED}")
    );
    for leaked in [
        "broken-hash-1",
        "broken-hash-2",
        "orphan-hash",
        "unprotected-hash",
        "[missing]",
        "[hashMismatch]",
        "检验失败",
        "[]",
    ] {
        assert!(!failed.stdoutText().contains(leaked), "leaked={leaked}");
    }

    let missingRepo = engine.executeLine("repo verify 99");
    assert_eq!(missingRepo.exitCode, 2);
    assert!(missingRepo.stdoutText().is_empty());
    assert!(missingRepo.stderrText().contains("illegalArgument"));
    assert!(missingRepo.stderrText().contains("没有这个仓库 : 99"));
    let missingVersion = engine.executeLine("version verify 99");
    assert_eq!(missingVersion.exitCode, 2);
    assert!(missingVersion.stdoutText().is_empty());
    assert!(missingVersion.stderrText().contains("illegalArgument"));
    assert!(missingVersion.stderrText().contains("没有这个版本 : 99"));

    let requestCount = api.requests().len();
    let policyCount = recording.summaries().len();
    for source in [
        "repo verify",
        "version verify abc",
        "repo verify 7 8",
        "version verify 9 10",
    ] {
        let invalid = engine.executeLine(source);
        assert_eq!(invalid.exitCode, 2, "source={source}");
        assert!(invalid.stdoutText().is_empty(), "source={source}");
        assert!(
            invalid.stderrText().contains("parseError"),
            "source={source}"
        );
    }
    assert_eq!(api.requests().len(), requestCount);
    assert_eq!(recording.summaries().len(), policyCount);

    let mixed = engine.executeLine(
        "  repo\tverify 7;version   verify 9;; repo list; version detail 9; auto status 1; echo done;  ",
    );
    assert!(mixed.succeeded(), "stderr={}", mixed.stderrText());
    assert!(mixed.stderrText().is_empty());
    assert!(mixed
        .stdoutText()
        .starts_with(&format!("{REPO_7_HEALTHY}{VERSION_9_HEALTHY}")));
    assert!(mixed.stdoutText().contains("fakeApi:listRepos"));
    assert!(mixed.stdoutText().contains("fakeApi:getVersion(9)"));
    assert!(mixed.stdoutText().contains("fakeApi:autoCommand"));
    assert!(mixed.stdoutText().ends_with("done\n"));
    assert_eq!(
        api.requests()[requestCount..],
        vec![
            "verifyRepo(7)".to_string(),
            "verifyVersion(9)".to_string(),
            "listRepos".to_string(),
            "getVersion(9)".to_string(),
            "autoCommand(Status { repoId: Some(1), page: 1, size: 20 })".to_string(),
        ]
    );

    let scriptCount = api.requests().len();
    let script = engine.executeScript("repo verify 7\nversion verify 9\n");
    assert!(script.succeeded(), "stderr={}", script.stderrText());
    assert!(script.stderrText().is_empty());
    assert_eq!(
        api.requests()[scriptCount..],
        vec!["verifyRepo(7)".to_string(), "verifyVersion(9)".to_string()]
    );
    assert_eq!(recording.summaries().len(), policyCount + 8);
    assert_eq!(listFiles(&dir), filesBefore);
    assert!(runner.invocations().is_empty());

    for denyTarget in ["api:verifyRepo", "api:verifyVersion"] {
        let deniedApi = fakeApi::new();
        let mut deniedEngine = newEngine(
            deniedApi.clone(),
            recordingPolicy::withDeny(denyTarget),
            fakeRunner::new(),
            &dir,
        );
        let command = if denyTarget == "api:verifyRepo" {
            "repo verify 7"
        } else {
            "version verify 9"
        };
        let denied = deniedEngine.executeLine(command);
        assert_eq!(denied.exitCode, 126, "denyTarget={denyTarget}");
        assert!(denied.stdoutText().is_empty(), "denyTarget={denyTarget}");
        assert!(
            denied.stderrText().contains("策略拒绝"),
            "denyTarget={denyTarget}"
        );
        assert!(deniedApi.requests().is_empty(), "denyTarget={denyTarget}");
    }
    cleanup(&dir);
}

#[test]
fn verifyOutputHandlesRootPathSharedChunkAndRouting() {
    let dir = tempDir("verifyEdges");
    let recording = recordingPolicy::new();
    let api = fakeApi::new();
    let runner = fakeRunner::new();
    let mut engine = newEngine(api.clone(), recording.clone(), runner.clone(), &dir);

    let result = engine.executeLine("repo verify 11; version verify 12");
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert!(result.stderrText().is_empty());
    assert_eq!(
        result.stdoutText(),
        format!("{REPO_11_ROOT_SHARED_DAMAGED}{VERSION_12_ROOT_SHARED_DAMAGED}")
    );
    for leaked in [
        "root-shared-hash",
        "orphan-hash",
        "unprotected-hash",
        "[missing]",
        "[hashMismatch]",
        "[unreadable]",
        "检验通过",
        "检验失败",
        "[]",
    ] {
        assert!(!result.stdoutText().contains(leaked), "leaked={leaked}");
    }
    assert_eq!(
        api.requests(),
        vec![
            "verifyRepo(11)".to_string(),
            "verifyVersion(12)".to_string()
        ]
    );
    assert_eq!(recording.summaries().len(), 2);
    assert!(recording.summaries()[0].starts_with("api:verifyRepo { repoId: 11 }"));
    assert!(recording.summaries()[1].starts_with("api:verifyVersion { versionId: 12 }"));
    assert!(runner.invocations().is_empty());

    let alias = engine.executeLine("alias vr='repo verify'; vr 7");
    assert!(alias.succeeded(), "stderr={}", alias.stderrText());
    assert_eq!(alias.stdoutText(), REPO_7_HEALTHY);
    assert_eq!(api.requests().last(), Some(&"verifyRepo(7)".to_string()));

    let policy = shellPolicyConfig::default().withRedirections(true);
    let mut redirectEngine =
        shellEngine::withPolicyAndRunner(api.clone(), policy, fakeRunner::new());
    redirectEngine.sessionMut().cwd = dir.to_path_buf();
    let redirected = redirectEngine.executeLine("repo verify 11 > verify.txt");
    assert!(redirected.succeeded(), "stderr={}", redirected.stderrText());
    assert!(redirected.stdoutText().is_empty());
    assert!(redirected.stderrText().is_empty());
    assert_eq!(
        fs::read_to_string(dir.join("verify.txt")).unwrap(),
        REPO_11_ROOT_SHARED_DAMAGED
    );

    let deniedPolicy = recordingPolicy::withDeny("api:verifyRepo { repoId: 11 }");
    let deniedApi = fakeApi::new();
    let mut deniedEngine = newEngine(
        deniedApi.clone(),
        deniedPolicy.clone(),
        fakeRunner::new(),
        &dir,
    );
    let denied = deniedEngine.executeLine("repo verify 11 > blocked.txt");
    assert_eq!(denied.exitCode, 126);
    assert!(denied.stdoutText().is_empty());
    assert!(denied.stderrText().contains("策略拒绝"));
    assert!(deniedApi.requests().is_empty());
    assert!(!dir.join("blocked.txt").exists());
    assert_eq!(deniedPolicy.summaries().len(), 1);
    assert!(deniedPolicy.summaries()[0].contains("api:verifyRepo { repoId: 11 }"));

    cleanup(&dir);
}

#[test]
fn verifyCommandRoutingAndExitCodes() {
    let dir = tempDir("verifyRouting");
    let api = fakeApi::new();
    let recording = recordingPolicy::new();
    let mut engine = newEngine(api.clone(), recording.clone(), fakeRunner::new(), &dir);

    let help = engine.executeLine("help");
    assert!(help.succeeded(), "stderr={}", help.stderrText());
    assert!(help.stdoutText().contains("repo verify <repoId>"));
    assert!(help.stdoutText().contains("version verify <versionId>"));
    for leaked in [
        "broken-hash-1",
        "[missing]",
        "[hashMismatch]",
        "[unreadable]",
        "检验通过",
        "检验失败",
        "[]",
    ] {
        assert!(!help.stdoutText().contains(leaked), "leaked={leaked}");
    }

    let chained = engine.executeLine("repo verify 7 && version verify 9; echo $?");
    assert!(chained.succeeded(), "stderr={}", chained.stderrText());
    assert!(chained.stderrText().is_empty());
    assert_eq!(
        chained.stdoutText(),
        format!("{REPO_7_HEALTHY}{VERSION_9_HEALTHY}0\n")
    );
    assert_eq!(
        api.requests(),
        vec!["verifyRepo(7)".to_string(), "verifyVersion(9)".to_string()]
    );
    assert_eq!(recording.summaries().len(), 4);

    let recovered = engine.executeLine("repo verify 99 && echo shouldNotRun || echo recovered");
    assert!(recovered.succeeded(), "stderr={}", recovered.stderrText());
    assert_eq!(recovered.stdoutText(), "recovered\n");
    assert!(recovered.stderrText().contains("illegalArgument"));
    assert!(recovered.stderrText().contains("没有这个仓库 : 99"));
    assert_eq!(api.requests().last(), Some(&"verifyRepo(99)".to_string()));
    assert_eq!(recording.summaries().len(), 6);

    let negated = engine.executeLine("! repo verify 99; echo $?");
    assert_eq!(negated.exitCode, 0);
    assert_eq!(negated.stdoutText(), "0\n");
    assert!(negated.stderrText().contains("illegalArgument"));
    assert_eq!(recording.summaries().len(), 8);

    let redirectPolicy = shellPolicyConfig::default().withRedirections(true);
    let mut redirectEngine =
        shellEngine::withPolicyAndRunner(api.clone(), redirectPolicy.clone(), fakeRunner::new());
    redirectEngine.sessionMut().cwd = dir.to_path_buf();

    let stderrFile = redirectEngine.executeLine("repo verify 99 2> verify.err");
    assert_eq!(stderrFile.exitCode, 2);
    assert!(stderrFile.stdoutText().is_empty());
    assert!(stderrFile.stderrText().is_empty());
    let errText = fs::read_to_string(dir.join("verify.err")).unwrap();
    assert!(errText.contains("illegalArgument"));
    assert!(errText.contains("没有这个仓库 : 99"));

    let merged = redirectEngine.executeLine("repo verify 99 2>&1");
    assert_eq!(merged.exitCode, 2);
    assert!(merged.stderrText().is_empty());
    assert!(merged.stdoutText().contains("illegalArgument"));
    assert!(merged.stdoutText().contains("没有这个仓库 : 99"));

    let requestCount = api.requests().len();
    let parseErr = redirectEngine.executeLine("repo verify abc 2> parse.err");
    assert_eq!(parseErr.exitCode, 2);
    assert!(parseErr.stdoutText().is_empty());
    assert!(parseErr.stderrText().contains("parseError"));
    assert!(!dir.join("parse.err").exists());
    assert_eq!(api.requests().len(), requestCount);
    cleanup(&dir);
}

#[test]
fn autoCommandsAndGenerateOptionsDispatchThroughApi() {
    let dir = tempDir("autoApi");
    let api = fakeApi::new();
    let runner = fakeRunner::new();
    let mut engine = newEngine(
        api.clone(),
        shellPolicyConfig::default(),
        runner.clone(),
        &dir,
    );

    let result = engine.executeLine(
        "auto status 1; auto set-global-interval 30; repo generate /tmp/repo --interval 20 --no-auto",
    );
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert!(runner.invocations().is_empty());
    let requests = api.requests();
    assert!(requests.iter().any(|request| {
        request == "autoCommand(Status { repoId: Some(1), page: 1, size: 20 })"
    }));
    assert!(requests
        .iter()
        .any(|request| request == "autoCommand(SetGlobalInterval { minutes: 30 })"));
    assert!(requests
        .iter()
        .any(|request| request
            == "generateRepo(/tmp/repo,intervalSecs=Some(1200),autoEnabled=false)"));

    let requestCount = api.requests().len();
    let invalidAuto = engine.executeLine("auto unknown");
    assert_eq!(invalidAuto.exitCode, 2);
    assert!(invalidAuto.stderrText().contains("parseError"));
    assert_eq!(api.requests().len(), requestCount);

    let invalidGenerate = engine.executeLine("repo generate /tmp/repo --interval 19");
    assert_eq!(invalidGenerate.exitCode, 2);
    assert!(invalidGenerate.stderrText().contains("parseError"));
    assert_eq!(api.requests().len(), requestCount);
    cleanup(&dir);
}

#[test]
fn quotesVariablesAndAssignments() {
    let dir = tempDir("expansion");
    let api = fakeApi::new();
    let mut engine = newEngine(
        api.clone(),
        shellPolicyConfig::default(),
        fakeRunner::new(),
        &dir,
    );

    let result = engine.executeLine(
        "export NAME=world; echo \"hello $NAME\" 'literal $NAME' $NAME; A=1; echo $A; echo \"$A\"",
    );
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert_eq!(
        result.stdoutText(),
        "hello world literal $NAME world\n1\n1\n"
    );

    let statusAfterFalse = engine.executeLine("false");
    assert_eq!(statusAfterFalse.exitCode, 1);
    let statusExpansion = engine.executeLine("echo $? ${?}");
    assert_eq!(statusExpansion.stdoutText(), "1 1\n");

    let processId = engine.executeLine("echo $$");
    assert!(processId.succeeded());
    assert!(!processId.stdoutText().trim().is_empty());

    let prefixResult = engine.executeLine("X=7 echo \"[$X]\"; echo \"[$X]\"");
    assert!(prefixResult.succeeded());
    assert_eq!(prefixResult.stdoutText(), "[]\n[]\n");
    assert!(!engine.session().variables.contains_key("X"));

    let splitResult = engine.executeLine("export SPLIT=\"a b\"");
    assert!(splitResult.succeeded());
    let splitParsedError = engine.executeLine("repo generate $SPLIT");
    assert_eq!(splitParsedError.exitCode, 2);

    let quotedPath = engine.executeLine("repo generate \"$SPLIT\"");
    assert!(quotedPath.succeeded(), "stderr={}", quotedPath.stderrText());
    assert!(api
        .requests()
        .iter()
        .any(|request| request.contains("generateRepo(a b)")));

    let assignOnly = engine.executeLine("ONLY=value; echo \"$ONLY\"; set");
    assert!(assignOnly.succeeded());
    assert!(assignOnly.stdoutText().starts_with("value\n"));
    assert!(assignOnly.stdoutText().contains("ONLY=value"));

    let unsetResult = engine.executeLine("unset ONLY; echo \"[$ONLY]\"");
    assert!(unsetResult.succeeded());
    assert_eq!(unsetResult.stdoutText(), "[]\n");
    cleanup(&dir);
}

#[test]
fn operatorsConditionsNegationAndPipelines() {
    let dir = tempDir("operators");
    let mut engine = newEngine(
        fakeApi::new(),
        shellPolicyConfig::default(),
        fakeRunner::new(),
        &dir,
    );

    let result = engine.executeLine(
        "false && echo no || echo yes; true && echo ok; false || echo alt; ! false; ! true; echo last $?",
    );
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert_eq!(result.stdoutText(), "yes\nok\nalt\nlast 1\n");

    let pinned = engine.executeLine("false | true");
    assert_eq!(pinned.exitCode, 0);
    let inverted = engine.executeLine("! true | false");
    assert_eq!(inverted.exitCode, 0);
    let failing = engine.executeLine("true | false");
    assert_eq!(failing.exitCode, 1);

    let pipelineResult = engine.executeLine("echo alpha | read value; echo \"$value\"");
    assert!(
        pipelineResult.succeeded(),
        "stderr={}",
        pipelineResult.stderrText()
    );
    assert_eq!(pipelineResult.stdoutText(), "alpha\n");

    let multiResult =
        engine.executeLine("echo \"a b c\" | read first second; echo \"$first-$second\"");
    assert!(multiResult.succeeded());
    assert_eq!(multiResult.stdoutText(), "a-b c\n");

    let negatedTrue = engine.executeLine("! true");
    assert_eq!(negatedTrue.exitCode, 1);
    cleanup(&dir);
}

#[test]
fn redirectionsFollowPolicyAndRouteOutputs() {
    let dir = tempDir("redirection");

    let mut deniedEngine = newEngine(
        fakeApi::new(),
        shellPolicyConfig::default(),
        fakeRunner::new(),
        &dir,
    );
    let denied = deniedEngine.executeLine("echo blocked > out.txt");
    assert_eq!(denied.exitCode, 126);
    assert!(denied.stderrText().contains("策略拒绝"));
    assert!(!dir.join("out.txt").exists());

    let policy = shellPolicyConfig::default().withRedirections(true);
    let api = fakeApi::new();
    let mut engine = newEngine(api.clone(), policy, fakeRunner::new(), &dir);

    let writeResult = engine.executeLine("echo hello > out.txt");
    assert!(
        writeResult.succeeded(),
        "stderr={}",
        writeResult.stderrText()
    );
    assert_eq!(fs::read_to_string(dir.join("out.txt")).unwrap(), "hello\n");

    let appendResult = engine.executeLine("echo more >> out.txt");
    assert!(appendResult.succeeded());
    assert_eq!(
        fs::read_to_string(dir.join("out.txt")).unwrap(),
        "hello\nmore\n"
    );

    fs::write(dir.join("input.txt"), "line one\nline two\n").unwrap();
    let inputResult = engine.executeLine("read line < input.txt; echo \"[$line]\"");
    assert!(
        inputResult.succeeded(),
        "stderr={}",
        inputResult.stderrText()
    );
    assert_eq!(inputResult.stdoutText(), "[line one]\n");

    let stderrResult = engine.executeLine("repo detail 99 2> err.txt");
    assert_eq!(stderrResult.exitCode, 2);
    assert!(stderrResult.stdout.is_empty());
    assert!(stderrResult.stderrText().is_empty());
    let errText = fs::read_to_string(dir.join("err.txt")).unwrap();
    assert!(errText.contains("bad repo"));

    let mergedResult = engine.executeLine("repo detail 99 > both.txt 2>&1");
    assert_eq!(mergedResult.exitCode, 2);
    assert!(mergedResult.stderrText().is_empty());
    let bothText = fs::read_to_string(dir.join("both.txt")).unwrap();
    assert!(bothText.contains("bad repo"));

    let reversedResult = engine.executeLine("repo detail 99 2>&1 > other.txt");
    assert_eq!(reversedResult.exitCode, 2);
    assert!(reversedResult.stdoutText().contains("bad repo"));
    assert!(reversedResult.stderrText().is_empty());
    assert_eq!(fs::read_to_string(dir.join("other.txt")).unwrap(), "");

    let redirectionOnly = engine.executeLine("> empty.txt");
    assert!(redirectionOnly.succeeded());
    assert!(dir.join("empty.txt").exists());
    assert_eq!(fs::read_to_string(dir.join("empty.txt")).unwrap(), "");

    let dirAsFile = engine.executeLine("echo x > .");
    assert_eq!(dirAsFile.exitCode, 1);
    assert!(dirAsFile.stderrText().contains("重定向"));
    cleanup(&dir);
}

#[test]
fn externalRunnerPolicyEnvironmentAndPipelines() {
    let dir = tempDir("external");

    let deniedRunner = fakeRunner::new();
    let mut deniedEngine = newEngine(
        fakeApi::new(),
        shellPolicyConfig::default(),
        deniedRunner.clone(),
        &dir,
    );
    let denied = deniedEngine.executeLine("tool arg");
    assert_eq!(denied.exitCode, 126);
    assert!(denied.stderrText().contains("策略拒绝"));
    assert!(deniedRunner.invocations().is_empty());

    let policy = shellPolicyConfig::default()
        .withExternalPrograms(["tool", "echoArgs", "fail", "spawnFail", "cancelNow"])
        .withRedirections(true);
    let runner = fakeRunner::new();
    let mut engine = newEngine(fakeApi::new(), policy, runner.clone(), &dir);

    let envResult =
        engine.executeLine("export EXPORTED=yes; LOCAL=no; TEMP=2 tool arg1 \"arg 2\"; set");
    assert!(envResult.succeeded(), "stderr={}", envResult.stderrText());
    assert!(envResult.stdoutText().contains("tool-output"));
    assert!(envResult.stdoutText().contains("LOCAL=no"));
    assert!(!envResult.stdoutText().contains("TEMP=2"));
    let invocations = runner.invocations();
    assert_eq!(invocations.len(), 1);
    let summary = &invocations[0];
    assert!(summary.contains("program=tool"));
    assert!(summary.contains("args=[\"arg1\", \"arg 2\"]"));
    assert!(summary.contains("cwd="));
    assert!(summary.contains("EXPORTED"));
    assert!(summary.contains("TEMP"));
    assert!(!summary.contains("LOCAL"));

    let pipeResult = engine.executeLine("echo piped | echoArgs hello");
    assert!(pipeResult.succeeded(), "stderr={}", pipeResult.stderrText());
    assert_eq!(pipeResult.stdoutText(), "hello|piped\n");

    let failResult = engine.executeLine("fail");
    assert_eq!(failResult.exitCode, 7);
    assert_eq!(failResult.stderrText(), "runner failed\n");

    let spawnResult = engine.executeLine("spawnFail");
    assert_eq!(spawnResult.exitCode, 127);
    assert!(spawnResult.stderrText().contains("外部命令执行失败"));

    let redirectResult = engine.executeLine("tool arg > out.txt");
    assert!(redirectResult.succeeded());
    assert!(redirectResult.stdout.is_empty());
    assert_eq!(
        fs::read_to_string(dir.join("out.txt")).unwrap(),
        "tool-output\n"
    );
    cleanup(&dir);
}

#[test]
fn builtinsCoverageSessionStateAndExit() {
    let dir = tempDir("builtins");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let canonicalDir = fs::canonicalize(&dir).unwrap();
    let canonicalSub = fs::canonicalize(&sub).unwrap();

    let mut engine = newEngine(
        fakeApi::new(),
        shellPolicyConfig::default(),
        fakeRunner::new(),
        &canonicalDir,
    );

    let pwdResult = engine.executeLine("pwd");
    assert_eq!(
        pwdResult.stdoutText(),
        format!("{}\n", canonicalDir.display())
    );

    let cdResult = engine.executeLine("cd sub; pwd; cd -; pwd");
    assert!(cdResult.succeeded(), "stderr={}", cdResult.stderrText());
    assert_eq!(
        cdResult.stdoutText(),
        format!(
            "{}\n{}\n{}\n",
            canonicalSub.display(),
            canonicalDir.display(),
            canonicalDir.display()
        )
    );
    assert_eq!(engine.session().cwd, canonicalDir);

    let missing = engine.executeLine("cd missing");
    assert_eq!(missing.exitCode, 1);
    assert!(missing.stderrText().contains("无法访问"));
    assert_eq!(engine.session().cwd, canonicalDir);

    let homeCd = engine.executeLine(&format!("export HOME={}; cd; pwd", canonicalSub.display()));
    assert!(homeCd.succeeded(), "stderr={}", homeCd.stderrText());
    assert_eq!(engine.session().cwd, canonicalSub);

    let exportResult = engine.executeLine("export A=2 B=3; env; unset A; env");
    assert!(exportResult.succeeded());
    let stdout = exportResult.stdoutText();
    assert!(stdout.contains("A=2"));
    assert!(stdout.contains("B=3"));
    assert!(stdout.matches("A=2").count() == 1);
    assert!(!stdout.contains("\nA=2\nB=3\nA=2"));

    let aliasResult =
        engine.executeLine("alias greet='echo hi'; greet world; alias greet; unalias greet; greet");
    assert!(aliasResult.stderrText().contains("策略拒绝"));
    assert!(aliasResult.stdoutText().contains("hi world\n"));
    assert!(aliasResult.stdoutText().contains("alias greet='echo hi'"));

    let aliasCycle = engine.executeLine("alias a=b; alias b=a; a");
    assert_eq!(aliasCycle.exitCode, 1);
    assert!(aliasCycle.stderrText().contains("别名递归"));

    let aliasComplex = engine.executeLine("alias bad='echo a; echo b'; bad");
    assert_eq!(aliasComplex.exitCode, 1);
    assert!(aliasComplex.stderrText().contains("仅支持单条简单命令"));

    let readEof = engine.executeLine("read x");
    assert_eq!(readEof.exitCode, 1);

    let readResult = engine.executeLine("echo \"hello world\" | read x y; echo \"$x/$y\"");
    assert!(readResult.succeeded());
    assert_eq!(readResult.stdoutText(), "hello/world\n");

    let echoResult = engine.executeLine("echo -n hi; echo; echo");
    assert!(echoResult.succeeded());
    assert_eq!(echoResult.stdoutText(), "hi\n\n");

    let statusResult = engine.executeLine(": ; true ; false ; echo $?");
    assert!(statusResult.succeeded());
    assert_eq!(statusResult.stdoutText(), "1\n");

    let exitResult = engine.executeLine("exit 7; echo never");
    assert_eq!(exitResult.exitCode, 7);
    assert!(exitResult.exitRequested);
    assert!(engine.isExitRequested());
    assert_eq!(exitResult.stdoutText(), "");

    let afterExit = engine.executeLine("echo again");
    assert!(afterExit.succeeded());
    assert!(!afterExit.exitRequested);
    assert!(!engine.isExitRequested());
    assert_eq!(afterExit.stdoutText(), "again\n");

    let badExit = engine.executeLine("exit nope");
    assert_eq!(badExit.exitCode, 2);
    assert!(!badExit.exitRequested);

    assert!(engine
        .prompt()
        .contains(&canonicalSub.display().to_string()));
    cleanup(&dir);
}

#[test]
fn historyAndScriptMode() {
    let dir = tempDir("history");
    let mut engine = newEngine(
        fakeApi::new(),
        shellPolicyConfig::default(),
        fakeRunner::new(),
        &dir,
    );

    let scriptResult = engine.executeScript("echo one\necho two\n");
    assert!(scriptResult.succeeded());
    assert_eq!(scriptResult.stdoutText(), "one\ntwo\n");
    assert!(engine.session().history.is_empty());

    engine.executeLine("echo one");
    engine.executeLine("echo two");
    let historyResult = engine.executeLine("history");
    assert!(historyResult.succeeded());
    let text = historyResult.stdoutText();
    assert!(text.contains("echo one"));
    assert!(text.contains("echo two"));
    assert!(text.contains("history"));

    let clearResult = engine.executeLine("history -c");
    assert!(clearResult.succeeded());
    let afterClear = engine.executeLine("history");
    assert!(!afterClear.stdoutText().contains("echo one"));

    let parseFailure = engine.executeLine("echo 'unclosed");
    assert_eq!(parseFailure.exitCode, 2);
    assert!(parseFailure.stderrText().contains("引号未闭合"));
    assert_eq!(engine.session().lastStatus, 2);
    cleanup(&dir);
}

#[test]
fn policyIsTheSingleUnifiedGate() {
    let dir = tempDir("policy");

    let recording = recordingPolicy::new();
    let api = fakeApi::new();
    let runner = fakeRunner::new();
    let mut engine = newEngine(api.clone(), recording.clone(), runner.clone(), &dir);

    let result = engine.executeLine("A=1; repo list; echo hi; tool; > empty.txt; echo a | read b");
    assert!(result.succeeded(), "stderr={}", result.stderrText());
    assert!(dir.join("empty.txt").exists());
    let summaries = recording.summaries();
    assert_eq!(summaries.len(), 7, "summaries={summaries:?}");
    assert!(summaries
        .iter()
        .any(|line| line.starts_with("assignment:A|")));
    assert!(summaries.iter().any(|line| line.starts_with("api:")));
    assert!(summaries
        .iter()
        .any(|line| line.starts_with("builtin:echo|")));
    assert!(summaries
        .iter()
        .any(|line| line.starts_with("external:tool|")));
    assert!(summaries
        .iter()
        .any(|line| line.starts_with("redirectionOnly|")));
    assert!(summaries
        .iter()
        .any(|line| line.starts_with("builtin:read|")));
    assert_eq!(runner.invocations().len(), 1);

    let denyBuiltin = recordingPolicy::withDeny("builtin:echo");
    let deniedApi = fakeApi::new();
    let mut deniedEngine = newEngine(
        deniedApi.clone(),
        denyBuiltin.clone(),
        fakeRunner::new(),
        &dir,
    );
    let denied = deniedEngine.executeLine("echo denied > shouldNotExist.txt; repo list");
    assert!(denied.stderrText().contains("策略拒绝"));
    assert!(!dir.join("shouldNotExist.txt").exists());
    assert!(!denied.stdoutText().contains("denied"));
    assert_eq!(denied.exitCode, 0);
    assert_eq!(deniedApi.requests(), vec!["listRepos".to_string()]);
    assert_eq!(denyBuiltin.summaries().len(), 2);

    let denyExternal = recordingPolicy::withDeny("external:tool");
    let deniedRunner = fakeRunner::new();
    let mut externalEngine = newEngine(fakeApi::new(), denyExternal, deniedRunner.clone(), &dir);
    let externalDenied = externalEngine.executeLine("tool");
    assert_eq!(externalDenied.exitCode, 126);
    assert!(externalDenied.stderrText().contains("策略拒绝"));
    assert!(deniedRunner.invocations().is_empty());
    cleanup(&dir);
}

#[test]
fn cooperativeCancellation() {
    let dir = tempDir("cancel");
    let policy = shellPolicyConfig::default().withExternalPrograms(["cancelNow"]);
    let runner = fakeRunner::new();
    let mut engine = newEngine(fakeApi::new(), policy, runner.clone(), &dir);

    let result = engine.executeLine("echo before; cancelNow; echo never");
    assert!(result.cancelled);
    assert_eq!(result.exitCode, 130);
    assert!(result.stdoutText().starts_with("before\n"));
    assert!(!result.stdoutText().contains("never"));
    assert_eq!(runner.invocations().len(), 1);

    let afterReset = engine.executeLine("echo after");
    assert!(!afterReset.cancelled);
    assert_eq!(afterReset.exitCode, 0);
    assert_eq!(afterReset.stdoutText(), "after\n");

    let cancelHandle = engine.cancelHandle();
    assert!(!cancelHandle.isCancelled());
    cleanup(&dir);
}

#[test]
#[cfg(unix)]
fn osRunnerExecutesAndMapsStatus() {
    let dir = tempDir("osRunner");
    let runner =
        osCommandRunner::run as fn(&externalInvocation<'_>) -> Result<externalResult, shellError>;
    let token = shellCancelToken::new();
    let mut environment = BTreeMap::new();
    environment.insert("TEST_FLAG".to_string(), "yes".to_string());
    let args = vec![
        "-c".to_string(),
        "printf out; printf err >&2; test \"$TEST_FLAG\" = yes; exit 5".to_string(),
    ];
    let invocation = externalInvocation {
        program: "/bin/sh",
        args: &args,
        cwd: &dir,
        environment: &environment,
        stdin: b"ignored",
        cancel: &token,
    };
    let result = runner.run(&invocation).unwrap();
    assert_eq!(result.stdout, b"out".to_vec());
    assert_eq!(result.stderr, b"err".to_vec());
    assert_eq!(result.exitCode, 5);

    token.cancel();
    let cancelled = runner.run(&invocation).unwrap();
    assert_eq!(cancelled.exitCode, 130);
    assert!(String::from_utf8_lossy(&cancelled.stderr).contains("中断"));
    cleanup(&dir);
}

struct unreadableChunkManager {
    inner: lslaNoe::module::Core::Infru::mapper::sqliteChunkManager,
    targetHash: String,
}

impl chunkManagerPort for unreadableChunkManager {
    fn writeChunk(
        &self,
        repoId: i64,
        chunkHash: &str,
        content: &[u8],
    ) -> lslaNoe::error::result<()> {
        chunkManagerPort::writeChunk(&self.inner, repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> lslaNoe::error::result<Vec<u8>> {
        if chunkHash == self.targetHash {
            return Err(lslaNoe::error::error::illegalStateOf("模拟块读取失败"));
        }
        chunkManagerPort::readChunk(&self.inner, repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> lslaNoe::error::result<()> {
        chunkManagerPort::insertChunk(&self.inner, repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(
        &self,
        repo: &lslaNoe::module::Core::domain::repository::repo::repo,
    ) -> lslaNoe::error::result<()> {
        chunkManagerPort::saveForCleanHeadLessChunk(&self.inner, repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> lslaNoe::error::result<()> {
        chunkManagerPort::removeRepoChunks(&self.inner, repoId)
    }

    fn listHashesFor(
        &self,
        repoId: i64,
    ) -> lslaNoe::error::result<std::collections::HashSet<String>> {
        chunkManagerPort::listHashesFor(&self.inner, repoId)
    }

    fn bytesOfRepo(
        &self,
        repoId: i64,
    ) -> lslaNoe::error::result<std::collections::HashMap<String, Vec<u8>>> {
        chunkManagerPort::bytesOfRepo(&self.inner, repoId)
    }
}

fn sqliteState(
    runtime: &lslaNoe::module::Core::Infru::mapper::sqliteRuntime,
    repoId: i64,
) -> (
    Vec<i64>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<(String, Vec<u8>)>,
) {
    use lslaNoe::module::Core::domain::mapper::chunkManager as chunkManagerPort;
    use lslaNoe::module::Core::domain::mapper::queryMapper as queryMapperPort;

    let mut versions = runtime.mapper.listVersionIds(repoId).unwrap();
    versions.sort();
    let mut referenced: Vec<String> = runtime
        .mapper
        .listReferencedChunkHashes(repoId, None)
        .unwrap()
        .into_iter()
        .collect();
    referenced.sort();
    let mut ledger: Vec<String> = runtime
        .mapper
        .listLedgerChunkHashes(repoId)
        .unwrap()
        .into_iter()
        .collect();
    ledger.sort();
    let mut stored: Vec<String> = runtime
        .chunkManager
        .listHashesFor(repoId)
        .unwrap()
        .into_iter()
        .collect();
    stored.sort();
    let mut bytes: Vec<(String, Vec<u8>)> = runtime
        .chunkManager
        .bytesOfRepo(repoId)
        .unwrap()
        .into_iter()
        .collect();
    bytes.sort_by(|left, right| left.0.cmp(&right.0));
    (versions, referenced, ledger, stored, bytes)
}

fn assertVerifyReadOnly<A: apiOperations>(
    engine: &mut shellEngine<A>,
    runtime: &lslaNoe::module::Core::Infru::mapper::sqliteRuntime,
    repoId: i64,
    source: &str,
) -> shellRunResult {
    let before = sqliteState(runtime, repoId);
    let result = engine.executeLine(source);
    assert_eq!(
        sqliteState(runtime, repoId),
        before,
        "verify 不应写入数据库 : {source}"
    );
    result
}

#[test]
fn verifyCommandsWorkWithRealApiAndSqlite() {
    use crate::API::apiService;
    use lslaNoe::module::Core::domain::mapper::chunkManager as chunkManagerPort;
    use lslaNoe::module::Core::Infru::hash::chunkHashes;
    use lslaNoe::module::Core::Infru::mapper::sqliteRuntime;
    use lslaNoe::module::Core::Infru::system::appPaths::{appPaths, pathProfile};

    let dir = tempDir("verifySqlite");
    let root = dir.join("root");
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
    let runtime = sqliteRuntime::open(&paths).unwrap();
    let makeService = || {
        apiService::withRepoLock(
            runtime.mapper.clone(),
            runtime.mapper.clone(),
            runtime.chunkManager.clone(),
            paths.tempChunkRoot.clone(),
        )
    };
    let recording = recordingPolicy::new();
    let runner = fakeRunner::new();
    let mut engine =
        shellEngine::withPolicyAndRunner(makeService(), recording.clone(), runner.clone());

    let target1 = root.join("target1");
    fs::create_dir_all(&target1).unwrap();
    fs::write(target1.join("shared.txt"), b"shared content").unwrap();
    let generated = engine.executeLine(&format!(
        "repo generate {} --no-auto; repo backUp 1",
        target1.display()
    ));
    assert!(generated.succeeded(), "stderr={}", generated.stderrText());
    assert!(generated.stdoutText().contains("仓库已创建 : repoId=1"));
    assert!(generated
        .stdoutText()
        .contains("备份完成 : repoId=1, versionId=1"));
    fs::write(target1.join("only_v2.txt"), b"only in v2").unwrap();
    assert!(engine.executeLine("repo backUp 1").succeeded());

    let healthy = assertVerifyReadOnly(
        &mut engine,
        &runtime,
        1,
        "repo verify 1; version verify 1; version verify 2",
    );
    assert!(healthy.succeeded(), "stderr={}", healthy.stderrText());
    assert!(healthy.stderrText().is_empty());
    assert_eq!(
        healthy.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 1\n",
            "  checked\n",
            "  status: healthy\n",
            "  versions: 2  damagedVersions: 0\n",
            "  repoChunks: 2  damagedChunks: 0\n",
            "  versions: {}\n",
            "}\n",
            "{\n",
            "  versionId: 1  repoId: 1  checked\n",
            "  status: healthy\n",
            "  versionChunks: 1  damagedChunks: 0\n",
            "  files: {}\n",
            "}\n",
            "{\n",
            "  versionId: 2  repoId: 1  checked\n",
            "  status: healthy\n",
            "  versionChunks: 2  damagedChunks: 0\n",
            "  files: {}\n",
            "}\n",
        )
    );

    runtime
        .chunkManager
        .writeChunk(1, "shell-orphan-chunk", b"orphan payload")
        .unwrap();
    let orphan = assertVerifyReadOnly(&mut engine, &runtime, 1, "repo verify 1");
    assert!(orphan.succeeded(), "stderr={}", orphan.stderrText());
    assert!(orphan.stderrText().is_empty());
    assert_eq!(
        orphan.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 1\n",
            "  checked\n",
            "  status: healthy\n",
            "  versions: 2  damagedVersions: 0\n",
            "  repoChunks: 2  damagedChunks: 0\n",
            "  versions: {}\n",
            "}\n",
        )
    );

    let target2 = root.join("target2");
    fs::create_dir_all(&target2).unwrap();
    fs::write(target2.join("preseed.txt"), b"pre-seed content").unwrap();
    assert!(engine
        .executeLine(&format!("repo generate {} --no-auto", target2.display()))
        .succeeded());
    let sharedHash = chunkHashes::sha256(b"pre-seed content");
    runtime
        .chunkManager
        .writeChunk(2, &sharedHash, b"tampered content")
        .unwrap();
    assert!(engine.executeLine("repo backUp 2").succeeded());

    let tampered =
        assertVerifyReadOnly(&mut engine, &runtime, 2, "repo verify 2; version verify 3");
    assert!(tampered.succeeded(), "stderr={}", tampered.stderrText());
    assert!(tampered.stderrText().is_empty());
    assert_eq!(
        tampered.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 2\n",
            "  checked\n",
            "  status: damaged\n",
            "  versions: 1  damagedVersions: 1\n",
            "  repoChunks: 1  damagedChunks: 1\n",
            "  versions: {\n",
            "    versionId: 3  versionChunks: 1  damagedChunks: 1\n",
            "    files: {\n",
            "      file: preseed.txt  fileChunks: 1  damagedChunks: 1\n",
            "    }\n",
            "  }\n",
            "}\n",
            "{\n",
            "  versionId: 3  repoId: 2  checked\n",
            "  status: damaged\n",
            "  versionChunks: 1  damagedChunks: 1\n",
            "  files: {\n",
            "    file: preseed.txt  fileChunks: 1  damagedChunks: 1\n",
            "  }\n",
            "}\n",
        )
    );

    runtime.chunkManager.removeRepoChunks(1).unwrap();
    let missing = assertVerifyReadOnly(&mut engine, &runtime, 1, "repo verify 1; version verify 1");
    assert!(missing.succeeded(), "stderr={}", missing.stderrText());
    assert!(missing.stderrText().is_empty());
    assert_eq!(
        missing.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 1\n",
            "  checked\n",
            "  status: damaged\n",
            "  versions: 2  damagedVersions: 2\n",
            "  repoChunks: 2  damagedChunks: 2\n",
            "  versions: {\n",
            "    versionId: 1  versionChunks: 1  damagedChunks: 1\n",
            "    files: {\n",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1\n",
            "    }\n",
            "    versionId: 2  versionChunks: 2  damagedChunks: 2\n",
            "    files: {\n",
            "      file: only_v2.txt  fileChunks: 1  damagedChunks: 1\n",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1\n",
            "    }\n",
            "  }\n",
            "}\n",
            "{\n",
            "  versionId: 1  repoId: 1  checked\n",
            "  status: damaged\n",
            "  versionChunks: 1  damagedChunks: 1\n",
            "  files: {\n",
            "    file: shared.txt  fileChunks: 1  damagedChunks: 1\n",
            "  }\n",
            "}\n",
        )
    );

    let target3 = root.join("target3");
    fs::create_dir_all(&target3).unwrap();
    fs::write(target3.join("a.txt"), b"identical payload").unwrap();
    fs::write(target3.join("b.txt"), b"identical payload").unwrap();
    let created3 = engine.executeLine(&format!(
        "repo generate {} --no-auto; repo backUp 3",
        target3.display()
    ));
    assert!(created3.succeeded(), "stderr={}", created3.stderrText());
    let sharedHealthy =
        assertVerifyReadOnly(&mut engine, &runtime, 3, "repo verify 3; version verify 4");
    assert!(
        sharedHealthy.succeeded(),
        "stderr={}",
        sharedHealthy.stderrText()
    );
    assert!(sharedHealthy.stderrText().is_empty());
    assert_eq!(
        sharedHealthy.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 3\n",
            "  checked\n",
            "  status: healthy\n",
            "  versions: 1  damagedVersions: 0\n",
            "  repoChunks: 1  damagedChunks: 0\n",
            "  versions: {}\n",
            "}\n",
            "{\n",
            "  versionId: 4  repoId: 3  checked\n",
            "  status: healthy\n",
            "  versionChunks: 1  damagedChunks: 0\n",
            "  files: {}\n",
            "}\n",
        )
    );

    runtime.chunkManager.removeRepoChunks(3).unwrap();
    let sharedMissing =
        assertVerifyReadOnly(&mut engine, &runtime, 3, "repo verify 3; version verify 4");
    assert!(
        sharedMissing.succeeded(),
        "stderr={}",
        sharedMissing.stderrText()
    );
    assert!(sharedMissing.stderrText().is_empty());
    assert_eq!(
        sharedMissing.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 3\n",
            "  checked\n",
            "  status: damaged\n",
            "  versions: 1  damagedVersions: 1\n",
            "  repoChunks: 1  damagedChunks: 1\n",
            "  versions: {\n",
            "    versionId: 4  versionChunks: 1  damagedChunks: 1\n",
            "    files: {\n",
            "      file: a.txt  fileChunks: 1  damagedChunks: 1\n",
            "      file: b.txt  fileChunks: 1  damagedChunks: 1\n",
            "    }\n",
            "  }\n",
            "}\n",
            "{\n",
            "  versionId: 4  repoId: 3  checked\n",
            "  status: damaged\n",
            "  versionChunks: 1  damagedChunks: 1\n",
            "  files: {\n",
            "    file: a.txt  fileChunks: 1  damagedChunks: 1\n",
            "    file: b.txt  fileChunks: 1  damagedChunks: 1\n",
            "  }\n",
            "}\n",
        )
    );

    for (source, message) in [
        ("repo verify 999", "没有这个仓库 : 999"),
        ("version verify 999", "没有这个版本 : 999"),
    ] {
        let result = assertVerifyReadOnly(&mut engine, &runtime, 1, source);
        assert_eq!(result.exitCode, 2, "source={source}");
        assert!(result.stdoutText().is_empty(), "source={source}");
        assert!(
            result.stderrText().contains("illegalArgument"),
            "source={source}"
        );
        assert!(result.stderrText().contains(message), "source={source}");
    }

    let policyBefore = recording.summaries().len();
    for source in [
        "repo verify",
        "version verify abc",
        "repo verify 1 2",
        "version verify 1 extra",
    ] {
        let result = engine.executeLine(source);
        assert_eq!(result.exitCode, 2, "source={source}");
        assert!(result.stdoutText().is_empty(), "source={source}");
        assert!(
            result.stderrText().contains("parseError"),
            "source={source}"
        );
    }
    assert_eq!(recording.summaries().len(), policyBefore);
    assert!(runner.invocations().is_empty());

    for (denyTarget, source) in [
        ("api:verifyRepo", "repo verify 1"),
        ("api:verifyVersion", "version verify 1"),
    ] {
        let policy = recordingPolicy::withDeny(denyTarget);
        let mut deniedEngine =
            shellEngine::withPolicyAndRunner(makeService(), policy.clone(), fakeRunner::new());
        let denied = assertVerifyReadOnly(&mut deniedEngine, &runtime, 1, source);
        assert_eq!(denied.exitCode, 126, "denyTarget={denyTarget}");
        assert!(denied.stdoutText().is_empty(), "denyTarget={denyTarget}");
        assert!(
            denied.stderrText().contains("策略拒绝"),
            "denyTarget={denyTarget}"
        );
        assert_eq!(policy.summaries().len(), 1, "denyTarget={denyTarget}");
        assert!(
            policy.summaries()[0].contains(denyTarget),
            "denyTarget={denyTarget}"
        );
    }
    cleanup(&dir);
}

#[test]
fn verifyCommandsHandleEmptyFileUnreadableChunkAndRecovery() {
    use crate::API::apiService;
    use lslaNoe::module::Core::applicationService::lock::repoLockManager;
    use lslaNoe::module::Core::Infru::hash::chunkHashes;
    use lslaNoe::module::Core::Infru::mapper::sqliteRuntime;
    use lslaNoe::module::Core::Infru::system::appPaths::{appPaths, pathProfile};

    let dir = tempDir("verifyEdgesSqlite");
    let root = dir.join("root");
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
    let runtime = sqliteRuntime::open(&paths).unwrap();
    let makeService = || {
        apiService::withRepoLock(
            runtime.mapper.clone(),
            runtime.mapper.clone(),
            runtime.chunkManager.clone(),
            paths.tempChunkRoot.clone(),
        )
    };
    let mut engine =
        shellEngine::withPolicyAndRunner(makeService(), recordingPolicy::new(), fakeRunner::new());

    let target1 = root.join("target1");
    fs::create_dir_all(&target1).unwrap();
    fs::write(target1.join("empty.txt"), b"").unwrap();
    assert!(engine
        .executeLine(&format!(
            "repo generate {} --no-auto; repo backUp 1",
            target1.display()
        ))
        .succeeded());
    let empty = assertVerifyReadOnly(&mut engine, &runtime, 1, "repo verify 1; version verify 1");
    assert!(empty.succeeded(), "stderr={}", empty.stderrText());
    assert!(empty.stderrText().is_empty());
    assert_eq!(
        empty.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 1\n",
            "  checked\n",
            "  status: healthy\n",
            "  versions: 1  damagedVersions: 0\n",
            "  repoChunks: 0  damagedChunks: 0\n",
            "  versions: {}\n",
            "}\n",
            "{\n",
            "  versionId: 1  repoId: 1  checked\n",
            "  status: healthy\n",
            "  versionChunks: 0  damagedChunks: 0\n",
            "  files: {}\n",
            "}\n",
        )
    );

    let target2 = root.join("target2");
    fs::create_dir_all(&target2).unwrap();
    let payload = b"recovery payload\n";
    fs::write(target2.join("data.txt"), payload).unwrap();
    assert!(engine
        .executeLine(&format!(
            "repo generate {} --no-auto; repo backUp 2",
            target2.display()
        ))
        .succeeded());
    let payloadHash = chunkHashes::sha256(payload);
    let healthy = assertVerifyReadOnly(&mut engine, &runtime, 2, "repo verify 2; version verify 2");
    assert!(healthy.succeeded(), "stderr={}", healthy.stderrText());
    assert!(healthy.stderrText().is_empty());
    assert_eq!(
        healthy.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 2\n",
            "  checked\n",
            "  status: healthy\n",
            "  versions: 1  damagedVersions: 0\n",
            "  repoChunks: 1  damagedChunks: 0\n",
            "  versions: {}\n",
            "}\n",
            "{\n",
            "  versionId: 2  repoId: 2  checked\n",
            "  status: healthy\n",
            "  versionChunks: 1  damagedChunks: 0\n",
            "  files: {}\n",
            "}\n",
        )
    );

    let unreadableService = apiService::new(
        runtime.mapper.clone(),
        runtime.mapper.clone(),
        unreadableChunkManager {
            inner: runtime.chunkManager.clone(),
            targetHash: payloadHash.clone(),
        },
        repoLockManager::new(),
        paths.tempChunkRoot.clone(),
    );
    let mut unreadableEngine = shellEngine::withPolicyAndRunner(
        unreadableService,
        recordingPolicy::new(),
        fakeRunner::new(),
    );
    let unreadable = assertVerifyReadOnly(
        &mut unreadableEngine,
        &runtime,
        2,
        "repo verify 2; version verify 2",
    );
    assert!(unreadable.succeeded(), "stderr={}", unreadable.stderrText());
    assert!(unreadable.stderrText().is_empty());
    assert_eq!(
        unreadable.stdoutText(),
        concat!(
            "{\n",
            "  repoId: 2\n",
            "  checked\n",
            "  status: damaged\n",
            "  versions: 1  damagedVersions: 1\n",
            "  repoChunks: 1  damagedChunks: 1\n",
            "  versions: {\n",
            "    versionId: 2  versionChunks: 1  damagedChunks: 1\n",
            "    files: {\n",
            "      file: data.txt  fileChunks: 1  damagedChunks: 1\n",
            "    }\n",
            "  }\n",
            "}\n",
            "{\n",
            "  versionId: 2  repoId: 2  checked\n",
            "  status: damaged\n",
            "  versionChunks: 1  damagedChunks: 1\n",
            "  files: {\n",
            "    file: data.txt  fileChunks: 1  damagedChunks: 1\n",
            "  }\n",
            "}\n",
        )
    );
    for leaked in [
        payloadHash.as_str(),
        "[unreadable]",
        "[missing]",
        "[hashMismatch]",
        "模拟块读取失败",
        "检验通过",
        "检验失败",
        "[]",
    ] {
        assert!(!unreadable.stdoutText().contains(leaked), "leaked={leaked}");
    }
    let isolated = assertVerifyReadOnly(&mut unreadableEngine, &runtime, 1, "repo verify 1");
    assert!(isolated.succeeded(), "stderr={}", isolated.stderrText());
    assert!(isolated.stdoutText().contains("status: healthy"));

    runtime.chunkManager.removeRepoChunks(2).unwrap();
    let missing = assertVerifyReadOnly(&mut engine, &runtime, 2, "repo verify 2");
    assert!(missing.succeeded(), "stderr={}", missing.stderrText());
    assert!(missing.stdoutText().contains("status: damaged"));
    assert!(!missing.stdoutText().contains(payloadHash.as_str()));

    runtime
        .chunkManager
        .writeChunk(2, &payloadHash, payload)
        .unwrap();
    let recovered =
        assertVerifyReadOnly(&mut engine, &runtime, 2, "repo verify 2; version verify 2");
    assert!(recovered.succeeded(), "stderr={}", recovered.stderrText());
    assert!(recovered.stderrText().is_empty());
    assert_eq!(recovered.stdoutText(), healthy.stdoutText());
    cleanup(&dir);
}
