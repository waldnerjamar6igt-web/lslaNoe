/* 组件释意 :
    Spring Boot 的启动入口在 Rust 版本中对应本模块（模块级自由函数）。
    原工程 main 只负责启动应用；真正的业务组件全部在 application_service / domain 两层。
*/
use std::sync::atomic::{AtomicBool, Ordering};

use crate::module::autoBackup::applicationService::daemonRunner;
use crate::module::autoBackup::openDefaultAutoBackupRuntime;
use crate::API::apiPresenter;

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
应用启动入口：初始化日志，按 XDG / FHS 解析路径并装配 Core 与自动备份运行时，
所有业务指令（含 auto 与 repo generate）统一交给 API 层执行并呈现结果。
`daemon` / `--daemon` 为 systemd 守护进程模式，由 start 脚本调用并保持进程存活至收到终止信号。
返回进程退出码：0 表示成功，非 0 表示初始化失败或业务失败。 */
pub fn run(args: &[String]) -> i32 {
    if args.len() == 1 && (args[0] == "daemon" || args[0] == "--daemon") {
        return runDaemon();
    }
    /* 原实现：SpringApplication.run(LslaNoeApplication.class, args)。 */
    crate::module::Core::Infru::system::logging::initialize();
    log::debug!("lslaNoeApplication 启动: args={args:?}");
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

fn runDaemon() -> i32 {
    stopRequested.store(false, Ordering::SeqCst);
    crate::module::Core::Infru::system::logging::initialize();
    log::info!("lslaNoe daemon 启动");
    let mut runtime = match crate::module::Core::Infru::system::logging::withUseCase(
        "openAutoBackupRuntime",
        "",
        || openDefaultAutoBackupRuntime(),
    ) {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("[错误] {error}");
            return 1;
        }
    };
    if crate::module::Core::Infru::system::logging::withUseCase(
        "installStopSignalHandlers",
        "",
        || -> crate::error::result<()> {
            if installStopSignalHandlers() {
                Ok(())
            } else {
                Err(crate::error::error::otherOf("安装终止信号处理器失败"))
            }
        },
    )
    .is_err()
    {
        eprintln!("[错误] 安装终止信号处理器失败");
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
            eprintln!("[错误] {error}");
            1
        }
    }
}
