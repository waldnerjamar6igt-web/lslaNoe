use std::fmt;
use std::path::PathBuf;

/* Shell 解析/执行引擎的统一错误类型。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum shellError {
    parseError {
        message: String,
        line: usize,
        column: usize,
    },
    unsupported(String),
    externalError {
        program: String,
        message: String,
    },
    ioError {
        path: Option<PathBuf>,
        message: String,
    },
    interrupted,
}

impl shellError {
    /* 构造带源码位置的解析错误。 */
    pub fn parse(message: impl Into<String>, line: usize, column: usize) -> Self {
        shellError::parseError {
            message: message.into(),
            line,
            column,
        }
    }

    /* 构造明确不支持语法的错误。 */
    pub fn unsupportedOperation(message: impl Into<String>) -> Self {
        shellError::unsupported(message.into())
    }

    /* 构造外部命令调用错误。 */
    pub fn external(program: impl Into<String>, message: impl Into<String>) -> Self {
        shellError::externalError {
            program: program.into(),
            message: message.into(),
        }
    }

    /* 构造文件系统错误。 */
    pub fn io(path: Option<PathBuf>, message: impl Into<String>) -> Self {
        shellError::ioError {
            path,
            message: message.into(),
        }
    }

    /* 构造中断错误。 */
    pub fn interruptedError() -> Self {
        shellError::interrupted
    }
}

impl fmt::Display for shellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            shellError::parseError {
                message,
                line,
                column,
            } => write!(f, "{}:{}: {}", line, column, message),
            shellError::unsupported(message) => write!(f, "不支持的 Shell 语法 : {message}"),
            shellError::externalError { program, message } => {
                write!(f, "外部命令 {program} 执行失败 : {message}")
            }
            shellError::ioError { path, message } => match path {
                Some(path) => write!(f, "{} : {}", path.display(), message),
                None => write!(f, "{message}"),
            },
            shellError::interrupted => write!(f, "执行已中断"),
        }
    }
}

impl std::error::Error for shellError {}
