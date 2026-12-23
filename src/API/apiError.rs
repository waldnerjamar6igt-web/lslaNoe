// API 层统一错误模型。
//
// 核心 error 保留内部语义（状态 / 参数 / 状态可达性 / IO / DB / 不支持 / 其他）；
// API 层把它收敛为稳定错误码与可展示消息，供 CLI 前端与 Shell 指令调用方处理。
// 解析命令失败同样走本模型（parseError），不让前端猜测错误来源。

use std::fmt;

use crate::error::error;

/* 稳定错误码。字符串形式见 name()，供协议输出与文档引用。 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum apiErrorCode {
    illegalState,
    illegalArgument,
    backupPathUnreachable,
    io,
    db,
    unsupported,
    other,
    parseError,
}

impl apiErrorCode {
    pub fn name(self) -> &'static str {
        match self {
            apiErrorCode::illegalState => "illegalState",
            apiErrorCode::illegalArgument => "illegalArgument",
            apiErrorCode::backupPathUnreachable => "backupPathUnreachable",
            apiErrorCode::io => "io",
            apiErrorCode::db => "db",
            apiErrorCode::unsupported => "unsupported",
            apiErrorCode::other => "other",
            apiErrorCode::parseError => "parseError",
        }
    }
}

/* API 层统一错误。message 始终是可读说明；code 供调用方稳定分支。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct apiError {
    pub code: apiErrorCode,
    pub message: String,
}

impl apiError {
    pub fn of(code: apiErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn parseOf(message: impl Into<String>) -> Self {
        Self::of(apiErrorCode::parseError, message)
    }
}

impl From<error> for apiError {
    fn from(value: error) -> Self {
        match value {
            error::illegalState(message) => Self::of(apiErrorCode::illegalState, message),
            error::illegalArgument(message) => Self::of(apiErrorCode::illegalArgument, message),
            error::backupPathUnreachable(exception) => {
                Self::of(apiErrorCode::backupPathUnreachable, exception.to_string())
            }
            error::io(value) => Self::of(apiErrorCode::io, value.to_string()),
            error::db(message) => Self::of(apiErrorCode::db, message),
            error::unsupported(message) => Self::of(apiErrorCode::unsupported, message),
            error::other(message) => Self::of(apiErrorCode::other, message),
        }
    }
}

impl fmt::Display for apiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code.name(), self.message)
    }
}

impl std::error::Error for apiError {}

/* API 层统一结果别名。 */
pub type apiResult<t> = std::result::Result<t, apiError>;
