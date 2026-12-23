/* 组件释意 :
    Spring Boot 的启动入口在 Rust 版本中对应本模块（模块级自由函数）。
    原工程 main 只负责启动应用；真正的业务组件全部在 application_service / domain 两层。
*/
use std::sync::atomic::{AtomicBool, Ordering};

use crate::module::autoBackup::api::autoCli;
use crate::module::autoBackup::applicationService::{daemonRunner, scheduleService};
use crate::module::autoBackup::openDefaultAutoBackupRuntime;
use crate::module::Core::Infru::system::time;
use crate::API::{apiPresenter, apiResponse};

static stopRequested: AtomicBool = AtomicBool::new(false);

extern "C" fn handleTerminationSignal(_signal: libc::c_int) {
    stopRequested.store(true, Ordering::SeqCst);
}

fn installStopSignalHandlers() -> bool {
    let handler: extern "C" fn(libc::c_int) = handleTerminationSignal;
    let handler = handler as usize as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler) != libc::SIG_ERR
            && libc::signal(libc::SIGINT, handler) != libc::SIG_ERR
    }
}

/* 职责实现 :
应用启动入口：初始化日志，按 XDG / FHS 解析路径并装配 SQLite，执行 CLI 请求并呈现结果。
`daemon` / `--daemon` 为 systemd 守护进程模式，由 start 脚本调用并保持进程存活至收到终止信号。
返回进程退出码：0 表示成功，非 0 表示初始化失败或业务失败。 */
pub fn run(args: &[String]) -> i32 {
    if args.len() == 1 && (args[0] == "daemon" || args[0] == "--daemon") {
        return runDaemon();
    }
    /* 原实现：SpringApplication.run(LslaNoeApplication.class, args)。 */
    crate::module::Core::Infru::system::logging::initialize();
    log::debug!("lslaNoeApplication 启动: args={args:?}");
    if args.first().map(String::as_str) == Some("auto") {
        return runAutoCli(args);
    }
    if args.len() >= 2 && args[0] == "repo" && args[1] == "generate" {
        return runGenerateWithAutoBackup(args);
    }
    let mut api = match crate::API::openDefaultApi() {
        Ok(api) => api,
        Err(error) => {
            for line in apiPresenter::renderError(&error) {
                eprintln!("{line}");
            }
            return 1;
        }
    };
    let result = api.executeCliArgs(args);
    let failed = result.is_err();
    let lines = apiPresenter::renderResult(&result);
    if failed {
        for line in lines {
            eprintln!("{line}");
        }
        1
    } else {
        for line in lines {
            println!("{line}");
        }
        0
    }
}

fn runAutoCli(args: &[String]) -> i32 {
    let command = match autoCli::parseAutoCommand(args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("[参数错误] {error}");
            return 1;
        }
    };
    let mut runtime = match openDefaultAutoBackupRuntime() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("[错误] {error}");
            return 1;
        }
    };
    let nowMs = time::now().timestamp_millis();
    if let Err(error) =
        scheduleService::ensureRegisteredRepos(&runtime.store, &mut runtime.gateway, nowMs)
    {
        eprintln!("[错误] {error}");
        return 1;
    }
    match autoCli::runAutoCommand(
        command,
        &runtime.store,
        &mut runtime.gateway,
        &runtime.lockPath,
    ) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            0
        }
        Err(error) => {
            eprintln!("[错误] {error}");
            1
        }
    }
}

fn runGenerateWithAutoBackup(args: &[String]) -> i32 {
    let (cleanArgs, intervalSecsOpt, enabledOpt) = match autoCli::parseGenerateOptions(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("[参数错误] {error}");
            return 1;
        }
    };
    let mut api = match crate::API::openDefaultApi() {
        Ok(api) => api,
        Err(error) => {
            for line in apiPresenter::renderError(&error) {
                eprintln!("{line}");
            }
            return 1;
        }
    };
    let response = match api.executeCliArgs(&cleanArgs) {
        Ok(response) => response,
        Err(error) => {
            for line in apiPresenter::renderError(&error) {
                eprintln!("{line}");
            }
            return 1;
        }
    };
    for line in apiPresenter::render(&response) {
        println!("{line}");
    }
    let apiResponse::repoCreated(created) = response else {
        return 0;
    };
    let mut runtime = match openDefaultAutoBackupRuntime() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("[错误] {error}");
            return 1;
        }
    };
    let nowMs = time::now().timestamp_millis();
    let summary = match scheduleService::onRepoCreated(
        &runtime.store,
        &mut runtime.gateway,
        created.repoId,
        intervalSecsOpt,
        Some(enabledOpt),
        nowMs,
    ) {
        Ok(summary) => summary,
        Err(error) => {
            eprintln!("[错误] {error}");
            return 1;
        }
    };
    match autoCli::formatRunSummary(&summary, &runtime.store, created.repoId) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            0
        }
        Err(error) => {
            eprintln!("[错误] {error}");
            1
        }
    }
}

fn runDaemon() -> i32 {
    stopRequested.store(false, Ordering::SeqCst);
    crate::module::Core::Infru::system::logging::initialize();
    log::info!("lslaNoe daemon 启动");
    let mut runtime = match openDefaultAutoBackupRuntime() {
        Ok(runtime) => runtime,
        Err(error) => {
            log::error!("打开自动备份运行时失败: {error}");
            eprintln!("[错误] {error}");
            return 1;
        }
    };
    if !installStopSignalHandlers() {
        log::error!("安装终止信号处理器失败");
        return 1;
    }
    let result = daemonRunner::runDaemonLoop(
        &mut runtime.gateway,
        &runtime.store,
        &runtime.lockPath,
        || stopRequested.load(Ordering::SeqCst),
    );
    match result {
        Ok(()) => {
            log::info!("lslaNoe daemon 收到终止信号，退出");
            0
        }
        Err(error) => {
            log::error!("lslaNoe daemon 退出: {error}");
            eprintln!("[错误] {error}");
            1
        }
    }
}
