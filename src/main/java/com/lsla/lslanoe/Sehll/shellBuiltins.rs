use super::isValidVariableName;
use super::shellSession;
use crate::API::commandParser;

/* 内建命令执行结果。exitRequested 为 Some 时表示请求结束当前 Shell 会话。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct builtinOutcome {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exitCode: i32,
    pub exitRequested: Option<i32>,
}

/* Shell 内建命令实现（纯进程内状态操作与安全只读展示，不直接派生子进程）。 */
pub struct shellBuiltins;

impl shellBuiltins {
    /* 判断命令名是否由内建实现处理。 */
    pub fn isBuiltin(name: &str) -> bool {
        matches!(
            name,
            ":" | "true"
                | "false"
                | "echo"
                | "pwd"
                | "cd"
                | "export"
                | "unset"
                | "set"
                | "env"
                | "alias"
                | "unalias"
                | "history"
                | "read"
                | "exit"
                | "help"
        )
    }

    /* 执行内建命令；argv[0] 为命令名，其余为展开后的参数。 */
    pub fn execute(
        name: &str,
        argv: &[String],
        stdin: &[u8],
        session: &mut shellSession,
    ) -> builtinOutcome {
        let args = if argv.is_empty() { &[][..] } else { &argv[1..] };
        match name {
            ":" | "true" => success(Vec::new()),
            "false" => finish(Vec::new(), Vec::new(), 1),
            "echo" => echo(args),
            "pwd" => pwd(session),
            "cd" => cd(args, session),
            "export" => export(args, session),
            "unset" => unset(args, session),
            "set" => set(args, session),
            "env" => env(args, session),
            "alias" => alias(args, session),
            "unalias" => unalias(args, session),
            "history" => history(args, session),
            "read" => read(args, stdin, session),
            "exit" => exit(args, session),
            "help" => help(),
            other => failure(format!("未知内建命令 : {other}"), 127),
        }
    }

    /* 内建命令帮助文本。 */
    pub fn usageLines() -> Vec<String> {
        vec![
            "内嵌 Shell (Sehll) 内建命令".to_string(),
            "  : / true / false          空操作、成功、失败".to_string(),
            "  echo [-n] <text...>       输出文本（不解释反斜杠转义）".to_string(),
            "  pwd                       显示当前会话工作目录".to_string(),
            "  cd [path|-]               切换会话工作目录".to_string(),
            "  export [NAME[=VALUE]...]  查看或标记/设置导出变量".to_string(),
            "  unset <NAME...>           删除会话变量与导出标记".to_string(),
            "  set                       列出当前会话变量".to_string(),
            "  env                       列出当前导出环境".to_string(),
            "  alias [NAME=VALUE...]     定义别名；无参数时列出别名".to_string(),
            "  unalias <NAME...|-a>      删除别名或清空全部别名".to_string(),
            "  history [-c]              查看或清空会话历史".to_string(),
            "  read [-r] <NAME...>       从标准输入读取一行并赋值".to_string(),
            "  exit [code]               请求结束 Shell 会话".to_string(),
            "  help                      显示 Shell 与 API 指令帮助".to_string(),
            "语法 : 列表 ; / 换行，条件链 && / ||，管道 |，取反 !，".to_string(),
            "       重定向 < > >> 2> 2>> 2>&1 1>&2，引号与变量 $NAME ${NAME} $? $$".to_string(),
        ]
    }
}

fn echo(args: &[String]) -> builtinOutcome {
    let mut start = 0;
    let mut newline = true;
    if args.first().map(String::as_str) == Some("-n") {
        newline = false;
        start = 1;
    }
    let mut output = args[start..].join(" ");
    if newline {
        output.push('\n');
    }
    success(output.into_bytes())
}

fn pwd(session: &shellSession) -> builtinOutcome {
    success(format!("{}\n", session.cwd.display()).into_bytes())
}

