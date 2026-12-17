// 项目统一日志组件（层级作用域日志）。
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
//
// 层级模型：
//   - 一次用例调用是一个 trace，根 span 为用例名；
//   - 用例内部的业务流程调用是嵌套子 span；
//   - 每条日志携带 traceId / spanId / parentSpanId / depth / thread，并按 depth 缩进；
//   - 用例根只在出口记录一次失败，子流程不重复记录错误。

use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};

use super::appPaths::appPaths;
use crate::error::result;

static LOGGING_INIT: OnceLock<()> = OnceLock::new();
static NEXT_TRACE_SEQUENCE: AtomicU64 = AtomicU64::new(1);
static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static logContextCell: RefCell<Option<logThreadContext>> = const { RefCell::new(None) };
}

/* 组件释意：输出目标。 */
enum logOutput {
    console,
    file(PathBuf),
}

/* 组件释意：全局 logger 的输出端。 */
enum logDestination {
    console,
    file(Mutex<std::fs::File>),
}

/* 组件释意：层级日志的全局 logger。 */
struct hierarchicalLogger {
    level: LevelFilter,
    destination: logDestination,
}

/* 组件释意：一条日志在作用域树中的位置。 */
#[derive(Clone)]
struct logSpanView {
    traceId: String,
    spanId: u64,
    parentSpanId: u64,
    depth: usize,
    path: String,
}

/* 组件释意：作用域帧快照。 */
#[derive(Clone)]
struct logSpanSnapshot {
    spanId: u64,
    parentSpanId: u64,
    depth: usize,
    path: String,
}

/* 组件释意：一次用例调用共享的失败位置记录。 */
struct logTraceState {
    failedSpan: Mutex<Option<(usize, String)>>,
}

impl logTraceState {
    fn new() -> Self {
        Self {
            failedSpan: Mutex::new(None),
        }
    }

    fn recordFailure(&self, depth: usize, path: &str) {
        if let Ok(mut slot) = self.failedSpan.lock() {
            let shouldReplace = match slot.as_ref() {
                Some((currentDepth, _)) => depth > *currentDepth,
                None => true,
            };
            if shouldReplace {
                *slot = Some((depth, path.to_string()));
            }
        }
    }

    fn failedSpanPath(&self) -> Option<String> {
        self.failedSpan
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().map(|(_, path)| path.clone()))
    }
}

/* 组件释意：一个作用域帧（含开始时刻与共享 trace 状态）。 */
#[derive(Clone)]
struct logSpanFrame {
    snapshot: logSpanSnapshot,
    startedAt: Instant,
    traceState: Arc<logTraceState>,
}

impl logSpanFrame {
    fn root(useCase: &str) -> Self {
        Self {
            snapshot: logSpanSnapshot {
                spanId: nextSpanId(),
                parentSpanId: 0,
                depth: 0,
                path: useCase.to_string(),
            },
            startedAt: Instant::now(),
            traceState: Arc::new(logTraceState::new()),
        }
    }

    fn child(name: &str, parent: &logSpanFrame) -> Self {
        Self {
            snapshot: logSpanSnapshot {
                spanId: nextSpanId(),
                parentSpanId: parent.snapshot.spanId,
                depth: parent.snapshot.depth + 1,
                path: format!("{} > {}", parent.snapshot.path, name),
            },
            startedAt: Instant::now(),
            traceState: parent.traceState.clone(),
        }
    }
}

/* 组件释意：线程本地的当前 trace 与作用域栈。 */
#[derive(Clone)]
struct logThreadContext {
    traceId: String,
    stack: Vec<logSpanFrame>,
}

/* 组件释意：可跨线程传递的日志上下文快照。 */
#[derive(Clone)]
pub struct logContext {
    traceId: String,
    stack: Vec<logSpanFrame>,
}

/* 组件释意：恢复线程先前日志上下文的 RAII 守卫。 */
struct logThreadFrameGuard {
    previous: Option<logThreadContext>,
}

impl Drop for logThreadFrameGuard {
    fn drop(&mut self) {
        logContextCell.with(|cell| {
            *cell.borrow_mut() = self.previous.take();
        });
    }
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
    let destination = match resolveOutput()? {
        logOutput::console => logDestination::console,
        logOutput::file(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        format!("创建日志目录失败 {}: {error}", parent.display())
                    })?;
                }
            }
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .map_err(|error| format!("打开日志文件失败 {}: {error}", path.display()))?;
            logDestination::file(Mutex::new(file))
        }
    };
    log::set_boxed_logger(Box::new(hierarchicalLogger { level, destination }))
        .map_err(|error| error.to_string())?;
    log::set_max_level(level);
    Ok(())
}

