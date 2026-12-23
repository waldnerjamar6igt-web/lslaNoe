use std::sync::Arc;

use super::shellCancelToken;
use super::shellError;
use super::shellExecutor;
use super::shellParser;
use super::shellPolicy;
use super::shellPolicyConfig;
use super::shellRunResult;
use super::shellSession;
use super::{externalCommandRunner, externalInvocation, externalResult, osCommandRunner};
use crate::API::apiOperations;

/* 内嵌 Shell 引擎：组合 API 抽象层、安全策略、外部命令执行器与进程内会话状态。
每次 executeLine/executeScript 都在当前进程内同步完成解析、策略判定与执行；
会话对象、取消令牌与核心逻辑共享同一进程生命周期。 */
pub struct shellEngine<A: apiOperations> {
    api: A,
    policy: Arc<dyn shellPolicy>,
    runner: Arc<dyn externalCommandRunner>,
    session: shellSession,
    cancel: shellCancelToken,
    exitRequested: bool,
}

impl<A: apiOperations> shellEngine<A> {
    /* 使用指定会话、策略与外部执行器构造引擎。 */
    pub fn withSession(
        api: A,
        policy: Arc<dyn shellPolicy>,
        runner: Arc<dyn externalCommandRunner>,
        session: shellSession,
    ) -> Self {
        Self {
            api,
            policy,
            runner,
            session,
            cancel: shellCancelToken::new(),
            exitRequested: false,
        }
    }

    /* 新建隔离会话的引擎；策略/执行器以共享 trait object 注入。 */
    pub fn new(
        api: A,
        policy: Arc<dyn shellPolicy>,
        runner: Arc<dyn externalCommandRunner>,
    ) -> Self {
        Self::withSession(api, policy, runner, shellSession::new())
    }

    /* 安全默认策略：允许内建命令、API 指令与变量赋值，禁止外部进程与文件重定向。 */
    pub fn withDefaultPolicy(api: A) -> Self {
        Self::withPolicy(api, shellPolicyConfig::default())
    }

    /* 使用具体策略实现与默认 OS 外部执行器构造引擎。 */
    pub fn withPolicy<P: shellPolicy + 'static>(api: A, policy: P) -> Self {
        Self::new(
            api,
            Arc::new(policy),
            Arc::new(
                osCommandRunner::run
                    as fn(&externalInvocation<'_>) -> Result<externalResult, shellError>,
            ),
        )
    }

    /* 使用具体策略与具体外部执行器构造引擎（便于测试/沙箱注入）。 */
    pub fn withPolicyAndRunner<P, R>(api: A, policy: P, runner: R) -> Self
    where
        P: shellPolicy + 'static,
        R: externalCommandRunner + 'static,
    {
        Self::new(api, Arc::new(policy), Arc::new(runner))
    }

    /* 借用当前会话状态。 */
    pub fn session(&self) -> &shellSession {
        &self.session
    }

    /* 可变借用当前会话状态（供宿主读取/注入外部状态）。 */
    pub fn sessionMut(&mut self) -> &mut shellSession {
        &mut self.session
    }

    /* 借用在位 API 操作层（便于宿主监控或复用端口）。 */
    pub fn api(&self) -> &A {
        &self.api
    }

    /* 可变借用在位 API 操作层。 */
    pub fn apiMut(&mut self) -> &mut A {
        &mut self.api
    }

    /* 取得可跨线程触发的中断令牌句柄。 */
    pub fn cancelHandle(&self) -> shellCancelToken {
        self.cancel.clone()
    }

    /* 生成简单交互提示符文本，含当前会话工作目录。 */
    pub fn prompt(&self) -> String {
        format!("lslaNoe [{}]> ", self.session.cwd.display())
    }

    /* 上一次执行是否请求结束会话（exit 内建命令触发）。 */
    pub fn isExitRequested(&self) -> bool {
        self.exitRequested
    }

    /* 清除退出请求标志，供宿主复用引擎继续交互。 */
    pub fn resetExitRequested(&mut self) {
        self.exitRequested = false;
    }

    /* 执行一行交互输入：记录非空历史后解析执行。
    解析失败返回退出码 2，不产生任何命令副作用。 */
    pub fn executeLine(&mut self, line: &str) -> shellRunResult {
        if !line.trim().is_empty() {
            self.session.recordHistory(line);
        }
        self.executeSource(line)
    }

    /* 执行一段脚本（不写入交互历史）；多行脚本按换行分隔列表项。 */
    pub fn executeScript(&mut self, script: &str) -> shellRunResult {
        self.executeSource(script)
    }

    fn executeSource(&mut self, source: &str) -> shellRunResult {
        self.cancel.reset();
        self.exitRequested = false;

        match shellParser::parse(source) {
            Err(error) => {
                self.session.lastStatus = 2;
                shellRunResult {
                    stdout: Vec::new(),
                    stderr: format!("shell: {error}\n").into_bytes(),
                    exitCode: 2,
                    exitRequested: false,
                    cancelled: false,
                }
            }
            Ok(script) => {
                let result = shellExecutor::run(
                    &mut self.api,
                    &mut self.session,
                    self.policy.as_ref(),
                    self.runner.as_ref(),
                    &self.cancel,
                    &script,
                );
                self.exitRequested = result.exitRequested;
                result
            }
        }
    }
}