fn cd(args: &[String], session: &mut shellSession) -> builtinOutcome {
    if args.len() > 1 {
        return failure("用法 : cd [path|-]", 2);
    }
    let printNewCwd = args.first().map(String::as_str) == Some("-");
    let target = if let Some(arg) = args.first() {
        if arg == "-" {
            match session.previousCwd.clone() {
                Some(previous) => previous,
                None => return failure("cd : 没有上一个工作目录", 1),
            }
        } else if arg.is_empty() {
            return failure("cd : 路径不能为空", 1);
        } else {
            let path = std::path::Path::new(arg);
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                session.cwd.join(path)
            }
        }
    } else {
        match session.variables.get("HOME") {
            Some(home) if !home.is_empty() => std::path::PathBuf::from(home),
            _ => return failure("cd : HOME 未设置", 1),
        }
    };

    match std::fs::metadata(&target) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return failure(format!("cd : 不是目录 : {}", target.display()), 1),
        Err(err) => {
            return failure(format!("cd : 无法访问 {} : {}", target.display(), err), 1);
        }
    }

    let resolved = std::fs::canonicalize(&target).unwrap_or(target);
    session.previousCwd = Some(session.cwd.clone());
    session.cwd = resolved.clone();
    if printNewCwd {
        success(format!("{}\n", resolved.display()).into_bytes())
    } else {
        success(Vec::new())
    }
}

fn export(args: &[String], session: &mut shellSession) -> builtinOutcome {
    if args.is_empty() {
        let mut output = String::new();
        for name in &session.exported {
            if let Some(value) = session.variables.get(name) {
                output.push_str(&format!("export {name}={value}\n"));
            } else {
                output.push_str(&format!("export {name}\n"));
            }
        }
        return success(output.into_bytes());
    }

    let mut stderr = String::new();
    let mut exitCode = 0;
    for arg in args {
        let (name, value) = match arg.find('=') {
            Some(index) => (&arg[..index], Some(arg[index + 1..].to_string())),
            None => (arg.as_str(), None),
        };
        if !session.exportVariable(name, value) {
            stderr.push_str(&format!("export : 非法变量名 : {name}\n"));
            exitCode = 1;
        }
    }
    finish(Vec::new(), stderr.into_bytes(), exitCode)
}

fn unset(args: &[String], session: &mut shellSession) -> builtinOutcome {
    let mut stderr = String::new();
    let mut exitCode = 0;
    for arg in args {
        if !isValidVariableName(arg) {
            stderr.push_str(&format!("unset : 非法变量名 : {arg}\n"));
            exitCode = 1;
            continue;
        }
        session.unsetVariable(arg);
    }
    finish(Vec::new(), stderr.into_bytes(), exitCode)
}

fn set(args: &[String], session: &shellSession) -> builtinOutcome {
    if !args.is_empty() {
        return failure("set 当前仅支持无参数列出会话变量", 2);
    }
    let mut output = String::new();
    for (name, value) in &session.variables {
        output.push_str(&format!("{name}={value}\n"));
    }
    success(output.into_bytes())
}

fn env(args: &[String], session: &shellSession) -> builtinOutcome {
    if !args.is_empty() {
        return failure("env 当前仅支持无参数查看导出环境", 2);
    }
    let mut output = String::new();
    for (name, value) in session.exportedValues() {
        output.push_str(&format!("{name}={value}\n"));
    }
    success(output.into_bytes())
}

fn alias(args: &[String], session: &mut shellSession) -> builtinOutcome {
    if args.is_empty() {
        let mut output = String::new();
        for (name, value) in &session.aliases {
            output.push_str(&formatAlias(name, value));
            output.push('\n');
        }
        return success(output.into_bytes());
    }

    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut exitCode = 0;
    for arg in args {
        if let Some(index) = arg.find('=') {
            let name = &arg[..index];
            let value = &arg[index + 1..];
            if !isValidAliasName(name) {
                stderr.push_str(&format!("alias : 非法别名 : {name}\n"));
                exitCode = 1;
                continue;
            }
            session.aliases.insert(name.to_string(), value.to_string());
        } else if let Some(value) = session.aliases.get(arg) {
            stdout.push_str(&formatAlias(arg, value));
            stdout.push('\n');
        } else {
            stderr.push_str(&format!("alias : 别名不存在 : {arg}\n"));
            exitCode = 1;
        }
    }
    finish(stdout.into_bytes(), stderr.into_bytes(), exitCode)
}