impl Log for hierarchicalLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = formatLogRecord(record);
        match &self.destination {
            logDestination::console => {
                if record.level() == Level::Warn || record.level() == Level::Error {
                    let mut writer = std::io::stderr().lock();
                    let _ = writeLine(&mut writer, &line);
                } else {
                    let mut writer = std::io::stdout().lock();
                    let _ = writeLine(&mut writer, &line);
                }
            }
            logDestination::file(file) => {
                if let Ok(mut writer) = file.lock() {
                    let _ = writeLine(&mut *writer, &line);
                }
            }
        }
    }

    fn flush(&self) {
        match &self.destination {
            logDestination::console => {
                let _ = std::io::stdout().flush();
                let _ = std::io::stderr().flush();
            }
            logDestination::file(file) => {
                if let Ok(mut writer) = file.lock() {
                    let _ = writer.flush();
                }
            }
        }
    }
}

fn writeLine(writer: &mut dyn Write, line: &str) -> std::io::Result<()> {
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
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

fn nextTraceId() -> String {
    format!(
        "t{}-{}",
        std::process::id(),
        NEXT_TRACE_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

fn nextSpanId() -> u64 {
    NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed)
}

fn appendFields(message: &str, fields: &str) -> String {
    if fields.is_empty() {
        message.to_string()
    } else {
        format!("{message} {fields}")
    }
}

fn hasActiveContext() -> bool {
    logContextCell.with(|cell| cell.borrow().is_some())
}

fn enterContext(context: logThreadContext) -> logThreadFrameGuard {
    let previous = logContextCell.with(|cell| cell.replace(Some(context)));
    logThreadFrameGuard { previous }
}

/* 职责实现：以用例名开启一次 trace 根 span，并统一记录用例出口。 */
pub fn withUseCase<t>(useCase: &str, fields: &str, body: impl FnOnce() -> result<t>) -> result<t> {
    let frame = logSpanFrame::root(useCase);
    let traceState = frame.traceState.clone();
    let rootPath = frame.snapshot.path.clone();
    let startedAt = frame.startedAt;
    let context = logThreadContext {
        traceId: nextTraceId(),
        stack: vec![frame],
    };
    let _guard = enterContext(context);
    emitMessage(Level::Info, appendFields("开始", fields));
    let outcome = body();
    let durationMs = startedAt.elapsed().as_millis();
    match &outcome {
        Ok(_) => emitMessage(
            Level::Info,
            appendFields(&format!("成功 durationMs={durationMs}"), fields),
        ),
        Err(error) => {
            let failedSpan = traceState.failedSpanPath().unwrap_or(rootPath);
            emitMessage(
                Level::Error,
                appendFields(
                    &format!("失败 error={error} failedSpan={failedSpan} durationMs={durationMs}"),
                    fields,
                ),
            );
        }
    }
    outcome
}

/* 职责实现：在当前用例 trace 内开启一个业务流程子 span。 */
pub fn withFlow<t>(name: &str, fields: &str, body: impl FnOnce() -> result<t>) -> result<t> {
    if !hasActiveContext() {
        return withUseCase(name, fields, body);
    }
    let previous = logContextCell.with(|cell| cell.borrow().clone());
    let child = logContextCell.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let context = borrow.as_mut()?;
        let parent = context.stack.last()?.clone();
        let child = logSpanFrame::child(name, &parent);
        context.stack.push(child.clone());
        Some(child)
    });
    let Some(child) = child else {
        return withUseCase(name, fields, body);
    };
    let _guard = logThreadFrameGuard { previous };
    let startedAt = child.startedAt;
    emitMessage(Level::Debug, appendFields("开始", fields));
    let outcome = body();
    let durationMs = startedAt.elapsed().as_millis();
    match &outcome {
        Ok(_) => emitMessage(
            Level::Info,
            appendFields(&format!("完成 durationMs={durationMs}"), fields),
        ),
        Err(_) => {
            child
                .traceState
                .recordFailure(child.snapshot.depth, &child.snapshot.path);
            emitMessage(
                Level::Debug,
                appendFields(&format!("失败 durationMs={durationMs}"), fields),
            );
        }
    }
    outcome
}

