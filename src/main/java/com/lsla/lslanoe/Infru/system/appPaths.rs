// 基础设施层应用路径解析（Infru::system::appPaths）。
//
// 本组件只负责把运行时的可写目录映射到 XDG / FHS 规范位置：
//   - 普通用户模式（默认）：遵循 XDG Base Directory Specification；
//       数据 $XDG_DATA_HOME/lslaNoe -> 默认 ~/.local/share/lslaNoe
//       配置 $XDG_CONFIG_HOME/lslaNoe -> 默认 ~/.config/lslaNoe
//       状态 $XDG_STATE_HOME/lslaNoe -> 默认 ~/.local/state/lslaNoe
//       缓存 $XDG_CACHE_HOME/lslaNoe -> 默认 ~/.cache/lslaNoe
//   - 系统模式（LSLA_PROFILE=system）：遵循 FHS 布局（/etc、/var/lib、/var/log、/var/cache、/run）。
//   - 显式覆盖（LSLA_DATA_DIR / LSLA_CONFIG_DIR / LSLA_STATE_DIR / LSLA_CACHE_DIR / LSLA_LOG_DIR）
//     优先级最高，且必须是绝对路径。
//
// 软件本体（可执行文件、不可变资源）永远不承载运行时可写数据；
// 本组件只做路径解析，不创建目录、不访问数据库、不承载业务判断。

use std::path::PathBuf;

use crate::error::{error, result};

const appDirectoryName: &str = "lslaNoe";
const dbFileName: &str = "lslaNoe.db";
const configFileName: &str = "config.toml";
const logDirectoryName: &str = "logs";
const logFileName: &str = "lslaNoe.log";
const tempDirectoryName: &str = "temp";

const systemDataDir: &str = "/var/lib/lslaNoe";
const systemConfigDir: &str = "/etc/lslaNoe";
const systemLogDir: &str = "/var/log/lslaNoe";
const systemCacheDir: &str = "/var/cache/lslaNoe";
const systemRuntimeDir: &str = "/run/lslaNoe";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum pathProfile {
    user,
    system,
}

impl pathProfile {
    pub fn name(self) -> &'static str {
        match self {
            pathProfile::user => "user",
            pathProfile::system => "system",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct appPaths {
    pub profile: pathProfile,
    pub dataDir: PathBuf,
    pub configDir: PathBuf,
    pub stateDir: PathBuf,
    pub cacheDir: PathBuf,
    pub runtimeDir: Option<PathBuf>,
    pub dbPath: PathBuf,
    pub configPath: PathBuf,
    pub logDir: PathBuf,
    pub logPath: PathBuf,
    pub tempChunkRoot: PathBuf,
}

impl appPaths {
    /* 职责实现：按当前进程环境变量解析应用路径。 */
    pub fn resolve() -> result<Self> {
        Self::resolveWith(|key| std::env::var(key).ok())
    }

    /* 职责实现：从注入的环境查询器解析应用路径，便于测试在不改全局环境的情况下验证规则。 */
    pub fn resolveWith(getEnv: impl Fn(&str) -> Option<String>) -> result<Self> {
        let profile = resolveProfile(&getEnv)?;
        let dataDir = resolveAppDir(
            &getEnv,
            "LSLA_DATA_DIR",
            "XDG_DATA_HOME",
            ".local/share",
            systemDataDir,
            profile,
        )?;
        let configDir = resolveAppDir(
            &getEnv,
            "LSLA_CONFIG_DIR",
            "XDG_CONFIG_HOME",
            ".config",
            systemConfigDir,
            profile,
        )?;
        let stateDir = resolveAppDir(
            &getEnv,
            "LSLA_STATE_DIR",
            "XDG_STATE_HOME",
            ".local/state",
            systemDataDir,
            profile,
        )?;
        let cacheDir = resolveAppDir(
            &getEnv,
            "LSLA_CACHE_DIR",
            "XDG_CACHE_HOME",
            ".cache",
            systemCacheDir,
            profile,
        )?;

        let runtimeDir = match profile {
            pathProfile::system => Some(PathBuf::from(systemRuntimeDir)),
            pathProfile::user => {
                xdgBase(&getEnv, "XDG_RUNTIME_DIR").map(|base| base.join(appDirectoryName))
            }
        };

        let logDir = if let Some(explicit) = explicitDir(&getEnv, "LSLA_LOG_DIR")? {
            explicit
        } else if profile == pathProfile::system {
            PathBuf::from(systemLogDir)
        } else {
            stateDir.join(logDirectoryName)
        };

        let dbPath = dataDir.join(dbFileName);
        let configPath = configDir.join(configFileName);
        let logPath = logDir.join(logFileName);
        let tempChunkRoot = cacheDir.join(tempDirectoryName);

        Ok(Self {
            profile,
            dataDir,
            configDir,
            stateDir,
            cacheDir,
            runtimeDir,
            dbPath,
            configPath,
            logDir,
            logPath,
            tempChunkRoot,
        })
    }
}

fn envValue(getEnv: &impl Fn(&str) -> Option<String>, key: &str) -> Option<String> {
    getEnv(key).filter(|value| !value.is_empty())
}

fn resolveProfile(getEnv: &impl Fn(&str) -> Option<String>) -> result<pathProfile> {
    match envValue(getEnv, "LSLA_PROFILE")
        .map(|value| value.to_ascii_lowercase())
        .as_deref()
    {
        None | Some("user") => Ok(pathProfile::user),
        Some("system") => Ok(pathProfile::system),
        Some(other) => Err(error::illegalArgumentOf(format!(
            "未知 LSLA_PROFILE: {other}（支持 user / system）"
        ))),
    }
}

fn explicitDir(getEnv: &impl Fn(&str) -> Option<String>, key: &str) -> result<Option<PathBuf>> {
    let Some(value) = envValue(getEnv, key) else {
        return Ok(None);
    };
    let path = PathBuf::from(&value);
    if !path.is_absolute() {
        return Err(error::illegalArgumentOf(format!(
            "{key} 必须为绝对路径: {value}"
        )));
    }
    Ok(Some(path))
}

/* 按 XDG 规范：变量为空或不是绝对路径时视为未设置，回退默认值。 */
fn xdgBase(getEnv: &impl Fn(&str) -> Option<String>, key: &str) -> Option<PathBuf> {
    envValue(getEnv, key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn homeDirectory(getEnv: &impl Fn(&str) -> Option<String>) -> result<PathBuf> {
    match envValue(getEnv, "HOME").map(PathBuf::from) {
        Some(path) if path.is_absolute() => Ok(path),
        Some(path) => Err(error::illegalArgumentOf(format!(
            "HOME 必须为绝对路径: {}",
            path.display()
        ))),
        None => Err(error::illegalStateOf(
            "用户模式下无法解析 HOME，请设置 XDG 目录、HOME 或 LSLA_*_DIR 覆盖",
        )),
    }
}

fn resolveAppDir(
    getEnv: &impl Fn(&str) -> Option<String>,
    explicitKey: &str,
    xdgKey: &str,
    userRelativeRoot: &str,
    systemDir: &str,
    profile: pathProfile,
) -> result<PathBuf> {
    if let Some(explicit) = explicitDir(getEnv, explicitKey)? {
        return Ok(explicit);
    }
    if profile == pathProfile::system {
        return Ok(PathBuf::from(systemDir));
    }
    if let Some(base) = xdgBase(getEnv, xdgKey) {
        return Ok(base.join(appDirectoryName));
    }
    Ok(homeDirectory(getEnv)?
        .join(userRelativeRoot)
        .join(appDirectoryName))
}
