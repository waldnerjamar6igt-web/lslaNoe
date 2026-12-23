// 基础设施层 SQLite 字段编码 / 解码（v1 schema）。
// 把所有跨平台易变的 Rust 类型统一成稳定的文本口径：
//   - 路径：pathUtil::pathText
//   - 时刻：Infru::system::time 的 UTC RFC3339 文本
//   - 权限：posix::toString 的 rwxr-xr-x 9 位文本
//   - pathStatus：枚举语义文本

use std::path::{Path, PathBuf};

use crate::error::{error, result};
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::Infru::system::pathUtil;
use crate::module::Core::Infru::system::posix::{self, permissionSet};
use crate::module::Core::Infru::system::time;

pub(super) fn encodePath(path: &Path) -> String {
    pathUtil::pathText(path)
}

pub(super) fn encodeOptionalPath(path: Option<&Path>) -> Option<String> {
    path.map(encodePath)
}

pub(super) fn decodeOptionalPath(text: Option<String>) -> Option<PathBuf> {
    text.map(PathBuf::from)
}

pub(super) fn encodeInstant(value: time::instant) -> String {
    time::instantToString(value)
}

pub(super) fn decodeInstant(text: &str) -> result<time::instant> {
    chrono::DateTime::parse_from_rfc3339(text)
        .map(|value| value.with_timezone(&chrono::Utc))
        .map_err(|e| error::dbOf(format!("SQLite 中的时间文本非法: {text}: {e}")))
}

pub(super) fn encodePermissions(perms: &permissionSet) -> String {
    posix::toString(perms)
}

pub(super) fn decodePermissions(text: &str) -> result<permissionSet> {
    if text.chars().count() != 9 {
        return Err(error::dbOf(format!("SQLite 中的权限文本非法: {text}")));
    }
    Ok(posix::fromString(text))
}

pub(super) fn encodePathStatus(status: pathStatus) -> &'static str {
    status.name()
}

pub(super) fn decodePathStatus(text: &str) -> result<pathStatus> {
    match text {
        "REACHABLE" => Ok(pathStatus::reachable),
        "UNREACHABLE" => Ok(pathStatus::unreachable),
        _ => Err(error::dbOf(format!("SQLite 中的 pathStatus 非法: {text}"))),
    }
}
