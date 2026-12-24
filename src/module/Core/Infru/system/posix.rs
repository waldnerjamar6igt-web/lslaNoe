//! POSIX 权限位：对应原 Java 标准库的 java.nio.file.attribute.PosixFilePermission。

use std::collections::BTreeSet;
use std::ffi::CString;
use std::fs::Permissions;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::module::Core::Infru::system::logging;

/* 组件释意 :
    POSIX 权限位的九种取值。枚举次序与 Java PosixFilePermission 一致，
    因此 BTreeSet 的迭代顺序与 Java TreeSet<PosixFilePermission> 相同，
    呈现文本也与 Java 输出一致。
*/
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum posixFilePermission {
    ownerRead,
    ownerWrite,
    ownerExecute,
    groupRead,
    groupWrite,
    groupExecute,
    othersRead,
    othersWrite,
    othersExecute,
}

pub type permissionSet = BTreeSet<posixFilePermission>;

impl posixFilePermission {
    pub fn modeBit(self) -> u32 {
        match self {
            posixFilePermission::ownerRead => 0o400,
            posixFilePermission::ownerWrite => 0o200,
            posixFilePermission::ownerExecute => 0o100,
            posixFilePermission::groupRead => 0o040,
            posixFilePermission::groupWrite => 0o020,
            posixFilePermission::groupExecute => 0o010,
            posixFilePermission::othersRead => 0o004,
            posixFilePermission::othersWrite => 0o002,
            posixFilePermission::othersExecute => 0o001,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            posixFilePermission::ownerRead => "OWNER_READ",
            posixFilePermission::ownerWrite => "OWNER_WRITE",
            posixFilePermission::ownerExecute => "OWNER_EXECUTE",
            posixFilePermission::groupRead => "GROUP_READ",
            posixFilePermission::groupWrite => "GROUP_WRITE",
            posixFilePermission::groupExecute => "GROUP_EXECUTE",
            posixFilePermission::othersRead => "OTHERS_READ",
            posixFilePermission::othersWrite => "OTHERS_WRITE",
            posixFilePermission::othersExecute => "OTHERS_EXECUTE",
        }
    }
}

/* 由 POSIX mode 位转成权限集合（只看 rwxrwxrwx 九位）。 */
pub fn permissionsFromMode(mode: u32) -> permissionSet {
    let mut set = permissionSet::new();
    for p in [
        posixFilePermission::ownerRead,
        posixFilePermission::ownerWrite,
        posixFilePermission::ownerExecute,
        posixFilePermission::groupRead,
        posixFilePermission::groupWrite,
        posixFilePermission::groupExecute,
        posixFilePermission::othersRead,
        posixFilePermission::othersWrite,
        posixFilePermission::othersExecute,
    ] {
        if mode & p.modeBit() != 0 {
            set.insert(p);
        }
    }
    set
}

/* 由权限集合转成 mode 位。 */
pub fn permissionsToMode(perms: &permissionSet) -> u32 {
    let mut mode = 0;
    for p in perms {
        mode |= p.modeBit();
    }
    mode
}

/* 读取一个路径的 POSIX 权限位；不跟随符号链接（对应 NOFOLLOW_LINKS）。 */
pub fn permissionsOfNoFollow(path: &Path) -> permissionSet {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => permissionsFromMode(meta.permissions().mode()),
        Err(e) => {
            log::debug!(
                "POSIX 权限读取降级: path={}, field=permissions, reason={}",
                logging::safeFieldText(&path.display().to_string()),
                logging::safeFieldText(&e.to_string())
            );
            permissionSet::new()
        }
    }
}

/* 恢复 POSIX 权限位；失败不影响还原的其余部分（调用方负责忽略错误）。 */
pub fn setPermissions(path: &Path, perms: &permissionSet) -> io::Result<()> {
    let mode = permissionsToMode(perms);
    std::fs::set_permissions(path, Permissions::from_mode(mode))
}

/* 判断路径是否可读，对应 Files.isReadable(path)。 */
pub fn isReadable(path: &Path) -> bool {
    let c = match CString::new(path.as_os_str().as_bytes()) {
        Ok(c) => c,
        Err(e) => {
            log::debug!(
                "POSIX 可读判定降级: path={}, field=readable, reason={}",
                logging::safeFieldText(&path.display().to_string()),
                logging::safeFieldText(&e.to_string())
            );
            return false;
        }
    };
    unsafe { libc::access(c.as_ptr(), libc::R_OK) == 0 }
}

