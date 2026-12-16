use std::collections::BTreeSet;

use super::shellBuiltins;
use super::shellCancelToken;
use super::shellExpansion;
use super::shellParser;
use super::shellSession;
use super::{
    externalCommandRunner, externalInvocation, policyDecision, policyRequest, resolvedRedirection,
    resolvedRedirectionKind, shellAndOr, shellAndOrOperator, shellCommandKind, shellPipeline,
    shellPolicy, shellRedirectionEngine, shellRedirectionOp, shellScript, shellSimpleCommand,
};
use crate::API::{apiError, apiErrorCode, apiOperations, apiPresenter, commandParser};

/* Shell 单次执行结果：字节流输出、退出状态与会话控制标志。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct shellRunResult {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exitCode: i32,
    pub exitRequested: bool,
    pub cancelled: bool,
}

impl shellRunResult {
    /* 以 UTF-8 有损方式转换标准输出文本。 */
    pub fn stdoutText(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /* 以 UTF-8 有损方式转换标准错误文本。 */
    pub fn stderrText(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }

    /* 退出码是否表示成功。 */
    pub fn succeeded(&self) -> bool {
        self.exitCode == 0
    }
}

/* 单条命令/管道/条件链的内部输出累积。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct commandOutput {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    exitCode: i32,
}

impl commandOutput {
    fn failure(message: impl Into<String>, exitCode: i32) -> Self {
        let mut text = message.into();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Self {
            stdout: Vec::new(),
            stderr: text.into_bytes(),
            exitCode,
        }
    }
}

/* 执行器门面：引擎每次调用创建临时上下文，全部状态仍写回传入的 session。 */
pub struct shellExecutor;

impl shellExecutor {
    pub fn run<A: apiOperations>(
        api: &mut A,
        session: &mut shellSession,
        policy: &dyn shellPolicy,
        runner: &dyn externalCommandRunner,
        cancel: &shellCancelToken,
        script: &shellScript,
    ) -> shellRunResult {
        let mut context = executionContext {
            api,
            session,
            policy,
            runner,
            cancel,
            exitRequested: false,
            cancelled: false,
        };
        let output = context.executeList(&script.items);
        shellRunResult {
            stdout: output.stdout,
            stderr: output.stderr,
            exitCode: output.exitCode,
            exitRequested: context.exitRequested,
            cancelled: context.cancelled,
        }
    }
}

struct executionContext<'a, A: apiOperations> {
    api: &'a mut A,
    session: &'a mut shellSession,
    policy: &'a dyn shellPolicy,
    runner: &'a dyn externalCommandRunner,
    cancel: &'a shellCancelToken,
    exitRequested: bool,
    cancelled: bool,
}

impl<'a, A: apiOperations> executionContext<'a, A> {
    /* 列表按顺序执行；分号/换行分隔，前一条失败不影响后一条。 */
    fn executeList(&mut self, items: &[shellAndOr]) -> commandOutput {
        let mut combined = commandOutput::default();

        for item in items {
            if self.exitRequested {
                break;
            }
            if let Some(interrupted) = self.interruptionOutput() {
                combined.stdout.extend(interrupted.stdout);
                combined.stderr.extend(interrupted.stderr);
                combined.exitCode = interrupted.exitCode;
                break;
            }

            let output = self.executeAndOr(item);
            combined.stdout.extend(output.stdout);
            combined.stderr.extend(output.stderr);
            combined.exitCode = output.exitCode;
            self.session.lastStatus = combined.exitCode;

            if self.exitRequested || self.cancelled {
                break;
            }
        }

        combined
    }

