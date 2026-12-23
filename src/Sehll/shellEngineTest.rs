use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::API::{apiError, apiErrorCode, apiOperations, apiRequest, apiResponse, apiResult};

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
    assert!(help.stdoutText().contains("auto status"));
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
