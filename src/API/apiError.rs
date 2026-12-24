// API 层统一错误模型。
//
// 核心 error 保留内部语义（状态 / 参数 / 状态可达性 / IO / DB / 不支持 / 其他）；
// API 层把它收敛为稳定错误码与可展示消息，供 CLI 前端与 Shell 指令调用方处理。
// 解析命令失败同样走本模型（parseError），不让前端猜测错误来源。

use std::fmt;

use crate::error::{error, errorClass, errorCode};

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
            _ => {
                let code = match value.code() {
                    errorCode::illegalState | errorCode::repoNotFound => apiErrorCode::illegalState,
                    errorCode::illegalArgument => apiErrorCode::illegalArgument,
                    errorCode::backupPathUnreachable => apiErrorCode::backupPathUnreachable,
                    errorCode::backupSourceUnreadable => apiErrorCode::io,
                    errorCode::backupStorageUnavailable | errorCode::backupPersistFailed => {
                        apiErrorCode::db
                    }
                    errorCode::unsupported => apiErrorCode::unsupported,
                    errorCode::parseError => apiErrorCode::parseError,
                    errorCode::internal => {
                        if value
                            .chain()
                            .any(|node| node.downcast_ref::<rusqlite::Error>().is_some())
                        {
                            apiErrorCode::db
                        } else {
                            apiErrorCode::other
                        }
                    }
                };
                let message = match value.class() {
                    errorClass::infrastructure | errorClass::bug => {
                        value.code().userMessage().to_string()
                    }
                    errorClass::business | errorClass::boundary => value
                        .to_string()
                        .chars()
                        .map(|ch| if ch.is_control() { ' ' } else { ch })
                        .collect::<String>()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                };
                Self::of(code, message)
            }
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

#[cfg(test)]
mod apiErrorFromTests {
    use super::{apiError, apiErrorCode};
    use crate::error::{error, errorCode, failureEffect};

    #[test]
    fn rollbackFailureMapsToDbWithoutLeakingInnerVariantOrSql() {
        let combined = error::rollbackFailure(
            error::illegalStateOf("模拟业务状态错误 detail"),
            error::dbOf("SQLITE_BUSY database is locked /secret/db.sqlite"),
        );
        assert_eq!(combined.effect(), failureEffect::unconfirmed);
        let apiErr = apiError::from(combined);
        assert_eq!(apiErr.code, apiErrorCode::db);
        assert_eq!(apiErr.message, errorCode::backupPersistFailed.userMessage());
        assert!(!apiErr.message.contains("SQLITE_BUSY"));
        assert!(!apiErr.message.contains("/secret/db.sqlite"));
    }

    #[test]
    fn storageUnavailableUsesFixedUserMessageWhileBusinessKeepsDetail() {
        let storageErr = error::from(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "denied /secret/cache",
        ))
        .withCode(errorCode::backupStorageUnavailable);
        let storageApi = apiError::from(storageErr);
        assert_eq!(storageApi.code, apiErrorCode::db);
        assert_eq!(
            storageApi.message,
            errorCode::backupStorageUnavailable.userMessage()
        );
        assert!(!storageApi.message.contains("denied"));

        let repoMissing =
            error::illegalStateOf("库里没有这个 repo: 99").withCode(errorCode::repoNotFound);
        let repoApi = apiError::from(repoMissing);
        assert_eq!(repoApi.code, apiErrorCode::illegalState);
        assert!(repoApi.message.contains("库里没有这个 repo: 99"));
    }
}