    /* 条件链按 && / || 决定是否执行后续管道，输出与退出码按实际执行顺序累积。 */
    fn executeAndOr(&mut self, chain: &shellAndOr) -> commandOutput {
        let mut combined = self.executePipeline(&chain.first);

        for branch in &chain.rest {
            if self.exitRequested || self.cancelled {
                break;
            }
            if let Some(interrupted) = self.interruptionOutput() {
                combined.stdout.extend(interrupted.stdout);
                combined.stderr.extend(interrupted.stderr);
                combined.exitCode = interrupted.exitCode;
                break;
            }

            let shouldRun = match branch.operator {
                shellAndOrOperator::andIf => combined.exitCode == 0,
                shellAndOrOperator::orIf => combined.exitCode != 0,
            };
            if shouldRun {
                let output = self.executePipeline(&branch.pipeline);
                combined.stdout.extend(output.stdout);
                combined.stderr.extend(output.stderr);
                combined.exitCode = output.exitCode;
                self.session.lastStatus = combined.exitCode;
            }
        }

        combined
    }

    /* 管道阶段顺序执行：前一阶段 stdout 作为后一阶段 stdin，stderr 汇入管道错误输出；
    最后阶段退出码作为管道退出码（可被前置 ! 取反）。 */
    fn executePipeline(&mut self, pipeline: &shellPipeline) -> commandOutput {
        let mut stdin = Vec::new();
        let mut lastStdout = Vec::new();
        let mut stderrTotal = Vec::new();
        let mut lastCode = 0;

        for (index, command) in pipeline.commands.iter().enumerate() {
            if self.exitRequested || self.cancelled {
                break;
            }
            if let Some(interrupted) = self.interruptionOutput() {
                lastStdout = Vec::new();
                stderrTotal.extend(interrupted.stderr);
                lastCode = interrupted.exitCode;
                break;
            }

            let stageStdin = std::mem::take(&mut stdin);
            let stage = self.executeSimple(command, stageStdin);
            stderrTotal.extend(stage.stderr);
            lastCode = stage.exitCode;
            if self.cancel.isCancelled() {
                self.cancelled = true;
            }

            if index + 1 == pipeline.commands.len() {
                lastStdout = stage.stdout;
            } else {
                stdin = stage.stdout;
            }

            if self.exitRequested || self.cancelled {
                break;
            }
        }

        if pipeline.negated && !self.exitRequested && !self.cancelled {
            lastCode = if lastCode == 0 { 1 } else { 0 };
        }

        commandOutput {
            stdout: lastStdout,
            stderr: stderrTotal,
            exitCode: lastCode,
        }
    }

