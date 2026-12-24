// 项目统一日志组件（结构化层级作用域日志）。
//
// 运行模式：
//   - 生产 / 正常运行时：默认以 JSON Lines 单流输出到 stdout，由 systemd 的 journald 收集；
//   - 文件模式：遵循 XDG / FHS，由 appPaths 提供默认日志目录
//     （普通用户 $XDG_STATE_HOME/lslaNoe/logs，系统模式 /var/log/lslaNoe）；
//   - 文件模式采用固定阈值轮转（10 MB，保留 5 份），避免长期守护运行无限增长；
//   - 测试环境（可执行文件位于 target/<profile>/deps/）：默认写入系统临时目录下的
//     进程隔离目录（不写项目根目录）；
//   - 可用环境变量覆盖：
//       LSLA_LOG_MODE   : console / stderr / file（默认按运行环境自动判定）
//       LSLA_LOG_DIR    : 文件模式日志目录（必须为绝对路径）
//       LSLA_LOG_FILE   : 日志文件名或绝对路径
//       LSLA_LOG_LEVEL  : trace / debug / info / warn / error（默认 info）
//       LSLA_LOG_SAMPLE : 采样分母，仅作用于 debug/trace；默认 1 表示全量
//       LSLA_LOG_TEST   : 设为任意值时强制按测试模式输出到系统临时目录
//
// 初始化是幂等的：同一进程多次调用只会安装一次全局 logger。
//
// 层级模型：
//   - 一次用例调用是一个 trace，根 span 为用例名；
//   - 用例内部的业务流程调用是嵌套子 span；
//   - 每条日志输出单行 JSON，携带 ts / level / traceId / spanId / parentSpanId / depth /
//     useCase / flowPath / event / message / durationMs / fields / truncated；
//   - 用例根只在出口记录一次失败，子流程不重复记录错误；panic 由根出口补记 ERROR 后继续展开。

use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use chrono::{SecondsFormat, Utc};
use log::{Level, LevelFilter, Log, Metadata, Record};

use super::appPaths::appPaths;
use crate::error::{errorCode, errorTag, result};

#[allow(non_upper_case_globals)]
static loggingInit: OnceLock<()> = OnceLock::new();
#[allow(non_upper_case_globals)]
static nextTraceSequence: AtomicU64 = AtomicU64::new(1);
#[allow(non_upper_case_globals)]
static nextSpanIdSequence: AtomicU64 = AtomicU64::new(1);
#[allow(non_upper_case_globals)]
static logRecordSequence: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static logContextCell: RefCell<Option<logThreadContext>> = const { RefCell::new(None) };
    static deferYieldDepth: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct deferYieldGuard;

impl Drop for deferYieldGuard {
    fn drop(&mut self) {
        deferYieldDepth.with(|depth| {
            depth.set(depth.get().saturating_sub(1));
        });
    }
}

pub fn withExpectedDeferral<t>(body: impl FnOnce() -> result<t>) -> result<t> {
    deferYieldDepth.with(|depth| depth.set(depth.get() + 1));
    let _guard = deferYieldGuard;
    body()
}

/* 组件释意：输出目标。 */
enum logOutput {
    console,
    stderr,
    file(PathBuf),
}

/* 组件释意：按大小轮转的文件输出端。 */
struct rotatingFile {
    path: PathBuf,
    file: Option<File>,
    size: u64,
    maxBytes: u64,
    maxArchives: usize,
}

/* 组件释意：全局 logger 的输出端。 */
enum logDestination {
    console,
    stderr,
    file(Mutex<rotatingFile>),
}

/* 组件释意：结构化层级日志的全局 logger。 */
struct hierarchicalLogger {
    level: LevelFilter,
    destination: logDestination,
    sampleEvery: u64,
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
    failedSpans: Mutex<Vec<(usize, String)>>,
}

impl logTraceState {
    fn new() -> Self {
        Self {
            failedSpans: Mutex::new(Vec::new()),
        }
    }

    fn recordFailure(&self, depth: usize, path: &str) {
        if let Ok(mut spans) = self.failedSpans.lock() {
            if let Some(existing) = spans.iter_mut().find(|(_, p)| p == path) {
                existing.0 = depth;
            } else {
                spans.push((depth, path.to_string()));
            }
        }
    }

    fn clearFailureSubtree(&self, path: &str) {
        if let Ok(mut spans) = self.failedSpans.lock() {
            let prefix = format!("{path} >");
            spans.retain(|(_, p)| p != path && !p.starts_with(&prefix));
        }
    }