/* 权限集合 → Java TreeSet 的 toString() 形状，如 [OWNER_READ, OWNER_EXECUTE]。 */
pub fn permissionsText(perms: &permissionSet) -> String {
    if perms.is_empty() {
        return "(无)".to_string();
    }
    let names: Vec<&str> = perms.iter().map(|p| p.name()).collect();
    format!("[{}]", names.join(", "))
}

/* 由 "rwxr-xr-x" 这样的字符串构造权限集合（测试与呈现辅助）。 */
pub fn fromString(s: &str) -> permissionSet {
    let chars: Vec<char> = s.chars().collect();
    let mut set = permissionSet::new();
    if chars.len() != 9 {
        return set;
    }
    let map = [
        ((0, 'r'), posixFilePermission::ownerRead),
        ((1, 'w'), posixFilePermission::ownerWrite),
        ((2, 'x'), posixFilePermission::ownerExecute),
        ((3, 'r'), posixFilePermission::groupRead),
        ((4, 'w'), posixFilePermission::groupWrite),
        ((5, 'x'), posixFilePermission::groupExecute),
        ((6, 'r'), posixFilePermission::othersRead),
        ((7, 'w'), posixFilePermission::othersWrite),
        ((8, 'x'), posixFilePermission::othersExecute),
    ];
    for ((i, c), perm) in map {
        if chars[i] == c {
            set.insert(perm);
        }
    }
    set
}

/* 权限集合 → "rwxr-xr-x" 字符串（对应 PosixFilePermissions.toString）。 */
pub fn toString(perms: &permissionSet) -> String {
    let mut out = String::with_capacity(9);
    for (p, ch) in [
        (posixFilePermission::ownerRead, 'r'),
        (posixFilePermission::ownerWrite, 'w'),
        (posixFilePermission::ownerExecute, 'x'),
        (posixFilePermission::groupRead, 'r'),
        (posixFilePermission::groupWrite, 'w'),
        (posixFilePermission::groupExecute, 'x'),
        (posixFilePermission::othersRead, 'r'),
        (posixFilePermission::othersWrite, 'w'),
        (posixFilePermission::othersExecute, 'x'),
    ] {
        out.push(if perms.contains(&p) { ch } else { '-' });
    }
    out
}

/* 读取文件属性里的属主用户名；不支持时返回 None。 */
pub fn ownerOf(path: &Path) -> Option<String> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) => {
            log::debug!(
                "POSIX 属主读取降级: path={}, field=owner, reason={}",
                logging::safeFieldText(&path.display().to_string()),
                logging::safeFieldText(&e.to_string())
            );
            return None;
        }
    };
    nameOfUid(meta.uid())
}

/* 读取文件属性里的属组组名；不跟随符号链接（与 Java 读取 POSIX 属性一致）。 */
pub fn groupOf(path: &Path) -> Option<String> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) => {
            log::debug!(
                "POSIX 属组读取降级: path={}, field=group, reason={}",
                logging::safeFieldText(&path.display().to_string()),
                logging::safeFieldText(&e.to_string())
            );
            return None;
        }
    };
    nameOfGid(meta.gid())
}

fn nameOfUid(uid: u32) -> Option<String> {
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() {
            log::debug!("POSIX 用户名解析降级: field=owner, uid={uid}");
            return None;
        }
        let name = (*pw).pw_name;
        if name.is_null() {
            log::debug!("POSIX 用户名解析降级: field=owner, uid={uid}");
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(name)
                .to_string_lossy()
                .into_owned(),
        )
    }
}

fn nameOfGid(gid: u32) -> Option<String> {
    unsafe {
        let gr = libc::getgrgid(gid);
        if gr.is_null() {
            log::debug!("POSIX 组名解析降级: field=group, gid={gid}");
            return None;
        }
        let name = (*gr).gr_name;
        if name.is_null() {
            log::debug!("POSIX 组名解析降级: field=group, gid={gid}");
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(name)
                .to_string_lossy()
                .into_owned(),
        )
    }
}
