//! 路径工具：把 Java java.nio.file.Path 的若干语义在 Rust 的 PathBuf 上还原。

use std::path::{Path, PathBuf};

/* 职责实现 :
    对应 Java 的 base.resolve(relative)。
    Java 里 resolve("") 返回 base 本身；Rust 的 join("") 会留下尾部分隔符，
    故此处显式处理空路径，保证"源文件 = 目标根.resolve(相对路径)"对单文件型也成立。
*/
pub fn resolvePath(base: &Path, relative: &Path) -> PathBuf {
    if relative.as_os_str().is_empty() {
        base.to_path_buf()
    } else {
        base.join(relative)
    }
}

/* 职责实现 :
    对应 Java Path.getParent()：
    - 无父目录（顶层名、空路径）时为 None；
    - Rust parent() 对 "a.txt" 返回 Some("")，此处把它折成 None。
*/
pub fn javaParent(path: &Path) -> Option<PathBuf> {
    match path.parent() {
        None => None,
        Some(p) if p.as_os_str().is_empty() => None,
        Some(p) => Some(p.to_path_buf()),
    }
}

/* 职责实现 :
    对应 Java Path.getFileName()。空路径返回 None（表示"根自己"这一形态）。
*/
pub fn javaFileName(path: &Path) -> Option<String> {
    path.file_name().map(|s| s.to_string_lossy().into_owned())
}

/* 职责实现 :
    对应 Java Path.to_string()（Linux 下以 / 分隔）。
*/
pub fn pathText(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/* 职责实现 :
    路径排序口径：一律按 Path.to_string() 字典序，与平台无关且稳定。
*/
pub fn pathSortKey(path: &Path) -> String {
    pathText(path)
}

/* 职责实现 :
    取路径末段，供树形呈现；空路径用 (根) 表示。
*/
pub fn lastSegmentOrRoot(path: &Path) -> String {
    let s = pathText(path);
    if s.is_empty() {
        return "(根)".to_string();
    }
    match s.rfind('/') {
        Some(i) => s[i + 1..].to_string(),
        None => s,
    }
}

/* 职责实现 :
    本次版本备份的临时 chunk 文件夹：调用方传入的临时 chunk 根目录下的 <versionId>。
    根目录由 appPaths 按 XDG / FHS 解析后注入，本函数只负责纯路径拼接，
    不读取编译期项目目录，也不访问全局环境变量。
*/
pub fn tempChunkFolderPath(tempChunkRoot: &Path, versionId: i64) -> PathBuf {
    tempChunkRoot.join(versionId.to_string())
}