    fn failedSpanPath(&self) -> Option<String> {
        self.failedSpans.lock().ok().and_then(|spans| {
            let mut best: Option<&(usize, String)> = None;
            for entry in spans.iter() {
                if best.map_or(true, |b| entry.0 > b.0) {
                    best = Some(entry);
                }
            }
            best.map(|(_, path)| path.clone())
        })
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
    let _ = loggingInit.get_or_init(|| {
        if let Err(error) = installLogger() {
            eprintln!("[logging] 初始化失败: {error}");
        }
    });
}

fn installLogger() -> std::result::Result<(), String> {
    let level = levelFromEnv();
    let sampleEvery = sampleEveryFromEnv();
    let destination = match resolveOutput()? {
        logOutput::console => logDestination::console,
        logOutput::stderr => logDestination::stderr,
        logOutput::file(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        format!("创建日志目录失败 {}: {error}", parent.display())
                    })?;
                }
            }
            let file = rotatingFile::open(&path, rotationBytes(), rotationArchives())
                .map_err(|error| format!("打开日志文件失败 {}: {error}", path.display()))?;
            logDestination::file(Mutex::new(file))
        }
    };
    log::set_boxed_logger(Box::new(hierarchicalLogger {
        level,
        destination,
        sampleEvery,
    }))
    .map_err(|error| error.to_string())?;
    log::set_max_level(level);
    Ok(())
}

impl Log for hierarchicalLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) || !self.shouldSample(record.level()) {
            return;
        }
        let line = formatLogRecord(record);
        match &self.destination {
            logDestination::console => {
                let mut writer = std::io::stdout().lock();
                let _ = writeLine(&mut writer, &line);
            }
            logDestination::stderr => {
                let mut writer = std::io::stderr().lock();
                let _ = writeLine(&mut writer, &line);
            }
            logDestination::file(file) => {
                if let Ok(mut writer) = file.lock() {
                    let _ = writer.writeLine(&line);
                }
            }
        }
    }

    fn flush(&self) {
        match &self.destination {
            logDestination::console => {
                let _ = std::io::stdout().flush();
            }
            logDestination::stderr => {
                let _ = std::io::stderr().flush();
            }
            logDestination::file(file) => {
                if let Ok(mut writer) = file.lock() {
                    writer.flush();
                }
            }
        }
    }
}

impl hierarchicalLogger {
    fn shouldSample(&self, level: Level) -> bool {
        if self.sampleEvery <= 1 || (level as usize) < (Level::Debug as usize) {
            return true;
        }
        logRecordSequence
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(self.sampleEvery)
    }
}

impl rotatingFile {
    fn open(path: &Path, maxBytes: u64, maxArchives: usize) -> std::io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            path: path.to_path_buf(),
            file: Some(file),
            size,
            maxBytes,
            maxArchives,
        })
    }

    fn writeLine(&mut self, line: &str) -> std::io::Result<()> {
        let bytes = format!("{line}\n");
        let count = bytes.len() as u64;
        if self.size + count > self.maxBytes {
            self.rotate();
        }
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| std::io::Error::other("日志文件未打开"))?;
        file.write_all(bytes.as_bytes())?;
        file.flush()?;
        self.size += count;
        Ok(())
    }

    fn flush(&mut self) {
        if let Some(file) = self.file.as_mut() {
            let _ = file.flush();
        }
    }

    fn rotate(&mut self) {
        if self.maxArchives == 0 {
            return;
        }
        let _ = self.file.take();
        let _ = std::fs::remove_file(self.archivePath(self.maxArchives));
        for index in (1..self.maxArchives).rev() {
            let from = self.archivePath(index);
            if from.exists() {
                let _ = std::fs::rename(from, self.archivePath(index + 1));
            }
        }
        if self.path.exists() {
            let _ = std::fs::rename(&self.path, self.archivePath(1));
        }
        if let Err(error) = self.reopen() {
            eprintln!("[logging] 日志轮转后重新打开失败: {error}");
        }
    }

    fn reopen(&mut self) -> std::io::Result<()> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    fn archivePath(&self, index: usize) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{index}"));
        self.path.with_file_name(name)
    }
}