    /* 简单命令唯一执行入口：
    别名展开 → 纯展开 → 归类 → 唯一策略判定 → 重定向准备 → 分发 → 输出路由。 */
    fn executeSimple(
        &mut self,
        command: &shellSimpleCommand,
        initialStdin: Vec<u8>,
    ) -> commandOutput {
        if let Some(interrupted) = self.interruptionOutput() {
            return interrupted;
        }

        let expandedCommand = match self.expandAliasCommand(command) {
            Ok(expanded) => expanded,
            Err(message) => {
                return commandOutput::failure(format!("shell: 别名展开失败 : {message}"), 1);
            }
        };

        let mut assignments = Vec::new();
        for assignment in &expandedCommand.assignments {
            let value = shellExpansion::expandWordSingle(&assignment.value, self.session);
            assignments.push((assignment.name.clone(), value));
        }

        let mut words = Vec::new();
        for word in &expandedCommand.words {
            words.extend(shellExpansion::expandWordFields(word, self.session));
        }

        let mut resolved = Vec::new();
        for redirection in &expandedCommand.redirections {
            let target = shellExpansion::expandWordSingle(&redirection.target, self.session);
            let kind = match redirection.operator {
                shellRedirectionOp::read => {
                    if target.is_empty() {
                        return commandOutput::failure("shell: 重定向目标为空", 1);
                    }
                    resolvedRedirectionKind::read
                }
                shellRedirectionOp::write => {
                    if target.is_empty() {
                        return commandOutput::failure("shell: 重定向目标为空", 1);
                    }
                    resolvedRedirectionKind::write
                }
                shellRedirectionOp::append => {
                    if target.is_empty() {
                        return commandOutput::failure("shell: 重定向目标为空", 1);
                    }
                    resolvedRedirectionKind::append
                }
                shellRedirectionOp::duplicateOutput => {
                    if !matches!(target.as_str(), "1" | "2" | "-") {
                        return commandOutput::failure(
                            format!("shell: 复制重定向目标仅支持 1、2、- : {target}"),
                            1,
                        );
                    }
                    resolvedRedirectionKind::duplicateOutput
                }
            };
            resolved.push(resolvedRedirection {
                fd: redirection.fd,
                kind,
                target,
            });
        }

        let assignmentNames: Vec<String> =
            assignments.iter().map(|(name, _)| name.clone()).collect();

        let kind = if words.is_empty() {
            if !assignments.is_empty() {
                shellCommandKind::assignment {
                    names: assignmentNames.clone(),
                }
            } else {
                shellCommandKind::redirectionOnly
            }
        } else {
            let first = &words[0];
            if shellBuiltins::isBuiltin(first) {
                shellCommandKind::builtin {
                    name: first.clone(),
                }
            } else if first == "repo" || first == "version" {
                match commandParser::parseCliArgs(&words) {
                    Ok(request) => shellCommandKind::api { request },
                    Err(error) => {
                        return commandOutput {
                            stdout: Vec::new(),
                            stderr: renderApiError(&error),
                            exitCode: exitCodeForApiError(&error),
                        };
                    }
                }
            } else {
                shellCommandKind::external {
                    program: first.clone(),
                }
            }
        };

        /* 统一安全策略唯一执行点：所有有副作用的简单命令都必须经过这里一次。 */
        let request = policyRequest {
            kind: &kind,
            argv: &words,
            cwd: &self.session.cwd,
            redirections: &resolved,
            assignmentNames: &assignmentNames,
        };
        match self.policy.authorize(&request) {
            policyDecision::allow => {}
            policyDecision::deny { reason } => {
                return commandOutput::failure(format!("shell: 策略拒绝 : {reason}"), 126);
            }
        }

        let cwd = self.session.cwd.clone();
        let prepared = match shellRedirectionEngine::prepare(&cwd, initialStdin, &resolved) {
            Ok(prepared) => prepared,
            Err(message) => {
                return commandOutput::failure(format!("shell: {message}"), 1);
            }
        };

        let dispatch: (Vec<u8>, Vec<u8>, i32) = match kind {
            shellCommandKind::builtin { name } => {
                let outcome = shellBuiltins::execute(&name, &words, &prepared.stdin, self.session);
                let exitCode = match outcome.exitRequested {
                    Some(requested) => {
                        self.exitRequested = true;
                        requested
                    }
                    None => outcome.exitCode,
                };
                (outcome.stdout, outcome.stderr, exitCode)
            }
            shellCommandKind::api { request } => self.executeApi(request),
            shellCommandKind::external { program } => {
                self.executeExternal(&program, &words, &prepared.stdin, &assignments)
            }
            shellCommandKind::assignment { .. } => {
                for (name, value) in assignments {
                    self.session.applyAssignment(&name, value);
                }
                (Vec::new(), Vec::new(), 0)
            }
            shellCommandKind::redirectionOnly => (Vec::new(), Vec::new(), 0),
        };

        let routed = shellRedirectionEngine::route(prepared, dispatch.0, dispatch.1);
        let mut stderr = routed.stderr;
        let mut exitCode = dispatch.2;
        for error in routed.writeErrors {
            stderr.extend_from_slice(format!("shell: {error}\n").as_bytes());
            if exitCode == 0 {
                exitCode = 1;
            }
        }

        commandOutput {
            stdout: routed.stdout,
            stderr,
            exitCode,
        }
    }

    /* 委托 API 层统一操作契约执行写/查询用例，并复用 API 呈现器输出文本。 */
    fn executeApi(&mut self, request: crate::API::apiRequest) -> (Vec<u8>, Vec<u8>, i32) {
        match self.api.execute(request) {
            Ok(response) => {
                let lines = apiPresenter::render(&response);
                (joinLines(lines), Vec::new(), 0)
            }
            Err(error) => {
                let code = exitCodeForApiError(&error);
                (Vec::new(), renderApiError(&error), code)
            }
        }
    }

