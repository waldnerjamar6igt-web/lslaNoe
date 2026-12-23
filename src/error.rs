//! 统一错误类型。对应原 Java 里的运行时异常 / SQLException / IOException 等。

use std::fmt;

use crate::module::Core::domain::repository::repo::backupPathUnreachableException;

/* 组件释意 :
    全工程共用的失败表达。
    原 Java 工程里失败以多种异常出现：IllegalStateException / IllegalArgumentException /
    BackupPathUnreachableException / IOException / SQLException / UnsupportedOperationException。
    Rust 没有受检异常，故收在一个枚举里，保留每一种语义与中文描述，
    使调用方仍能分辨"是状态不对、是参数不对、还是备份目标不可达"。
*/
#[derive(Debug)]
pub enum error {
    /* 状态不对，对应 IllegalStateException。 */
    illegalState(String),
    /* 参数不对，对应 IllegalArgumentException。 */
    illegalArgument(String),
    /* 备份目标不可达，对应 BackupPathUnreachableException。 */
    backupPathUnreachable(backupPathUnreachableException),
    /* 文件系统读写失败，对应 IOException。 */
    io(std::io::Error),
    /* 数据库操作失败，对应 SQLException。 */
    db(String),
    /* 尚未实现 / 不允许的调用，对应 UnsupportedOperationException。 */
    unsupported(String),
    /* 其余失败。 */
    other(String),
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
        }
    }
}

impl std::error::Error for error {}

impl From<std::io::Error> for error {
    fn from(e: std::io::Error) -> Self {
        error::io(e)
    }
}

impl From<backupPathUnreachableException> for error {
    fn from(e: backupPathUnreachableException) -> Self {
        error::backupPathUnreachable(e)
    }
}

pub type result<t> = std::result::Result<t, error>;