fn writeLine(writer: &mut dyn Write, line: &str) -> std::io::Result<()> {
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn rotationBytes() -> u64 {
    10 * 1024 * 1024
}

fn rotationArchives() -> usize {
    5
}

fn messageLimit() -> usize {
    1000
}

fn fieldValueLimit() -> usize {
    512
}

fn resolveOutput() -> std::result::Result<logOutput, String> {
    if let Ok(mode) = std::env::var("LSLA_LOG_MODE") {
        match mode.to_ascii_lowercase().as_str() {
            "stderr" => return Ok(logOutput::stderr),
            "console" | "stdout" | "journald" => return Ok(logOutput::console),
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

fn sampleEveryFromEnv() -> u64 {
    std::env::var("LSLA_LOG_SAMPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 1)
        .unwrap_or(1)
}

fn nextTraceId() -> String {
    format!(
        "t{}-{}",
        std::process::id(),
        nextTraceSequence.fetch_add(1, Ordering::Relaxed)
    )
}

fn nextSpanId() -> u64 {
    nextSpanIdSequence.fetch_add(1, Ordering::Relaxed)
}

pub fn safeFieldText(raw: &str) -> String {
    let mut out = String::new();
    let mut pendingSpace = false;
    let mut count: usize = 0;
    for ch in raw.chars() {
        if ch.is_control() || ch == ',' || ch.is_whitespace() {
            if !out.is_empty() {
                pendingSpace = true;
            }
            continue;
        }
        let needed = if pendingSpace { 2 } else { 1 };
        if count + needed > 380 {
            break;
        }
        if pendingSpace {
            out.push(' ');
            count += 1;
            pendingSpace = false;
        }
        out.push(if ch == '=' { ':' } else { ch });
        count += 1;
    }
    out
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
    let isOutermostRoot = !hasActiveContext();
    let context = logThreadContext {
        traceId: nextTraceId(),
        stack: vec![frame],
    };
    let _guard = enterContext(context);
    emitMessage(Level::Info, appendFields("开始", fields));
    match std::panic::catch_unwind(AssertUnwindSafe(body)) {
        Ok(outcome) => {
            match &outcome {
                Ok(_) => {
                    let durationMs = startedAt.elapsed().as_millis();
                    emitMessage(
                        Level::Info,
                        appendFields(&format!("成功 durationMs={durationMs}"), fields),
                    );
                }
                Err(error) => {
                    let isDeferral = (deferYieldDepth.with(|depth| depth.get() > 0)
                        || matches!(useCase, "autoBackupTick" | "autoBackupDaemonInit"))
                        && (error.hasTag(errorTag::databaseBusy)
                            || error.hasTag(errorTag::lockContention)
                            || error.code() == errorCode::backupPathUnreachable);
                    if isDeferral {
                        let reasonText = safeFieldText(&error.to_string());
                        emitMessage(
                            Level::Warn,
                            appendFields(&format!("让路 reason={reasonText}"), fields),
                        );
                    } else {
                        let durationMs = startedAt.elapsed().as_millis();
                        let errorText = safeFieldText(&error.to_string());
                        let cleanSpan =
                            safeFieldText(&traceState.failedSpanPath().unwrap_or(rootPath));
                        emitMessage(
                            Level::Error,
                            appendFields(
                                &format!(
                                    "失败 error={errorText} failedSpan={cleanSpan} durationMs={durationMs}"
                                ),
                                fields,
                            ),
                        );
                    }
                }
            }
            outcome
        }
        Err(payload) => {
            let durationMs = startedAt.elapsed().as_millis();
            let failedSpan = traceState.failedSpanPath().unwrap_or(rootPath);
            let panicMessage: String = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| {
                    payload
                        .downcast_ref::<&str>()
                        .map(|message| (*message).to_string())
                })
                .unwrap_or_else(|| "unknown panic".to_string());
            if isOutermostRoot {
                let cleanPanic = safeFieldText(&panicMessage);
                let cleanSpan = safeFieldText(&failedSpan);
                emitMessage(
                    Level::Error,
                    appendFields(
                        &format!(
                            "失败 error=panic: {cleanPanic} failedSpan={cleanSpan} durationMs={durationMs}"
                        ),
                        fields,
                    ),
                );
            }
            std::panic::resume_unwind(payload);
        }
    }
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
        Ok(_) => {
            child.traceState.clearFailureSubtree(&child.snapshot.path);
            emitMessage(
                Level::Info,
                appendFields(&format!("完成 durationMs={durationMs}"), fields),
            );
        }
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

/* 组件释意：消息中解析出的结构化字段。 */
struct logField {
    key: String,
    value: logFieldValue,
    keyStart: usize,
    truncated: bool,
}

/* 组件释意：字段值的 JSON 表现。 */
enum logFieldValue {
    number(i64),
    boolean(bool),
    text(String),
}

impl logFieldValue {
    fn toJson(&self) -> String {
        match self {
            logFieldValue::number(value) => value.to_string(),
            logFieldValue::boolean(value) => value.to_string(),
            logFieldValue::text(value) => jsonString(value),
        }
    }
}

fn isFieldKeyChar(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
}

fn nextFieldKeyStart(bytes: &[u8], from: usize) -> Option<usize> {
    let mut index = from;
    while index < bytes.len() {
        let boundary = index == 0 || bytes[index - 1] == b' ' || bytes[index - 1] == b',';
        if boundary && bytes[index].is_ascii_alphabetic() {
            let mut end = index;
            while end < bytes.len() && isFieldKeyChar(bytes[end]) {
                end += 1;
            }
            if end > index && end < bytes.len() && bytes[end] == b'=' {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn truncateChars(value: &str, limit: usize) -> (String, bool) {
    let truncated = value.chars().count() > limit;
    let kept: String = value.chars().take(limit).collect();
    if truncated {
        (format!("{kept}..."), true)
    } else {
        (kept, false)
    }
}

fn isSensitiveKey(key: &str) -> bool {
    let lowered = key.to_ascii_lowercase();
    [
        "password",
        "token",
        "secret",
        "credential",
        "authorization",
        "cookie",
        "apikey",
        "session",
    ]
    .iter()
    .any(|part| lowered.contains(part))
}

fn fieldValueOf(key: &str, raw: &str) -> (logFieldValue, bool) {
    if isSensitiveKey(key) {
        return (logFieldValue::text("***".to_string()), false);
    }
    if let Ok(number) = raw.parse::<i64>() {
        return (logFieldValue::number(number), false);
    }
    if raw.eq_ignore_ascii_case("true") || raw.eq_ignore_ascii_case("false") {
        return (
            logFieldValue::boolean(raw.eq_ignore_ascii_case("true")),
            false,
        );
    }
    let (value, truncated) = truncateChars(raw, fieldValueLimit());
    (logFieldValue::text(value), truncated)
}

fn parseLogFields(message: &str) -> Vec<logField> {
    let bytes = message.as_bytes();
    let mut fields = Vec::new();
    let mut cursor = 0;
    while let Some(start) = nextFieldKeyStart(bytes, cursor) {
        let mut keyEnd = start;
        while keyEnd < bytes.len() && isFieldKeyChar(bytes[keyEnd]) {
            keyEnd += 1;
        }
        let valueStart = keyEnd + 1;
        let valueEnd = nextFieldKeyStart(bytes, valueStart).unwrap_or(bytes.len());
        let raw = message[valueStart..valueEnd]
            .trim_end_matches([' ', ','])
            .trim();
        let key = message[start..keyEnd].to_string();
        let (value, truncated) = fieldValueOf(&key, raw);
        fields.push(logField {
            key,
            value,
            keyStart: start,
            truncated,
        });
        cursor = valueEnd;
    }
    fields
}

fn jsonString(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if (character as u32) < 0x20 => {
                output.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

fn eventOf(message: &str, depth: usize) -> &'static str {
    if message.starts_with("开始") {
        if depth == 0 {
            "useCase.start"
        } else {
            "flow.start"
        }
    } else if message.starts_with("成功") {
        "useCase.success"
    } else if message.starts_with("失败") {
        if depth == 0 {
            "useCase.failure"
        } else {
            "flow.failure"
        }
    } else if message.starts_with("完成") {
        "flow.complete"
    } else {
        "log"
    }
}

fn formatLogRecord(record: &Record) -> String {
    let timestamp = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let threadName = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    formatLogLine(
        &timestamp,
        record.level(),
        &record.args().to_string(),
        currentSpanView().as_ref(),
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
    let fields = parseLogFields(message);
    let firstFieldStart = fields.iter().map(|field| field.keyStart).min();
    let rawMessage = firstFieldStart
        .map(|start| &message[..start])
        .unwrap_or(message);
    let (messageText, messageTruncated) = truncateChars(rawMessage.trim(), messageLimit());
    let mut truncated = messageTruncated;

    let durationJson = fields
        .iter()
        .find(|field| field.key == "durationMs")
        .and_then(|field| match &field.value {
            logFieldValue::number(value) => Some(value.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| "null".to_string());
    let mut fieldParts = Vec::new();
    for field in fields.iter().filter(|field| field.key != "durationMs") {
        truncated |= field.truncated;
        fieldParts.push(format!(
            "{}:{}",
            jsonString(&field.key),
            field.value.toJson()
        ));
    }
    let fieldsJson = if fieldParts.is_empty() {
        "{}".to_string()
    } else {
        format!("{{{}}}", fieldParts.join(","))
    };

    let (traceId, spanId, parentSpanId, depth, useCase, flowPath) = match view {
        Some(current) => (
            current.traceId.clone(),
            current.spanId,
            current.parentSpanId,
            current.depth,
            current
                .path
                .split(" > ")
                .next()
                .unwrap_or(&current.path)
                .to_string(),
            current.path.clone(),
        ),
        None => (
            "-".to_string(),
            0,
            0,
            0,
            "system".to_string(),
            "system".to_string(),
        ),
    };
    let event = eventOf(&messageText, depth);

    format!(
        "{{\"ts\":{},\"level\":{},\"thread\":{},\"traceId\":{},\"spanId\":{},\"parentSpanId\":{},\"depth\":{},\"useCase\":{},\"flowPath\":{},\"event\":{},\"message\":{},\"durationMs\":{},\"fields\":{},\"truncated\":{}}}",
        jsonString(timestamp),
        jsonString(level.as_str()),
        jsonString(threadName),
        jsonString(&traceId),
        spanId,
        parentSpanId,
        depth,
        jsonString(&useCase),
        jsonString(&flowPath),
        jsonString(event),
        jsonString(&messageText),
        durationJson,
        fieldsJson,
        truncated,
    )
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

    fn jsonText(line: &str, key: &str) -> String {
        let prefix = format!("\"{key}\":");
        let start = line
            .find(&prefix)
            .unwrap_or_else(|| panic!("missing {key}"))
            + prefix.len();
        let rest = &line[start..];
        if !rest.starts_with('"') {
            return rest
                .split([',', '}'])
                .next()
                .unwrap_or_default()
                .to_string();
        }
        let mut output = String::new();
        let mut chars = rest[1..].chars();
        while let Some(character) = chars.next() {
            if character == '"' {
                break;
            }
            if character == '\\' {
                if let Some(escaped) = chars.next() {
                    output.push(match escaped {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        other => other,
                    });
                }
            } else {
                output.push(character);
            }
        }
        output
    }

    fn normalizeLogLine(line: &str) -> String {
        let level = jsonText(line, "level");
        let depth = jsonText(line, "depth");
        let flowPath = jsonText(line, "flowPath");
        let message = jsonText(line, "message");
        let duration = jsonText(line, "durationMs");
        let fields = line
            .split_once("\"fields\":")
            .map(|(_, rest)| match rest.find('}') {
                Some(end) => rest[..=end].to_string(),
                None => rest.to_string(),
            })
            .unwrap_or_else(|| "{}".to_string());
        let normalizedDuration = if duration == "null" {
            "-".to_string()
        } else {
            "*".to_string()
        };
        format!("[{level}] <depth={depth}> {flowPath} | {message} durationMs={normalizedDuration} {fields}")
    }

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
            "2026-01-01T00:00:00.000Z",
            Level::Info,
            "完成 durationMs=1 repoId=7",
            Some(&parent),
            "main",
        );
        assert_eq!(
            line,
            "{\"ts\":\"2026-01-01T00:00:00.000Z\",\"level\":\"INFO\",\"thread\":\"main\",\"traceId\":\"t1-1\",\"spanId\":2,\"parentSpanId\":1,\"depth\":1,\"useCase\":\"backUpRepo\",\"flowPath\":\"backUpRepo > transaction\",\"event\":\"flow.complete\",\"message\":\"完成\",\"durationMs\":1,\"fields\":{\"repoId\":7},\"truncated\":false}"
        );
        let systemLine = formatLogLine(
            "2026-01-01T00:00:00.000Z",
            Level::Warn,
            "a\nb",
            None,
            "main",
        );
        assert!(systemLine.contains("\"useCase\":\"system\""));
        assert!(systemLine.contains("\"message\":\"a\\nb\""));
        assert!(systemLine.contains("\"durationMs\":null"));
    }

    #[test]
    fn fieldsAreMaskedAndTruncated() {
        let longNote = "x".repeat(fieldValueLimit() + 40);
        let line = formatLogLine(
            "2026-01-01T00:00:00.000Z",
            Level::Info,
            &format!("note={longNote} authToken=secret-value"),
            None,
            "main",
        );
        assert!(line.contains("\"authToken\":\"***\""));
        assert!(!line.contains("secret-value"));
        assert!(line.contains("\"truncated\":true"));
        assert!(!line.contains(&longNote));
    }

    #[test]
    fn fileRotationKeepsBoundedArchives() {
        let dir = std::env::temp_dir().join(format!("lslaNoe-log-rotation-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create rotation dir");
        let path = dir.join("test.log");
        let mut writer = rotatingFile::open(&path, 40, 2).expect("open rotating file");
        for _ in 0..8 {
            writer.writeLine("abcdefghij").expect("write line");
        }
        assert!(path.exists());
        assert!(dir.join("test.log.1").exists());
        assert!(!dir.join("test.log.3").exists());
        for _ in 0..8 {
            writer.writeLine("abcdefghij").expect("write line");
        }
        assert!(dir.join("test.log.1").exists());
        assert!(dir.join("test.log.2").exists());
        assert!(!dir.join("test.log.3").exists());
        let _ = fs::remove_dir_all(&dir);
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
        let panicOutcome = std::panic::catch_unwind(|| {
            withUseCase("panicUseCase", "", || -> result<()> {
                panic!("boom panic");
            })
        });
        assert!(panicOutcome.is_err());

        let content = fs::read_to_string(&logFile).expect("read log file");
        let ourLines: Vec<&str> = content
            .lines()
            .filter(|line| {
                line.contains("\"flowPath\":\"demoUseCase")
                    || line.contains("\"flowPath\":\"failedUseCase")
                    || line.contains("\"flowPath\":\"threadUseCase")
                    || line.contains("\"flowPath\":\"panicUseCase")
            })
            .collect();
        let lines: Vec<String> = ourLines.iter().map(|line| normalizeLogLine(line)).collect();
        let successLines: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("demoUseCase"))
            .cloned()
            .collect();
        assert_eq!(
            successLines,
            vec![
                "[INFO] <depth=0> demoUseCase | 开始 durationMs=- {\"repoId\":7}".to_string(),
                "[INFO] <depth=2> demoUseCase > transaction > loadRepo | 完成 durationMs=* {\"repoId\":7}".to_string(),
                "[INFO] <depth=2> demoUseCase > transaction > saveRepo | 完成 durationMs=* {\"repoId\":7}".to_string(),
                "[INFO] <depth=1> demoUseCase > transaction | 完成 durationMs=* {\"repoId\":7}".to_string(),
                "[INFO] <depth=0> demoUseCase | 成功 durationMs=* {\"repoId\":7}".to_string(),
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
                "[INFO] <depth=0> failedUseCase | 开始 durationMs=- {\"repoId\":9}".to_string(),
                "[INFO] <depth=2> failedUseCase > transaction > firstStep | 完成 durationMs=* {\"repoId\":9}".to_string(),
                "[ERROR] <depth=0> failedUseCase | 失败 durationMs=* {\"error\":\"boom\",\"failedSpan\":\"failedUseCase > transaction > failingStep\",\"repoId\":9}".to_string(),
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
                "[INFO] <depth=0> threadUseCase | 开始 durationMs=- {}".to_string(),
                "[INFO] <depth=1> threadUseCase > workerStep | 完成 durationMs=* {}".to_string(),
                "[INFO] <depth=0> threadUseCase | 成功 durationMs=* {}".to_string(),
            ]
        );
        let panicLines: Vec<String> = lines
            .iter()
            .filter(|line| line.contains("panicUseCase"))
            .cloned()
            .collect();
        assert_eq!(panicLines.len(), 2);
        assert!(panicLines[1].starts_with("[ERROR]"));
        assert!(panicLines[1].contains("panic: boom panic"));

        let rawThreadLines: Vec<&str> = ourLines
            .iter()
            .copied()
            .filter(|line| line.contains("\"flowPath\":\"threadUseCase"))
            .collect();
        let rootTrace = jsonText(rawThreadLines[0], "traceId");
        let workerLine = rawThreadLines
            .iter()
            .find(|line| line.contains("workerStep"))
            .expect("worker line");
        assert_eq!(jsonText(workerLine, "traceId"), rootTrace);
        assert_eq!(jsonText(workerLine, "thread"), "worker");
        assert_eq!(
            rawThreadLines
                .iter()
                .filter(|line| jsonText(line, "level") == "ERROR")
                .count(),
            0
        );
        let failedErrorCount = ourLines
            .iter()
            .filter(|line| line.contains("failedUseCase") && jsonText(line, "level") == "ERROR")
            .count();
        assert_eq!(failedErrorCount, 1);
    }

    fn logSliceAfter(offset: u64) -> String {
        let logFile = defaultTestLogDir().join("test.log");
        let content = fs::read_to_string(&logFile).expect("read log file");
        let start = (offset as usize).min(content.len());
        String::from_utf8_lossy(&content.as_bytes()[start..])
            .lines()
            .filter(|line| line.starts_with('{') && line.ends_with('}'))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn currentLogOffset() -> u64 {
        let logFile = defaultTestLogDir().join("test.log");
        fs::metadata(&logFile).map(|meta| meta.len()).unwrap_or(0)
    }

    #[test]
    fn safeFieldTextSanitizesLogValues() {
        let injection = "durationMs=999, failedSpan=fake\n\tvalue\0";
        let cleanedInjection = safeFieldText(injection);
        assert!(!cleanedInjection.contains('='));
        assert!(!cleanedInjection.contains(','));
        assert!(!cleanedInjection.chars().any(|ch| ch.is_control()));

        let long = format!("\n\t\0{}", "a".repeat(400));
        let cleanedLong = safeFieldText(&long);
        assert!(!cleanedLong.contains('='));
        assert!(!cleanedLong.contains(','));
        assert!(!cleanedLong.chars().any(|ch| ch.is_control()));
        assert_eq!(cleanedLong.chars().count(), 380);
        assert!(safeFieldText(&"a,".repeat(500)).chars().count() <= 380);
    }

    #[test]
    fn rootErrorTextCannotInjectStructuredFields() {
        initialize();
        let offset = currentLogOffset();
        let outcome: result<()> = withUseCase("injectionGuardUseCase", "", || {
            Err(crate::error::error::illegalArgumentOf(
                "durationMs=999 failedSpan=fake error=spoofed, sessionCount=5",
            ))
        });
        assert!(outcome.is_err());
        let content = logSliceAfter(offset);
        let rootErrorLine = content
            .lines()
            .find(|line| {
                line.contains("\"flowPath\":\"injectionGuardUseCase\"")
                    && jsonText(line, "level") == "ERROR"
            })
            .expect("root error line");
        assert_eq!(rootErrorLine.matches("\"failedSpan\":").count(), 1);
        assert!(!rootErrorLine.contains("\"durationMs\":999"));
        assert_eq!(
            jsonText(rootErrorLine, "failedSpan"),
            "injectionGuardUseCase"
        );
        assert!(jsonText(rootErrorLine, "durationMs").parse::<u64>().is_ok());
        let errorField = jsonText(rootErrorLine, "error");
        assert!(
            errorField.contains("durationMs:999"),
            "error field: {errorField}"
        );
        assert!(
            errorField.contains("failedSpan:fake"),
            "error field: {errorField}"
        );
        assert!(
            errorField.contains("error:spoofed"),
            "error field: {errorField}"
        );
    }

    #[test]
    fn failedSpanClearsSwallowedSubtree() {
        initialize();
        let offset = currentLogOffset();
        let outcome: result<()> = withUseCase("recoveryIsolationRoot", "", || {
            withFlow("swallowingSpan", "", || {
                let _ = withFlow("deepSwallowedSpan", "", || -> result<()> {
                    Err(crate::error::error::illegalArgumentOf("swallowed"))
                });
                Ok(())
            })?;
            withFlow("realShallowFailure", "", || -> result<()> {
                Err(crate::error::error::illegalArgumentOf("real"))
            })?;
            Ok(())
        });
        assert!(outcome.is_err());
        let content = logSliceAfter(offset);
        let rootErrorLine = content
            .lines()
            .find(|line| {
                line.contains("\"flowPath\":\"recoveryIsolationRoot\"")
                    && jsonText(line, "level") == "ERROR"
            })
            .expect("root error line");
        let failedSpan = jsonText(rootErrorLine, "failedSpan");
        assert_eq!(failedSpan, "recoveryIsolationRoot > realShallowFailure");
        assert!(!failedSpan.contains("deepSwallowedSpan"));
    }

    #[test]
    fn expectedDeferralSuppressesConflictError() {
        initialize();
        let firstOffset = currentLogOffset();
        let deferred = withExpectedDeferral(|| {
            withUseCase("deferralUseCase", "", || -> result<()> {
                Err(crate::error::error::dbOf("database is locked").withTag(errorTag::databaseBusy))
            })
        });
        assert!(deferred.is_err());
        let firstSlice = logSliceAfter(firstOffset);
        let deferredStart = firstSlice
            .lines()
            .find(|line| {
                line.contains("\"flowPath\":\"deferralUseCase\"")
                    && jsonText(line, "event") == "useCase.start"
            })
            .expect("deferred start line");
        let deferredTraceId = jsonText(deferredStart, "traceId");
        let deferredLines: Vec<&str> = firstSlice
            .lines()
            .filter(|line| jsonText(line, "traceId") == deferredTraceId)
            .collect();
        assert_eq!(
            deferredLines
                .iter()
                .filter(|line| jsonText(line, "level") == "ERROR")
                .count(),
            0
        );
        assert!(deferredLines.iter().any(|line| {
            jsonText(line, "level") == "WARN"
                && jsonText(line, "event") == "log"
                && line.contains("\"message\":\"让路\"")
                && line.contains("\"reason\":")
                && !line.contains("\"error\":")
                && jsonText(line, "durationMs") == "null"
        }));

        let secondOffset = currentLogOffset();
        let normal = withUseCase("deferralUseCase", "", || -> result<()> {
            Err(crate::error::error::dbOf("database is locked").withTag(errorTag::databaseBusy))
        });
        assert!(normal.is_err());
        let secondSlice = logSliceAfter(secondOffset);
        let normalStart = secondSlice
            .lines()
            .find(|line| {
                line.contains("\"flowPath\":\"deferralUseCase\"")
                    && jsonText(line, "event") == "useCase.start"
            })
            .expect("normal start line");
        let normalTraceId = jsonText(normalStart, "traceId");
        let normalErrors: Vec<&str> = secondSlice
            .lines()
            .filter(|line| {
                jsonText(line, "traceId") == normalTraceId && jsonText(line, "level") == "ERROR"
            })
            .collect();
        assert_eq!(normalErrors.len(), 1);
        assert_eq!(jsonText(normalErrors[0], "event"), "useCase.failure");
    }

    #[test]
    fn nestedUseCasePanicLogsSingleRootError() {
        initialize();
        let offset = currentLogOffset();
        let outcome = std::panic::catch_unwind(|| {
            withUseCase("outerPanicRoot", "", || {
                withUseCase("innerPanicRoot", "", || -> result<()> {
                    panic!("nested panic");
                })
            })
        });
        assert!(outcome.is_err());
        let content = logSliceAfter(offset);
        let errorLines: Vec<&str> = content
            .lines()
            .filter(|line| {
                (line.contains("\"flowPath\":\"outerPanicRoot\"")
                    || line.contains("\"flowPath\":\"innerPanicRoot\""))
                    && jsonText(line, "level") == "ERROR"
            })
            .collect();
        assert_eq!(errorLines.len(), 1);
        assert_eq!(jsonText(errorLines[0], "flowPath"), "outerPanicRoot");
    }

    #[test]
    fn daemonTickBusyTagLogsWarnWithoutDeferralScope() {
        initialize();
        let threadName = std::thread::current()
            .name()
            .unwrap_or_default()
            .to_string();
        let firstOffset = currentLogOffset();
        let tickErr = withUseCase("autoBackupTick", "", || -> result<()> {
            Err(crate::error::error::dbOf("database is locked").withTag(errorTag::databaseBusy))
        });
        assert!(tickErr.is_err());
        let firstSlice = logSliceAfter(firstOffset);
        let tickStart = firstSlice
            .lines()
            .find(|line| {
                line.contains("\"flowPath\":\"autoBackupTick\"")
                    && jsonText(line, "event") == "useCase.start"
                    && jsonText(line, "thread") == threadName
            })
            .expect("tick start line");
        let tickTraceId = jsonText(tickStart, "traceId");
        let tickLines: Vec<&str> = firstSlice
            .lines()
            .filter(|line| jsonText(line, "traceId") == tickTraceId)
            .collect();
        assert_eq!(
            tickLines
                .iter()
                .filter(|line| jsonText(line, "level") == "ERROR")
                .count(),
            0
        );
        assert!(tickLines.iter().any(|line| {
            jsonText(line, "level") == "WARN" && line.contains("\"message\":\"让路\"")
        }));

        let secondOffset = currentLogOffset();
        let manualErr = withUseCase("backUpRepo", "", || -> result<()> {
            Err(crate::error::error::dbOf("database is locked").withTag(errorTag::databaseBusy))
        });
        assert!(manualErr.is_err());
        let secondSlice = logSliceAfter(secondOffset);
        let manualStart = secondSlice
            .lines()
            .find(|line| {
                line.contains("\"flowPath\":\"backUpRepo\"")
                    && jsonText(line, "event") == "useCase.start"
                    && jsonText(line, "thread") == threadName
            })
            .expect("manual start line");
        let manualTraceId = jsonText(manualStart, "traceId");
        let manualLines: Vec<&str> = secondSlice
            .lines()
            .filter(|line| jsonText(line, "traceId") == manualTraceId)
            .collect();
        assert_eq!(
            manualLines
                .iter()
                .filter(|line| jsonText(line, "level") == "ERROR")
                .count(),
            1
        );
        assert!(!manualLines
            .iter()
            .any(|line| line.contains("\"message\":\"让路\"")));
    }
}