    /* 修改会话的外部命令调用：临时赋值覆盖导出环境，stdin/cwd/中断令牌一并传递。 */
    fn executeExternal(
        &self,
        program: &str,
        words: &[String],
        stdin: &[u8],
        assignments: &[(String, String)],
    ) -> (Vec<u8>, Vec<u8>, i32) {
        let mut environment = self.session.exportedValues();
        for (name, value) in assignments {
            environment.insert(name.clone(), value.clone());
        }
        let args: &[String] = if words.len() > 1 { &words[1..] } else { &[] };
        let invocation = externalInvocation {
            program,
            args,
            cwd: &self.session.cwd,
            environment: &environment,
            stdin,
            cancel: self.cancel,
        };
        match self.runner.run(&invocation) {
            Ok(result) => (result.stdout, result.stderr, result.exitCode),
            Err(error) => (
                Vec::new(),
                format!("shell: 外部命令执行失败 : {error}\n").into_bytes(),
                127,
            ),
        }
    }

    /* 展开命令词首别名；仅接受单条简单命令的别名定义，带递归与深度保护。 */
    fn expandAliasCommand(
        &self,
        command: &shellSimpleCommand,
    ) -> Result<shellSimpleCommand, String> {
        let mut current = command.clone();
        let mut seen = BTreeSet::new();
        let mut depth = 0usize;

        while let Some(firstWord) = current.words.first() {
            let name = match shellExpansion::unquotedLiteralText(firstWord) {
                Some(text) => text,
                None => break,
            };
            let replacement = match self.session.aliases.get(&name) {
                Some(value) => value.clone(),
                None => break,
            };
            if !seen.insert(name.clone()) {
                return Err(format!("别名递归 : {name}"));
            }
            if depth >= 32 {
                return Err("别名展开深度超过 32 层".to_string());
            }
            depth += 1;

            let script = shellParser::parse(&replacement)
                .map_err(|error| format!("别名 {name} 解析失败 : {error}"))?;
            let replacementCommand = extractSingleSimpleCommand(&script)
                .ok_or_else(|| format!("别名 {name} 仅支持单条简单命令"))?;

            let mut combined = shellSimpleCommand::default();
            combined
                .assignments
                .extend(current.assignments.iter().cloned());
            combined
                .assignments
                .extend(replacementCommand.assignments.iter().cloned());
            combined
                .words
                .extend(replacementCommand.words.iter().cloned());
            combined.words.extend(current.words.iter().skip(1).cloned());
            combined
                .redirections
                .extend(replacementCommand.redirections.iter().cloned());
            combined
                .redirections
                .extend(current.redirections.iter().cloned());
            current = combined;
        }

        Ok(current)
    }

    /* 协作式中断检查：首次检测到取消时产生 130 退出状态与提示。 */
    fn interruptionOutput(&mut self) -> Option<commandOutput> {
        if !self.cancel.isCancelled() {
            return None;
        }
        let first = !self.cancelled;
        self.cancelled = true;
        let mut stderr = Vec::new();
        if first {
            stderr.extend_from_slice("shell: 已中断\n".as_bytes());
        }
        Some(commandOutput {
            stdout: Vec::new(),
            stderr,
            exitCode: 130,
        })
    }
}

/* 从脚本中提取唯一的简单命令（别名替换仅允许简单命令）。 */
fn extractSingleSimpleCommand(script: &shellScript) -> Option<shellSimpleCommand> {
    if script.items.len() != 1 {
        return None;
    }
    let chain = &script.items[0];
    if !chain.rest.is_empty() {
        return None;
    }
    let pipeline = &chain.first;
    if pipeline.negated || pipeline.commands.len() != 1 {
        return None;
    }
    Some(pipeline.commands[0].clone())
}

fn joinLines(lines: Vec<String>) -> Vec<u8> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text.into_bytes()
}

fn renderApiError(error: &apiError) -> Vec<u8> {
    joinLines(apiPresenter::renderError(error))
}

fn exitCodeForApiError(error: &apiError) -> i32 {
    match error.code {
        apiErrorCode::parseError => 2,
        apiErrorCode::illegalArgument => 2,
        apiErrorCode::unsupported => 2,
        _ => 1,
    }
}
