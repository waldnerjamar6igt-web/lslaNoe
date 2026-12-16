use std::collections::BTreeSet;
use std::path::Path;

use super::resolvedRedirection;
use crate::API::apiRequest;

/* 统一安全策略看到的命令种类。所有可能产生副作用的命令都在执行前归类。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum shellCommandKind {
    builtin { name: String },
    api { request: apiRequest },
    external { program: String },
    assignment { names: Vec<String> },
    redirectionOnly,
}

impl shellCommandKind {
    /* 生成简洁摘要，便于策略日志与测试观察。 */
    pub fn summary(&self) -> String {
        match self {
            shellCommandKind::builtin { name } => format!("builtin:{name}"),
            shellCommandKind::api { request } => format!("api:{request:?}"),
            shellCommandKind::external { program } => format!("external:{program}"),
            shellCommandKind::assignment { names } => {
                format!("assignment:{}", names.join(","))
            }
            shellCommandKind::redirectionOnly => "redirectionOnly".to_string(),
        }
    }
}

/* 策略判定结果。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum policyDecision {
    allow,
    deny { reason: String },
}

/* 统一策略输入：包含完整命令种类、展开后的参数、cwd、重定向与赋值名。
策略绝不能触发新的命令执行；只做只读判定。 */
pub struct policyRequest<'a> {
    pub kind: &'a shellCommandKind,
    pub argv: &'a [String],
    pub cwd: &'a Path,
    pub redirections: &'a [resolvedRedirection],
    pub assignmentNames: &'a [String],
}

/* 统一执行点策略契约。执行器只允许在 shellExecutor::executeSimple 中调用一次。 */
pub trait shellPolicy: Send + Sync {
    fn authorize(&self, request: &policyRequest<'_>) -> policyDecision;
}

/* 可直接使用的默认策略配置，也可自实现 shellPolicy 做路径/参数级判定。 */
#[derive(Debug, Clone)]
pub struct shellPolicyConfig {
    pub allowBuiltins: bool,
    pub allowApiCommands: bool,
    pub allowExternalCommands: bool,
    pub allowRedirections: bool,
    pub allowVariableAssignments: bool,
    pub allowedExternalPrograms: Option<BTreeSet<String>>,
    pub deniedExternalPrograms: BTreeSet<String>,
    pub allowedBuiltins: Option<BTreeSet<String>>,
    pub deniedBuiltins: BTreeSet<String>,
}

impl Default for shellPolicyConfig {
    fn default() -> Self {
        Self {
            allowBuiltins: true,
            allowApiCommands: true,
            allowExternalCommands: false,
            allowRedirections: false,
            allowVariableAssignments: true,
            allowedExternalPrograms: None,
            deniedExternalPrograms: BTreeSet::new(),
            allowedBuiltins: None,
            deniedBuiltins: BTreeSet::new(),
        }
    }
}

impl shellPolicyConfig {
    /* 全部放行的可信模式。 */
    pub fn trusted() -> Self {
        Self {
            allowBuiltins: true,
            allowApiCommands: true,
            allowExternalCommands: true,
            allowRedirections: true,
            allowVariableAssignments: true,
            allowedExternalPrograms: None,
            deniedExternalPrograms: BTreeSet::new(),
            allowedBuiltins: None,
            deniedBuiltins: BTreeSet::new(),
        }
    }

    /* 显式允许外部命令并限定程序白名单（自动置 allowExternalCommands=true）。 */
    pub fn withExternalPrograms(
        mut self,
        programs: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.allowExternalCommands = true;
        self.allowedExternalPrograms = Some(programs.into_iter().map(Into::into).collect());
        self
    }

    /* 显式允许/禁止重定向。 */
    pub fn withRedirections(mut self, allow: bool) -> Self {
        self.allowRedirections = allow;
        self
    }

    /* 添加内建命令拒绝名单。 */
    pub fn withDeniedBuiltins(
        mut self,
        names: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.deniedBuiltins
            .extend(names.into_iter().map(Into::into));
        self
    }

    /* 添加外部命令拒绝名单（拒绝优先级高于白名单）。 */
    pub fn withDeniedExternalPrograms(
        mut self,
        programs: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.deniedExternalPrograms
            .extend(programs.into_iter().map(Into::into));
        self
    }
}

impl shellPolicy for shellPolicyConfig {
    fn authorize(&self, request: &policyRequest<'_>) -> policyDecision {
        if !self.allowRedirections && !request.redirections.is_empty() {
            return deny("当前策略禁止 Shell 重定向");
        }

        match request.kind {
            shellCommandKind::builtin { name } => {
                if !self.allowBuiltins {
                    return deny(format!("当前策略禁止内建命令 : {name}"));
                }
                if self.deniedBuiltins.contains(name) {
                    return deny(format!("内建命令被拒绝 : {name}"));
                }
                if let Some(allowed) = &self.allowedBuiltins {
                    if !allowed.contains(name) {
                        return deny(format!("内建命令不在白名单 : {name}"));
                    }
                }
                policyDecision::allow
            }
            shellCommandKind::api { .. } => {
                if self.allowApiCommands {
                    policyDecision::allow
                } else {
                    deny("当前策略禁止 API 指令")
                }
            }
            shellCommandKind::external { program } => {
                if !self.allowExternalCommands {
                    return deny(format!("当前策略禁止外部命令 : {program}"));
                }
                if self.deniedExternalPrograms.contains(program) {
                    return deny(format!("外部命令被拒绝 : {program}"));
                }
                if let Some(allowed) = &self.allowedExternalPrograms {
                    if !allowed.contains(program) {
                        return deny(format!("外部命令不在白名单 : {program}"));
                    }
                }
                policyDecision::allow
            }
            shellCommandKind::assignment { names } => {
                if self.allowVariableAssignments {
                    policyDecision::allow
                } else {
                    deny(format!("当前策略禁止变量赋值 : {}", names.join(",")))
                }
            }
            shellCommandKind::redirectionOnly => {
                if self.allowRedirections {
                    policyDecision::allow
                } else {
                    deny("当前策略禁止仅重定向命令")
                }
            }
        }
    }
}

fn deny(reason: impl Into<String>) -> policyDecision {
    policyDecision::deny {
        reason: reason.into(),
    }
}