fn unalias(args: &[String], session: &mut shellSession) -> builtinOutcome {
    if args.is_empty() {
        return failure("用法 : unalias <name...|-a>", 2);
    }
    if args.len() == 1 && args[0] == "-a" {
        session.aliases.clear();
        return success(Vec::new());
    }
    let mut stderr = String::new();
    let mut exitCode = 0;
    for arg in args {
        if session.aliases.remove(arg).is_none() {
            stderr.push_str(&format!("unalias : 别名不存在 : {arg}\n"));
            exitCode = 1;
        }
    }
    finish(Vec::new(), stderr.into_bytes(), exitCode)
}

fn history(args: &[String], session: &mut shellSession) -> builtinOutcome {
    if args.is_empty() {
        let mut output = String::new();
        for (index, line) in session.history.iter().enumerate() {
            output.push_str(&format!("{:>5}  {}\n", index + 1, line));
        }
        return success(output.into_bytes());
    }
    if args.len() == 1 && args[0] == "-c" {
        session.clearHistory();
        return success(Vec::new());
    }
    failure("用法 : history [-c]", 2)
}

fn read(args: &[String], stdin: &[u8], session: &mut shellSession) -> builtinOutcome {
    let mut names: Vec<&str> = Vec::new();
    let mut optionsDone = false;
    for arg in args {
        if !optionsDone && arg == "-r" {
            continue;
        }
        if !optionsDone && arg == "--" {
            optionsDone = true;
            continue;
        }
        names.push(arg.as_str());
    }
    if names.is_empty() {
        return failure("用法 : read [-r] <name...>", 2);
    }
    for name in &names {
        if !isValidVariableName(name) {
            return failure(format!("read : 非法变量名 : {name}"), 2);
        }
    }
    if stdin.is_empty() {
        return finish(Vec::new(), Vec::new(), 1);
    }

    let lineEnd = stdin
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(stdin.len());
    let lineBytes = if lineEnd > 0 && stdin[lineEnd - 1] == b'\r' {
        &stdin[..lineEnd - 1]
    } else {
        &stdin[..lineEnd]
    };
    let line = String::from_utf8_lossy(lineBytes);
    let fields: Vec<&str> = line.split_whitespace().collect();

    for (index, name) in names.iter().enumerate() {
        let value = if index + 1 == names.len() {
            if index < fields.len() {
                fields[index..].join(" ")
            } else {
                String::new()
            }
        } else {
            fields
                .get(index)
                .map(|field| (*field).to_string())
                .unwrap_or_default()
        };
        session.applyAssignment(name, value);
    }
    success(Vec::new())
}

fn exit(args: &[String], session: &shellSession) -> builtinOutcome {
    if args.len() > 1 {
        return failure("用法 : exit [code]", 2);
    }
    let code = if let Some(arg) = args.first() {
        match arg.parse::<i32>() {
            Ok(parsed) => parsed,
            Err(_) => return failure(format!("exit : 非整数退出码 : {arg}"), 2),
        }
    } else {
        session.lastStatus
    };
    let normalized = code & 0xff;
    builtinOutcome {
        stdout: Vec::new(),
        stderr: Vec::new(),
        exitCode: normalized,
        exitRequested: Some(normalized),
    }
}

fn help() -> builtinOutcome {
    let mut lines = shellBuiltins::usageLines();
    lines.push(String::new());
    lines.extend(commandParser::usageLines());
    success(format!("{}\n", lines.join("\n")).into_bytes())
}

fn isValidAliasName(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|ch| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    '=' | ';' | '|' | '&' | '<' | '>' | '(' | ')' | '$' | '`' | '"' | '\''
                )
        })
}

fn formatAlias(name: &str, value: &str) -> String {
    format!("alias {}='{}'", name, value.replace('\'', "'\\''"))
}

fn success(stdout: Vec<u8>) -> builtinOutcome {
    finish(stdout, Vec::new(), 0)
}

fn failure(message: impl Into<String>, exitCode: i32) -> builtinOutcome {
    let message = message.into();
    finish(
        Vec::new(),
        format!("shell: {message}\n").into_bytes(),
        exitCode,
    )
}

fn finish(stdout: Vec<u8>, stderr: Vec<u8>, exitCode: i32) -> builtinOutcome {
    builtinOutcome {
        stdout,
        stderr,
        exitCode,
        exitRequested: None,
    }
}
