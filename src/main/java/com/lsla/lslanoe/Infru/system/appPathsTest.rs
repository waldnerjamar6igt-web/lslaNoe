// appPaths 单元测试：验证 XDG、FHS、显式覆盖与非法路径处理。

use std::collections::HashMap;
use std::path::PathBuf;

use crate::error::error;

use super::appPaths::{appPaths, pathProfile};

fn envOf(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    move |key| map.get(key).cloned()
}

#[test]
fn 用户模式按XDG解析所有目录() {
    let env = envOf(&[
        ("HOME", "/home/tester"),
        ("XDG_DATA_HOME", "/xdg/data"),
        ("XDG_CONFIG_HOME", "/xdg/config"),
        ("XDG_STATE_HOME", "/xdg/state"),
        ("XDG_CACHE_HOME", "/xdg/cache"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
    ]);
    let paths = appPaths::resolveWith(env).unwrap();

    assert_eq!(paths.profile, pathProfile::user);
    assert_eq!(paths.dataDir, PathBuf::from("/xdg/data/lslaNoe"));
    assert_eq!(paths.configDir, PathBuf::from("/xdg/config/lslaNoe"));
    assert_eq!(paths.stateDir, PathBuf::from("/xdg/state/lslaNoe"));
    assert_eq!(paths.cacheDir, PathBuf::from("/xdg/cache/lslaNoe"));
    assert_eq!(
        paths.runtimeDir,
        Some(PathBuf::from("/run/user/1000/lslaNoe"))
    );
    assert_eq!(paths.dbPath, PathBuf::from("/xdg/data/lslaNoe/lslaNoe.db"));
    assert_eq!(
        paths.configPath,
        PathBuf::from("/xdg/config/lslaNoe/config.toml")
    );
    assert_eq!(paths.logDir, PathBuf::from("/xdg/state/lslaNoe/logs"));
    assert_eq!(
        paths.logPath,
        PathBuf::from("/xdg/state/lslaNoe/logs/lslaNoe.log")
    );
    assert_eq!(
        paths.tempChunkRoot,
        PathBuf::from("/xdg/cache/lslaNoe/temp")
    );
}

#[test]
fn 用户模式未设置XDG时回退标准默认目录() {
    let env = envOf(&[("HOME", "/home/tester")]);
    let paths = appPaths::resolveWith(env).unwrap();

    assert_eq!(
        paths.dataDir,
        PathBuf::from("/home/tester/.local/share/lslaNoe")
    );
    assert_eq!(
        paths.configDir,
        PathBuf::from("/home/tester/.config/lslaNoe")
    );
    assert_eq!(
        paths.stateDir,
        PathBuf::from("/home/tester/.local/state/lslaNoe")
    );
    assert_eq!(paths.cacheDir, PathBuf::from("/home/tester/.cache/lslaNoe"));
    assert_eq!(paths.runtimeDir, None);
    assert_eq!(
        paths.dbPath,
        PathBuf::from("/home/tester/.local/share/lslaNoe/lslaNoe.db")
    );
    assert_eq!(
        paths.configPath,
        PathBuf::from("/home/tester/.config/lslaNoe/config.toml")
    );
    assert_eq!(
        paths.logDir,
        PathBuf::from("/home/tester/.local/state/lslaNoe/logs")
    );
    assert_eq!(
        paths.logPath,
        PathBuf::from("/home/tester/.local/state/lslaNoe/logs/lslaNoe.log")
    );
    assert_eq!(
        paths.tempChunkRoot,
        PathBuf::from("/home/tester/.cache/lslaNoe/temp")
    );
}

#[test]
fn 相对路径XDG变量按规范忽略并回退默认值() {
    let env = envOf(&[
        ("HOME", "/home/tester"),
        ("XDG_DATA_HOME", "relative/data"),
        ("XDG_CONFIG_HOME", "relative/config"),
        ("XDG_STATE_HOME", "relative/state"),
        ("XDG_CACHE_HOME", "relative/cache"),
        ("XDG_RUNTIME_DIR", "relative/runtime"),
    ]);
    let paths = appPaths::resolveWith(env).unwrap();

    assert_eq!(
        paths.dataDir,
        PathBuf::from("/home/tester/.local/share/lslaNoe")
    );
    assert_eq!(
        paths.configDir,
        PathBuf::from("/home/tester/.config/lslaNoe")
    );
    assert_eq!(
        paths.stateDir,
        PathBuf::from("/home/tester/.local/state/lslaNoe")
    );
    assert_eq!(paths.cacheDir, PathBuf::from("/home/tester/.cache/lslaNoe"));
    assert_eq!(paths.runtimeDir, None);
}

#[test]
fn 显式覆盖优先于XDG与FHS() {
    let env = envOf(&[
        ("HOME", "/home/tester"),
        ("XDG_DATA_HOME", "/xdg/data"),
        ("LSLA_DATA_DIR", "/srv/app-data"),
        ("LSLA_CONFIG_DIR", "/srv/app-config"),
        ("LSLA_STATE_DIR", "/srv/app-state"),
        ("LSLA_CACHE_DIR", "/srv/app-cache"),
        ("LSLA_LOG_DIR", "/srv/app-logs"),
    ]);
    let paths = appPaths::resolveWith(env).unwrap();

    assert_eq!(paths.profile, pathProfile::user);
    assert_eq!(paths.dataDir, PathBuf::from("/srv/app-data"));
    assert_eq!(paths.configDir, PathBuf::from("/srv/app-config"));
    assert_eq!(paths.stateDir, PathBuf::from("/srv/app-state"));
    assert_eq!(paths.cacheDir, PathBuf::from("/srv/app-cache"));
    assert_eq!(paths.logDir, PathBuf::from("/srv/app-logs"));
    assert_eq!(paths.dbPath, PathBuf::from("/srv/app-data/lslaNoe.db"));
    assert_eq!(
        paths.configPath,
        PathBuf::from("/srv/app-config/config.toml")
    );
    assert_eq!(paths.logPath, PathBuf::from("/srv/app-logs/lslaNoe.log"));
    assert_eq!(paths.tempChunkRoot, PathBuf::from("/srv/app-cache/temp"));
}

#[test]
fn 相对路径的显式覆盖被拒绝() {
    let dataEnv = envOf(&[("LSLA_DATA_DIR", "relative/data")]);
    assert!(matches!(
        appPaths::resolveWith(dataEnv),
        Err(error::illegalArgument(_))
    ));

    let logEnv = envOf(&[("HOME", "/home/tester"), ("LSLA_LOG_DIR", "relative/logs")]);
    assert!(matches!(
        appPaths::resolveWith(logEnv),
        Err(error::illegalArgument(_))
    ));
}

#[test]
fn 系统模式按FHS解析路径() {
    let env = envOf(&[
        ("HOME", "/home/tester"),
        ("XDG_DATA_HOME", "/xdg/data"),
        ("LSLA_PROFILE", "system"),
    ]);
    let paths = appPaths::resolveWith(env).unwrap();

    assert_eq!(paths.profile, pathProfile::system);
    assert_eq!(paths.dataDir, PathBuf::from("/var/lib/lslaNoe"));
    assert_eq!(paths.configDir, PathBuf::from("/etc/lslaNoe"));
    assert_eq!(paths.stateDir, PathBuf::from("/var/lib/lslaNoe"));
    assert_eq!(paths.cacheDir, PathBuf::from("/var/cache/lslaNoe"));
    assert_eq!(paths.runtimeDir, Some(PathBuf::from("/run/lslaNoe")));
    assert_eq!(paths.dbPath, PathBuf::from("/var/lib/lslaNoe/lslaNoe.db"));
    assert_eq!(paths.configPath, PathBuf::from("/etc/lslaNoe/config.toml"));
    assert_eq!(paths.logDir, PathBuf::from("/var/log/lslaNoe"));
    assert_eq!(paths.logPath, PathBuf::from("/var/log/lslaNoe/lslaNoe.log"));
    assert_eq!(
        paths.tempChunkRoot,
        PathBuf::from("/var/cache/lslaNoe/temp")
    );
}

#[test]
fn 系统模式仍允许单项显式覆盖() {
    let env = envOf(&[
        ("LSLA_PROFILE", "system"),
        ("LSLA_DATA_DIR", "/data/lslaNoe"),
        ("LSLA_LOG_DIR", "/logs/lslaNoe"),
    ]);
    let paths = appPaths::resolveWith(env).unwrap();

    assert_eq!(paths.profile, pathProfile::system);
    assert_eq!(paths.dataDir, PathBuf::from("/data/lslaNoe"));
    assert_eq!(paths.dbPath, PathBuf::from("/data/lslaNoe/lslaNoe.db"));
    assert_eq!(paths.configDir, PathBuf::from("/etc/lslaNoe"));
    assert_eq!(paths.logDir, PathBuf::from("/logs/lslaNoe"));
}

#[test]
fn 未知profile与缺失HOME均明确报错() {
    let invalidProfile = envOf(&[("LSLA_PROFILE", "unknown")]);
    assert!(matches!(
        appPaths::resolveWith(invalidProfile),
        Err(error::illegalArgument(_))
    ));

    let noHome = envOf(&[]);
    assert!(matches!(
        appPaths::resolveWith(noHome),
        Err(error::illegalState(_))
    ));

    let relativeHome = envOf(&[("HOME", "relative/home")]);
    assert!(matches!(
        appPaths::resolveWith(relativeHome),
        Err(error::illegalArgument(_))
    ));
}
