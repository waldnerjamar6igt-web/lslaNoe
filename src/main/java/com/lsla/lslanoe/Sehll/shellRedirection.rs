use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/* 展开后的重定向描述；政策层直接读取它做统一安全判定。 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum resolvedRedirectionKind {
    read,
    write,
    append,
    duplicateOutput,
}

/* 已解析目标文本的重定向项（尚未访问文件系统）。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct resolvedRedirection {
    pub fd: i32,
    pub kind: resolvedRedirectionKind,
    pub target: String,
}

/* 命令执行时文件描述符的最终落点。 */
#[derive(Debug, Clone)]
enum outputDestination {
    captureStdout,
    captureStderr,
    file(PathBuf),
    discard,
}

/* 重定向准备结果： stdin 已按输入重定向读取；输出落点已计算。 */
#[derive(Debug, Clone)]
pub struct preparedRedirections {
    pub stdin: Vec<u8>,
    stdoutDestination: outputDestination,
    stderrDestination: outputDestination,
}

/* 命令原始输出经过重定向路由后的结果。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct redirectedOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub writeErrors: Vec<String>,
}

/* 重定向准备与输出路由。
所有文件系统访问都由执行器在统一安全策略放行后调用本模块完成。 */
pub struct shellRedirectionEngine;

impl shellRedirectionEngine {
    /* 按从左到右顺序应用重定向语义；预创建/截断输出文件并读取输入文件。 */
    pub fn prepare(
        cwd: &Path,
        initialStdin: Vec<u8>,
        redirections: &[resolvedRedirection],
    ) -> Result<preparedRedirections, String> {
        let mut stdin = initialStdin;
        let mut stdoutDestination = outputDestination::captureStdout;
        let mut stderrDestination = outputDestination::captureStderr;

        for redirection in redirections {
            match redirection.kind {
                resolvedRedirectionKind::read => {
                    let path = resolvePath(cwd, &redirection.target);
                    let bytes = fs::read(&path).map_err(|err| {
                        format!("读取重定向输入失败 {} : {}", path.display(), err)
                    })?;
                    stdin = bytes;
                }
                resolvedRedirectionKind::write => {
                    let path = resolvePath(cwd, &redirection.target);
                    OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
                        .open(&path)
                        .map_err(|err| {
                            format!("打开重定向输出失败 {} : {}", path.display(), err)
                        })?;
                    assignDestination(
                        &mut stdoutDestination,
                        &mut stderrDestination,
                        redirection.fd,
                        outputDestination::file(path),
                    )?;
                }
                resolvedRedirectionKind::append => {
                    let path = resolvePath(cwd, &redirection.target);
                    OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                        .map_err(|err| {
                            format!("打开追加重定向失败 {} : {}", path.display(), err)
                        })?;
                    assignDestination(
                        &mut stdoutDestination,
                        &mut stderrDestination,
                        redirection.fd,
                        outputDestination::file(path),
                    )?;
                }
                resolvedRedirectionKind::duplicateOutput => {
                    let destination = match redirection.target.as_str() {
                        "1" => stdoutDestination.clone(),
                        "2" => stderrDestination.clone(),
                        "-" => outputDestination::discard,
                        other => {
                            return Err(format!("复制重定向目标非法 : {other}（仅支持 1、2、-）"));
                        }
                    };
                    assignDestination(
                        &mut stdoutDestination,
                        &mut stderrDestination,
                        redirection.fd,
                        destination,
                    )?;
                }
            }
        }

        Ok(preparedRedirections {
            stdin,
            stdoutDestination,
            stderrDestination,
        })
    }

    /* 把命令原始 stdout/stderr 字节路由到管道捕获、文件或丢弃。 */
    pub fn route(
        prepared: preparedRedirections,
        rawStdout: Vec<u8>,
        rawStderr: Vec<u8>,
    ) -> redirectedOutput {
        let mut result = redirectedOutput::default();
        routeOne(&prepared.stdoutDestination, &rawStdout, &mut result);
        routeOne(&prepared.stderrDestination, &rawStderr, &mut result);
        result
    }
}

fn assignDestination(
    stdoutDestination: &mut outputDestination,
    stderrDestination: &mut outputDestination,
    fd: i32,
    destination: outputDestination,
) -> Result<(), String> {
    match fd {
        1 => {
            *stdoutDestination = destination;
            Ok(())
        }
        2 => {
            *stderrDestination = destination;
            Ok(())
        }
        _ => Err(format!("不支持的重定向文件描述符 : {fd}")),
    }
}

fn routeOne(destination: &outputDestination, bytes: &[u8], result: &mut redirectedOutput) {
    match destination {
        outputDestination::captureStdout => result.stdout.extend_from_slice(bytes),
        outputDestination::captureStderr => result.stderr.extend_from_slice(bytes),
        outputDestination::discard => {}
        outputDestination::file(path) => {
            if bytes.is_empty() {
                return;
            }
            match OpenOptions::new().create(true).append(true).open(path) {
                Ok(mut file) => {
                    if let Err(err) = file.write_all(bytes) {
                        result.writeErrors.push(format!(
                            "写入重定向输出失败 {} : {}",
                            path.display(),
                            err
                        ));
                    }
                }
                Err(err) => {
                    result.writeErrors.push(format!(
                        "打开重定向输出失败 {} : {}",
                        path.display(),
                        err
                    ));
                }
            }
        }
    }
}

/* 相对重定向目标基于会话 cwd 解析；绝对路径保持原样。 */
fn resolvePath(cwd: &Path, target: &str) -> PathBuf {
    let path = Path::new(target);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}
