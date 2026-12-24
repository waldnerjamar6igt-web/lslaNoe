use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::module::Core::domain::repository::repo::backupPathUnreachableException;

pub type result<t> = std::result::Result<t, error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum errorClass {
    business,
    infrastructure,
    boundary,
    bug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum errorTag {
    databaseBusy,
    lockContention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum errorCode {
    repoNotFound,
    illegalArgument,
    illegalState,
    backupPathUnreachable,
    backupSourceUnreadable,
    backupStorageUnavailable,
    backupPersistFailed,
    parseError,
    unsupported,
    internal,
}

impl errorCode {
    pub fn name(self) -> &'static str {
        match self {
            errorCode::repoNotFound => "repoNotFound",
            errorCode::illegalArgument => "illegalArgument",
            errorCode::illegalState => "illegalState",
            errorCode::backupPathUnreachable => "backupPathUnreachable",
            errorCode::backupSourceUnreadable => "backupSourceUnreadable",
            errorCode::backupStorageUnavailable => "backupStorageUnavailable",
            errorCode::backupPersistFailed => "backupPersistFailed",
            errorCode::parseError => "parseError",
            errorCode::unsupported => "unsupported",
            errorCode::internal => "internal",
        }
    }

    pub fn class(self) -> errorClass {
        match self {
            errorCode::repoNotFound
            | errorCode::illegalArgument
            | errorCode::illegalState
            | errorCode::backupPathUnreachable
            | errorCode::backupSourceUnreadable => errorClass::business,
            errorCode::backupStorageUnavailable | errorCode::backupPersistFailed => {
                errorClass::infrastructure
            }
            errorCode::parseError | errorCode::unsupported => errorClass::boundary,
            errorCode::internal => errorClass::bug,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            errorCode::repoNotFound => "请运行 repo list 确认仓库编号后重试",
            errorCode::illegalArgument => "请检查命令参数后重试，详细用法见 --help",
            errorCode::illegalState => "请确认仓库当前状态，必要时先执行对应查询命令",
            errorCode::backupPathUnreachable => {
                "请检查目标路径是否存在可访问，然后运行 repo maintainPathStatus 刷新路径状态"
            }
            errorCode::backupSourceUnreadable => {
                "请检查文件或目录权限及内容是否稳定，排除后重新执行备份"
            }
            errorCode::backupStorageUnavailable => {
                "请检查缓存或数据目录的权限与只读属性、磁盘剩余空间，确认后重新执行备份"
            }
            errorCode::backupPersistFailed => {
                "若已确认回滚成功可重试；若状态未确认请先查看版本列表，持续失败请检查数据目录"
            }
            errorCode::parseError => "请按 --help 中的命令格式修正参数",
            errorCode::unsupported => "该操作当前版本不支持，请勿依赖此能力",
            errorCode::internal => "请勿立即重复执行破坏性操作，请保留日志并联系维护人员",
        }
    }

    pub fn userMessage(self) -> &'static str {
        match self {
            errorCode::repoNotFound => "指定仓库不存在或已被删除",
            errorCode::illegalArgument => "请求参数不合法",
            errorCode::illegalState => "仓库当前状态不满足该操作要求",
            errorCode::backupPathUnreachable => "备份目标路径不可达或不是有效目录",
            errorCode::backupSourceUnreadable => "源文件不可读、备份期间被改动或路径状态异常",
            errorCode::backupStorageUnavailable => {
                "备份存储不可用（磁盘空间不足或目录权限/只读问题），详情已记录日志"
            }
            errorCode::backupPersistFailed => "备份数据持久化失败，详情已记录日志",
            errorCode::parseError => "命令参数解析失败",
            errorCode::unsupported => "该操作不受支持",
            errorCode::internal => "备份执行遇到内部错误，详情已记录日志",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum failureEffect {
    noNewVersion,
    unconfirmed,
}

impl failureEffect {
    pub fn text(self) -> &'static str {
        match self {
            failureEffect::noNewVersion => "未生成新版本，已有版本保持不变",
            failureEffect::unconfirmed => {
                "数据库状态未确认（提交或回滚结果不确定），请先核验版本列表，勿盲目重试"
            }
        }
    }
}

#[derive(Debug)]
pub struct errorContext {
    code: Option<errorCode>,
    effect: Option<failureEffect>,
    failedPath: Option<PathBuf>,
    tags: Vec<errorTag>,
    backtrace: Option<Backtrace>,
    message: Option<String>,
    cause: Box<error>,
}

#[derive(Debug)]
pub enum error {
    illegalState(String),
    illegalArgument(String),
    backupPathUnreachable(backupPathUnreachableException),
    io(io::Error),
    db(String),
    unsupported(String),
    other(String),
    external {
        message: String,
        cause: Box<dyn std::error::Error + Send + Sync + 'static>,
    },
    caused(errorContext),
    rollback {
        primary: Box<error>,
        rollback: Box<error>,
    },
}

impl error {
    pub fn illegalStateOf(message: impl Into<String>) -> Self {
        error::illegalState(message.into())
    }

    pub fn illegalArgumentOf(message: impl Into<String>) -> Self {
        error::illegalArgument(message.into())
    }

    pub fn dbOf(message: impl Into<String>) -> Self {
        error::db(message.into())
    }

    pub fn unsupportedOf(message: impl Into<String>) -> Self {
        error::unsupported(message.into())
    }

    pub fn otherOf(message: impl Into<String>) -> Self {
        error::other(message.into())
    }

    pub fn externalOf(
        message: impl Into<String>,
        cause: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        error::external {
            message: message.into(),
            cause: Box::new(cause),
        }
    }

    fn newContext(self) -> errorContext {
        let needBacktrace = self.backtrace().is_none()
            && (self.class() == errorClass::bug
                || std::env::var_os("LSLA_ERROR_BACKTRACE").is_some_and(|value| value == "1"));
        errorContext {
            code: None,
            effect: None,
            failedPath: None,
            tags: Vec::new(),
            backtrace: needBacktrace.then(Backtrace::capture),
            message: None,
            cause: Box::new(self),
        }
    }

    pub fn withContext(self, message: impl Into<String>) -> Self {
        let mut ctx = self.newContext();
        ctx.message = Some(message.into());
        error::caused(ctx)
    }

    pub fn withCode(self, code: errorCode) -> Self {
        if self.effect() == failureEffect::unconfirmed {
            return self;
        }
        let mut ctx = self.newContext();
        ctx.code = Some(code);
        error::caused(ctx)
    }

    pub fn withEffect(self, effect: failureEffect) -> Self {
        if self.effect() == failureEffect::unconfirmed && effect == failureEffect::noNewVersion {
            return self;
        }
        let mut ctx = self.newContext();
        ctx.effect = Some(effect);
        error::caused(ctx)
    }

    pub fn withFailedPath(self, path: impl Into<PathBuf>) -> Self {
        let mut ctx = self.newContext();
        ctx.failedPath = Some(path.into());
        error::caused(ctx)
    }

    pub fn withTag(self, tag: errorTag) -> Self {
        let mut ctx = self.newContext();
        ctx.tags.push(tag);
        error::caused(ctx)
    }

    pub fn rollbackFailure(primary: error, rollback: error) -> Self {
        error::rollback {
            primary: Box::new(primary),
            rollback: Box::new(rollback),
        }
    }

    pub fn code(&self) -> errorCode {
        match self {
            error::caused(ctx) => ctx.code.unwrap_or_else(|| ctx.cause.code()),
            error::rollback { .. } => errorCode::backupPersistFailed,
            error::illegalArgument(_) => errorCode::illegalArgument,
            error::illegalState(_) => errorCode::illegalState,
            error::backupPathUnreachable(_) => errorCode::backupPathUnreachable,
            error::io(_) => errorCode::backupSourceUnreadable,
            error::db(_) => errorCode::internal,
            error::unsupported(_) => errorCode::unsupported,
            error::other(_) | error::external { .. } => errorCode::internal,
        }
    }

    pub fn class(&self) -> errorClass {
        self.code().class()
    }

    pub fn effect(&self) -> failureEffect {
        match self {
            error::rollback { .. } => failureEffect::unconfirmed,
            error::caused(ctx) => ctx.effect.unwrap_or_else(|| ctx.cause.effect()),
            _ => failureEffect::noNewVersion,
        }
    }

    pub fn failedPath(&self) -> Option<&Path> {
        match self {
            error::caused(ctx) => ctx.failedPath.as_deref().or_else(|| ctx.cause.failedPath()),
            error::rollback { primary, rollback } => {
                primary.failedPath().or_else(|| rollback.failedPath())
            }
            _ => None,
        }
    }

    pub fn hasTag(&self, tag: errorTag) -> bool {
        match self {
            error::caused(ctx) => ctx.tags.contains(&tag) || ctx.cause.hasTag(tag),
            error::rollback { primary, rollback } => primary.hasTag(tag) || rollback.hasTag(tag),
            _ => false,
        }
    }

    pub fn backtrace(&self) -> Option<&Backtrace> {
        match self {
            error::caused(ctx) => {
                if let Some(inner) = ctx.cause.backtrace() {
                    return Some(inner);
                }
                ctx.backtrace
                    .as_ref()
                    .filter(|bt| bt.status() == BacktraceStatus::Captured)
            }
            error::rollback { primary, rollback } => {
                primary.backtrace().or_else(|| rollback.backtrace())
            }
            _ => None,
        }
    }

    pub fn chain(&self) -> errorChain<'_> {
        errorChain {
            stack: vec![self as &(dyn std::error::Error + 'static)],
        }
    }
}

impl fmt::Display for error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            error::illegalState(m) => write!(f, "{m}"),
            error::illegalArgument(m) => write!(f, "{m}"),
            error::backupPathUnreachable(e) => write!(f, "{e}"),
            error::io(e) => write!(f, "{e}"),
            error::db(m) => write!(f, "{m}"),
            error::unsupported(m) => write!(f, "{m}"),
            error::other(m) => write!(f, "{m}"),
            error::external { message, cause } => write!(f, "{message}: {cause}"),
            error::caused(ctx) => match &ctx.message {
                Some(message) => write!(f, "{message}: {}", ctx.cause),
                None => write!(f, "{}", ctx.cause),
            },
            error::rollback { primary, rollback } => {
                write!(f, "{primary}；同时事务回滚失败: {rollback}")
            }
        }
    }
}