/* 职责实现：捕获当前线程的日志上下文，供工作线程继承。 */
pub fn captureContext() -> Option<logContext> {
    logContextCell.with(|cell| {
        cell.borrow().as_ref().map(|context| logContext {
            traceId: context.traceId.clone(),
            stack: context.stack.clone(),
        })
    })
}

/* 职责实现：在给定上下文快照下执行工作线程代码，返回后恢复原上下文。 */
pub fn withCapturedContext<t>(context: Option<logContext>, body: impl FnOnce() -> t) -> t {
    let previous = logContextCell.with(|cell| {
        cell.replace(context.map(|context| logThreadContext {
            traceId: context.traceId,
            stack: context.stack,
        }))
    });
    let _guard = logThreadFrameGuard { previous };
    body()
}

fn emitMessage(level: Level, message: String) {
    log::logger().log(
        &Record::builder()
            .args(format_args!("{}", message))
            .level(level)
            .target(module_path!())
            .build(),
    );
}

fn sanitizeMessage(message: &str) -> String {
    message.replace('\r', "\\r").replace('\n', "\\n")
}

fn formatLogRecord(record: &Record) -> String {
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
    let threadName = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    let message = record.args().to_string();
    let view = currentSpanView();
    formatLogLine(
        &timestamp,
        record.level(),
        &message,
        view.as_ref(),
        &threadName,
    )
}

fn formatLogLine(
    timestamp: &str,
    level: Level,
    message: &str,
    view: Option<&logSpanView>,
    threadName: &str,
) -> String {
    let message = sanitizeMessage(message);
    match view {
        Some(current) => {
            let indent = "  ".repeat(current.depth);
            format!(
                "{timestamp} [{level}] [traceId={} spanId={} parentSpanId={} depth={} thread={threadName}] {indent}{} | {message}",
                current.traceId,
                current.spanId,
                current.parentSpanId,
                current.depth,
                current.path
            )
        }
        None => format!(
            "{timestamp} [{level}] [traceId=- spanId=0 parentSpanId=0 depth=0 thread={threadName}] system | {message}"
        ),
    }
}

fn currentSpanView() -> Option<logSpanView> {
    logContextCell.with(|cell| {
        let borrow = cell.borrow();
        let context = borrow.as_ref()?;
        let frame = context.stack.last()?;
        Some(logSpanView {
            traceId: context.traceId.clone(),
            spanId: frame.snapshot.spanId,
            parentSpanId: frame.snapshot.parentSpanId,
            depth: frame.snapshot.depth,
            path: frame.snapshot.path.clone(),
        })
    })
}

#[cfg(test)]
mod loggingTest {
    use super::*;
    use std::fs;

    #[test]
    fn formatterRendersHierarchy() {
        let parent = logSpanView {
            traceId: "t1-1".to_string(),
            spanId: 2,
            parentSpanId: 1,
            depth: 1,
            path: "backUpRepo > transaction".to_string(),
        };
        let line = formatLogLine(
            "2026-01-01 00:00:00.000",
            Level::Info,
            "完成 durationMs=1",
            Some(&parent),
            "main",
        );
        assert_eq!(
            line,
            "2026-01-01 00:00:00.000 [INFO] [traceId=t1-1 spanId=2 parentSpanId=1 depth=1 thread=main]   backUpRepo > transaction | 完成 durationMs=1"
        );
        let systemLine =
            formatLogLine("2026-01-01 00:00:00.000", Level::Warn, "a\nb", None, "main");
        assert_eq!(
            systemLine,
            "2026-01-01 00:00:00.000 [WARN] [traceId=- spanId=0 parentSpanId=0 depth=0 thread=main] system | a\\nb"
        );
    }

