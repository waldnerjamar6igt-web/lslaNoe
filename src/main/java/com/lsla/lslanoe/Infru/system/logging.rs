// 项目统一日志组件（基于 log4rs）。
//
// 运行模式：
//   - 生产 / 正常运行时：默认输出到 stdout（TRACE~INFO）与 stderr（WARN~ERROR），
//     由 systemd 的 journald 统一收集；
//   - 文件模式：遵循 XDG / FHS，由 appPaths 提供默认日志目录
//     （普通用户 $XDG_STATE_HOME/lslaNoe/logs，系统模式 /var/log/lslaNoe）；
//   - 测试环境（可执行文件位于 target/<profile>/deps/）：默认写入系统临时目录下的
//     进程隔离目录（不写项目根目录）；
//   - 可用环境变量覆盖：
//       LSLA_LOG_MODE   : console / file（默认按运行环境自动判定）
//       LSLA_LOG_DIR    : 文件模式日志目录（必须为绝对路径）
//       LSLA_LOG_FILE   : 日志文件名或绝对路径
//       LSLA_LOG_LEVEL  : trace / debug / info / warn / error（默认 info）
//       LSLA_LOG_TEST   : 设为任意值时强制按测试模式输出到系统临时目录
//
// 初始化是幂等的：同一进程多次调用只会安装一次全局 logger。

use std::path::PathBuf;
use std::sync::OnceLock;

use super::appPaths::appPaths;

use log::LevelFilter;
use log4rs::append::console::ConsoleAppender;
use log4rs::append::console::Target;
use log4rs::append::file::FileAppender;
use log4rs::config::Appender;
use log4rs::config::Config;
use log4rs::config::Root;
use log4rs::encode::pattern::PatternEncoder;
use log4rs::filter::threshold::ThresholdFilter;
use log4rs::filter::Filter;
use log4rs::filter::Response;

static LOGGING_INIT: OnceLock<()> = OnceLock::new();

/* 组件释意：级别上限过滤器，只放行 level <= 指定级别的日志（用于 stderr 承接 WARN 与 ERROR）。 */
#[derive(Debug)]
struct minLevelFilter {
    level: LevelFilter,
}

impl Filter for minLevelFilter {
    fn filter(&self, record: &log::Record) -> Response {
        if record.level() <= self.level {
            Response::Neutral
        } else {
            Response::Reject
        }
    }
}

enum logOutput {
    console,
    file(PathBuf),
}

/* 职责实现：幂等初始化项目日志系统。 */
pub fn initialize() {
    let _ = LOGGING_INIT.get_or_init(|| {
        if let Err(error) = installLogger() {
            eprintln!("[logging] 初始化失败: {error}");
        }
    });
}

fn installLogger() -> std::result::Result<(), String> {
    let level = levelFromEnv();
    let config = match resolveOutput()? {
        logOutput::console => buildConsoleConfig(level)?,
        logOutput::file(path) => buildFileConfig(level, &path)?,
    };
    log4rs::init_config(config)
        .map(|_handle| ())
        .map_err(|error| error.to_string())
}

fn resolveOutput() -> std::result::Result<logOutput, String> {
    if let Ok(mode) = std::env::var("LSLA_LOG_MODE") {
        match mode.to_ascii_lowercase().as_str() {
            "console" | "stdout" | "stderr" | "journald" => return Ok(logOutput::console),
            "file" => return Ok(logOutput::file(resolveFilePath()?)),
            _ => {}
        }
    }
    if std::env::var_os("LSLA_LOG_DIR").is_some() || std::env::var_os("LSLA_LOG_FILE").is_some() {
        return Ok(logOutput::file(resolveFilePath()?));
    }
    if isTestRuntime() {
        return Ok(logOutput::file(resolveFilePath()?));
    }
    Ok(logOutput::console)
}

fn resolveFilePath() -> std::result::Result<PathBuf, String> {
    let testMode = isTestRuntime();
    let explicitFile = std::env::var("LSLA_LOG_FILE")
        .ok()
        .filter(|value| !value.is_empty());
    if let Some(file) = explicitFile.as_ref() {
        let path = PathBuf::from(file);
        if path.is_absolute() {
            return Ok(path);
        }
    }

    let baseDir = match std::env::var("LSLA_LOG_DIR") {
        Ok(dir) if !dir.is_empty() => {
            let path = PathBuf::from(&dir);
            if !path.is_absolute() {
                return Err(format!("LSLA_LOG_DIR 必须为绝对路径: {dir}"));
            }
            path
        }
        _ if testMode => defaultTestLogDir(),
        _ => {
            appPaths::resolve()
                .map_err(|error| format!("解析日志目录失败: {error}"))?
                .logDir
        }
    };

    if let Some(file) = explicitFile {
        return Ok(baseDir.join(file));
    }
    let defaultName = if testMode { "test.log" } else { "lslaNoe.log" };
    Ok(baseDir.join(defaultName))
}

fn defaultTestLogDir() -> PathBuf {
    std::env::temp_dir()
        .join("lslaNoe-test-logs")
        .join(std::process::id().to_string())
}

fn isTestRuntime() -> bool {
    if std::env::var_os("LSLA_LOG_TEST").is_some() {
        return true;
    }
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.parent()
                .and_then(|parent| parent.file_name())
                .map(|name| name == "deps")
        })
        .unwrap_or(false)
}

fn levelFromEnv() -> LevelFilter {
    match std::env::var("LSLA_LOG_LEVEL")
        .ok()
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        Some("trace") => LevelFilter::Trace,
        Some("debug") => LevelFilter::Debug,
        Some("info") => LevelFilter::Info,
        Some("warn") | Some("warning") => LevelFilter::Warn,
        Some("error") => LevelFilter::Error,
        Some("off") => LevelFilter::Off,
        _ => LevelFilter::Info,
    }
}

fn patternEncoder() -> Box<PatternEncoder> {
    Box::new(PatternEncoder::new(
        "{d(%Y-%m-%d %H:%M:%S%.3f)} [{l}] [{t}] - {m}{n}",
    ))
}

fn buildConsoleConfig(level: LevelFilter) -> std::result::Result<Config, String> {
    let stdout = ConsoleAppender::builder()
        .target(Target::Stdout)
        .encoder(patternEncoder())
        .build();
    let stderr = ConsoleAppender::builder()
        .target(Target::Stderr)
        .encoder(patternEncoder())
        .build();
    Config::builder()
        .appender(
            Appender::builder()
                .filter(Box::new(ThresholdFilter::new(LevelFilter::Info)))
                .build("stdout", Box::new(stdout)),
        )
        .appender(
            Appender::builder()
                .filter(Box::new(minLevelFilter {
                    level: LevelFilter::Warn,
                }))
                .build("stderr", Box::new(stderr)),
        )
        .build(
            Root::builder()
                .appender("stdout")
                .appender("stderr")
                .build(level),
        )
        .map_err(|error| error.to_string())
}

fn buildFileConfig(level: LevelFilter, path: &PathBuf) -> std::result::Result<Config, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("创建日志目录失败 {}: {error}", parent.display()))?;
        }
    }
    let appender = FileAppender::builder()
        .append(true)
        .encoder(patternEncoder())
        .build(path)
        .map_err(|error| format!("打开日志文件失败 {}: {error}", path.display()))?;
    Config::builder()
        .appender(Appender::builder().build("file", Box::new(appender)))
        .build(Root::builder().appender("file").build(level))
        .map_err(|error| error.to_string())
}
