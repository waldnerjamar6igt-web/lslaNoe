use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::shellCancelToken;
use super::shellError;

/* 外部命令调用请求。仅在安全策略放行后由执行器构造并传给 runner。 */
pub struct externalInvocation<'a> {
    pub program: &'a str,
    pub args: &'a [String],
    pub cwd: &'a Path,
    pub environment: &'a BTreeMap<String, String>,
    pub stdin: &'a [u8],
    pub cancel: &'a shellCancelToken,
}

/* 外部命令结果。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct externalResult {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exitCode: i32,
}

/* 外部命令执行器抽象；测试与宿主可注入自定义实现（沙箱、远端执行等）。 */
pub trait externalCommandRunner: Send + Sync {
    fn run(&self, invocation: &externalInvocation<'_>) -> Result<externalResult, shellError>;
}

/* 默认操作系统执行器：显式环境、当前会话 cwd、字节级 stdin/stdout/stderr，
并在等待期间轮询中断令牌，响应取消请求。 */
pub struct osCommandRunner;

impl externalCommandRunner for osCommandRunner {
    fn run(&self, invocation: &externalInvocation<'_>) -> Result<externalResult, shellError> {
        if invocation.cancel.isCancelled() {
            return Ok(externalResult {
                stdout: Vec::new(),
                stderr: "外部命令已中断\n".as_bytes().to_vec(),
                exitCode: 130,
            });
        }

        let mut command = Command::new(invocation.program);
        command
            .args(invocation.args)
            .current_dir(invocation.cwd)
            .env_clear()
            .envs(invocation.environment)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command
            .spawn()
            .map_err(|err| shellError::external(invocation.program, err.to_string()))?;

        let input = invocation.stdin.to_vec();
        let writer = child.stdin.take().map(|mut stdin| {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&input);
            })
        });

        let stdoutHandle = child.stdout.take().map(|mut stdout| {
            std::thread::spawn(move || {
                let mut buffer = Vec::new();
                let _ = stdout.read_to_end(&mut buffer);
                buffer
            })
        });
        let stderrHandle = child.stderr.take().map(|mut stderr| {
            std::thread::spawn(move || {
                let mut buffer = Vec::new();
                let _ = stderr.read_to_end(&mut buffer);
                buffer
            })
        });

        let mut cancelled = false;
        let mut waitError: Option<String> = None;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    if invocation.cancel.isCancelled() {
                        let _ = child.kill();
                        let _ = child.wait();
                        cancelled = true;
                        break None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(err) => {
                    waitError = Some(err.to_string());
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };

        if let Some(handle) = writer {
            let _ = handle.join();
        }
        let stdout = stdoutHandle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        let stderr = stderrHandle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();

        if let Some(message) = waitError {
            return Err(shellError::external(invocation.program, message));
        }

        if cancelled {
            let mut stderr = stderr;
            stderr.extend_from_slice("外部命令已中断\n".as_bytes());
            return Ok(externalResult {
                stdout,
                stderr,
                exitCode: 130,
            });
        }

        let exitCode = status.map(exitCodeOf).unwrap_or(1);
        Ok(externalResult {
            stdout,
            stderr,
            exitCode,
        })
    }
}

/* 统一映射退出码；Unix 下被信号终止时返回 128+signal。 */
fn exitCodeOf(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(code) = status.code() {
            return code;
        }
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
        1
    }
    #[cfg(not(unix))]
    {
        status.code().unwrap_or(1)
    }
}