    fn normalizeLogLine(line: &str) -> String {
        let (_, afterTimestamp) = line.split_once(" [").expect("timestamp separator");
        let (levelPart, afterLevel) = afterTimestamp.split_once("] ").expect("level separator");
        let (contextPart, payload) = afterLevel.split_once("] ").expect("context separator");
        let depthPart = contextPart
            .split_whitespace()
            .find(|part| part.starts_with("depth="))
            .expect("depth field");
        let (pathAndIndent, message) = payload.split_once(" | ").expect("message separator");
        let mut normalizedMessage = String::new();
        let mut rest = message;
        while let Some(index) = rest.find("durationMs=") {
            normalizedMessage.push_str(&rest[..index + "durationMs=".len()]);
            normalizedMessage.push('*');
            rest = &rest[index + "durationMs=".len()..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            rest = &rest[end..];
        }
        normalizedMessage.push_str(rest);
        format!("[{levelPart}] <{depthPart}> {pathAndIndent} | {normalizedMessage}")
    }

    #[test]
    fn hierarchicalLoggingVisualTest() {
        initialize();
        let logFile = defaultTestLogDir().join("test.log");

        let okOutcome: result<()> = withUseCase("demoUseCase", "repoId=7", || {
            withFlow("transaction", "repoId=7", || {
                withFlow("loadRepo", "repoId=7", || Ok(()))?;
                withFlow("saveRepo", "repoId=7", || Ok(()))?;
                Ok(())
            })?;
            Ok(())
        });
        assert!(okOutcome.is_ok());
        let errOutcome: result<()> = withUseCase("failedUseCase", "repoId=9", || {
            withFlow("transaction", "repoId=9", || {
                withFlow("firstStep", "repoId=9", || Ok(()))?;
                withFlow("failingStep", "repoId=9", || {
                    Err(crate::error::error::illegalArgumentOf("boom"))
                })
            })
        });
        assert!(errOutcome.is_err());
        let threadOutcome: result<()> = withUseCase("threadUseCase", "", || {
            let context = captureContext();
            let handle = std::thread::Builder::new()
                .name("worker".to_string())
                .spawn(move || {
                    withCapturedContext(context, || withFlow("workerStep", "", || Ok(())))
                })
                .expect("spawn worker");
            handle.join().expect("join worker")
        });
        assert!(threadOutcome.is_ok());

        let content = fs::read_to_string(&logFile).expect("read log file");
        let ourLines: Vec<&str> = content
            .lines()
            .filter(|line| {
                line.contains("demoUseCase")
                    || line.contains("failedUseCase")
                    || line.contains("threadUseCase")
            })
            .collect();
        let lines: Vec<String> = ourLines.iter().copied().map(normalizeLogLine).collect();
        let successLines: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("demoUseCase"))
            .cloned()
            .collect();
        assert_eq!(
            successLines,
            vec![
                "[INFO] <depth=0> demoUseCase | 开始 repoId=7".to_string(),
                "[INFO] <depth=2>     demoUseCase > transaction > loadRepo | 完成 durationMs=* repoId=7"
                    .to_string(),
                "[INFO] <depth=2>     demoUseCase > transaction > saveRepo | 完成 durationMs=* repoId=7"
                    .to_string(),
                "[INFO] <depth=1>   demoUseCase > transaction | 完成 durationMs=* repoId=7"
                    .to_string(),
                "[INFO] <depth=0> demoUseCase | 成功 durationMs=* repoId=7".to_string(),
            ]
        );
        let failedLines: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("failedUseCase"))
            .cloned()
            .collect();
        assert_eq!(
            failedLines,
            vec![
                "[INFO] <depth=0> failedUseCase | 开始 repoId=9".to_string(),
                "[INFO] <depth=2>     failedUseCase > transaction > firstStep | 完成 durationMs=* repoId=9".to_string(),
                "[ERROR] <depth=0> failedUseCase | 失败 error=boom failedSpan=failedUseCase > transaction > failingStep durationMs=* repoId=9".to_string(),
            ]
        );
        let threadLines: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("threadUseCase"))
            .cloned()
            .collect();
        assert_eq!(
            threadLines,
            vec![
                "[INFO] <depth=0> threadUseCase | 开始".to_string(),
                "[INFO] <depth=1>   threadUseCase > workerStep | 完成 durationMs=*".to_string(),
                "[INFO] <depth=0> threadUseCase | 成功 durationMs=*".to_string(),
            ]
        );
        let rawThreadLines: Vec<&str> = ourLines
            .iter()
            .copied()
            .filter(|line| line.contains("threadUseCase"))
            .collect();
        let rootTrace = rawThreadLines[0]
            .split("[traceId=")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .expect("root trace id");
        let workerLine = rawThreadLines
            .iter()
            .find(|line| line.contains("workerStep"))
            .expect("worker line");
        assert!(workerLine.contains(&format!("traceId={rootTrace} ")));
        assert!(workerLine.contains("thread=worker]"));
        assert_eq!(
            rawThreadLines
                .iter()
                .filter(|line| line.contains("[ERROR]"))
                .count(),
            0
        );
        let failedErrorCount = ourLines
            .iter()
            .filter(|line| line.contains("failedUseCase") && line.contains("[ERROR]"))
            .count();
        assert_eq!(failedErrorCount, 1);
    }
}
