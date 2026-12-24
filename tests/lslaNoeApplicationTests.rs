#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use lslaNoe::lslaNoeApplication;

/* 职责实现 :
    验证应用入口可被调用而不 panic（对应原 SpringBootTest 的 contextLoads）；
    测试通过 LSLA_* 覆盖路径把数据库与临时目录隔离到系统临时目录。
*/
#[test]
fn contextLoads() {
    let root =
        std::env::temp_dir().join(format!("lslaNoe-application-test-{}", std::process::id()));
    unsafe {
        std::env::set_var("LSLA_DATA_DIR", root.join("data"));
        std::env::set_var("LSLA_CONFIG_DIR", root.join("config"));
        std::env::set_var("LSLA_STATE_DIR", root.join("state"));
        std::env::set_var("LSLA_CACHE_DIR", root.join("cache"));
    }

    let code = lslaNoeApplication::run(&[]);
    assert_eq!(code, 0);
    let _ = fs::remove_dir_all(&root);
}

fn spawnIsolatedGenerateRepo(logMode: &str, root: &PathBuf) -> Output {
    let target = root.join("target");
    let data = root.join("data");
    let config = root.join("config");
    let state = root.join("state");
    let cache = root.join("cache");
    for dir in [&target, &data, &config, &state, &cache] {
        fs::create_dir_all(dir).unwrap();
    }
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
    let mut child = Command::new(env!("CARGO_BIN_EXE_lslaNoe"))
        .args(["repo", "generate", target.to_str().unwrap()])
        .env_clear()
        .env("PATH", path)
        .env("HOME", root)
        .env("XDG_DATA_HOME", &data)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_CACHE_HOME", &cache)
        .env("XDG_STATE_HOME", &state)
        .env("LSLA_LOG_MODE", logMode)
        .env("LSLA_LOG_LEVEL", "info")
        .env("LSLA_LOG_SAMPLE", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "子进程超时");
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = child.wait_with_output().unwrap();
    assert!(
        status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn stderrLogModeWritesJsonLogsToStderrOnly() {
    let root = std::env::temp_dir().join(format!(
        "lslaNoe-log-mode-stderr-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let output = spawnIsolatedGenerateRepo("stderr", &root);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr
        .lines()
        .any(|line| { line.contains("\"level\":") && line.contains("\"message\":") }));
    assert!(stdout.lines().all(|line| !line.contains("\"level\":")));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn consoleLogModeWritesJsonLogsToStdout() {
    let root = std::env::temp_dir().join(format!(
        "lslaNoe-log-mode-console-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let output = spawnIsolatedGenerateRepo("console", &root);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.lines().any(|line| line.contains("\"level\":")));
    let _ = fs::remove_dir_all(&root);
}