impl std::error::Error for error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            error::io(e) => Some(e),
            error::external { cause, .. } => Some(cause.as_ref()),
            error::backupPathUnreachable(e) => Some(e),
            error::caused(ctx) => Some(ctx.cause.as_ref()),
            error::rollback { primary, .. } => Some(primary.as_ref()),
            _ => None,
        }
    }
}

impl From<io::Error> for error {
    fn from(e: io::Error) -> Self {
        error::io(e)
    }
}

impl From<backupPathUnreachableException> for error {
    fn from(e: backupPathUnreachableException) -> Self {
        error::backupPathUnreachable(e)
    }
}

pub struct errorChain<'a> {
    stack: Vec<&'a (dyn std::error::Error + 'static)>,
}

impl<'a> Iterator for errorChain<'a> {
    type Item = &'a (dyn std::error::Error + 'static);

    fn next(&mut self) -> Option<Self::Item> {
        let current = self.stack.pop()?;
        if let Some(err) = current.downcast_ref::<error>() {
            if let error::rollback { primary, rollback } = err {
                self.stack.push(rollback.as_ref());
                self.stack.push(primary.as_ref());
                return Some(current);
            }
        }
        if let Some(source) = current.source() {
            self.stack.push(source);
        }
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 包装不重复文本且source链可达底层io错误() {
        let raw = io::Error::new(io::ErrorKind::PermissionDenied, "permission denied");
        let err = error::from(raw)
            .withCode(errorCode::backupSourceUnreadable)
            .withContext("读取源文件失败")
            .withContext("backUpRepo 用例失败")
            .withFailedPath("/data/a.txt");
        let text = err.to_string();
        assert_eq!(
            text,
            "backUpRepo 用例失败: 读取源文件失败: permission denied"
        );
        assert_eq!(err.code(), errorCode::backupSourceUnreadable);
        assert_eq!(err.failedPath(), Some(Path::new("/data/a.txt")));
        let ioErr = err
            .chain()
            .find_map(|node| node.downcast_ref::<io::Error>())
            .expect("io cause present");
        assert_eq!(ioErr.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn 原有枚举变体与模式匹配保持兼容() {
        let err: error = backupPathUnreachableException::new(4, "目标不可达").into();
        assert!(matches!(err, error::backupPathUnreachable(_)));
        assert_eq!(err.code(), errorCode::backupPathUnreachable);
        assert!(err.chain().count() >= 2);

        let primary = error::from(io::Error::other("primary io"));
        let rollback = error::from(io::Error::other("rollback io"))
            .withFailedPath("/db/sqlite.db")
            .withTag(errorTag::databaseBusy);
        let both = error::rollbackFailure(primary, rollback)
            .withContext("commit 边界")
            .withEffect(failureEffect::noNewVersion)
            .withCode(errorCode::illegalArgument);
        assert_eq!(both.code(), errorCode::backupPersistFailed);
        assert_eq!(both.class(), errorClass::infrastructure);
        assert_eq!(both.effect(), failureEffect::unconfirmed);
        assert_eq!(both.failedPath(), Some(Path::new("/db/sqlite.db")));
        assert!(both.hasTag(errorTag::databaseBusy));
        let nodes: Vec<_> = both.chain().collect();
        assert_eq!(nodes.len(), 8);
        assert_eq!(
            nodes
                .iter()
                .filter(|n| n.downcast_ref::<error>().is_some())
                .count(),
            6
        );
        assert!(nodes.iter().any(|n| n
            .downcast_ref::<io::Error>()
            .is_some_and(|io| io.to_string() == "primary io")));
        assert_eq!(
            nodes
                .iter()
                .filter(|n| n.downcast_ref::<io::Error>().is_some())
                .count(),
            2
        );
        assert!(nodes.iter().any(|n| n
            .downcast_ref::<io::Error>()
            .is_some_and(|io| io.to_string() == "rollback io")));
    }
}
