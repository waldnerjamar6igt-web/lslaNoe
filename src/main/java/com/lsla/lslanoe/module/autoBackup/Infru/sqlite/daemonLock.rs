use std::fs::{create_dir_all, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use crate::error::{error, result};
use crate::module::autoBackup::constants::LOCK_FILE_NAME;
use crate::module::Core::Infru::system::appPaths::appPaths;

pub fn resolveDaemonLockPath(paths: &appPaths) -> result<PathBuf> {
    let base = paths
        .runtimeDir
        .as_deref()
        .filter(|dir| isWritableDir(dir))
        .map(Path::to_path_buf)
        .unwrap_or_else(|| paths.stateDir.clone());
    create_dir_all(&base)?;
    Ok(base.join(LOCK_FILE_NAME))
}

pub struct DaemonLockGuard {
    file: std::fs::File,
}

impl Drop for DaemonLockGuard {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

pub fn acquireDaemonLock(path: &Path) -> result<DaemonLockGuard> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(path)?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Err(error::illegalStateOf("已有自动备份后台实例正在运行"));
        }
        return Err(error::io(err));
    }
    file.set_len(0)?;
    file.write_all(format!("{}", std::process::id()).as_bytes())?;
    file.flush()?;
    Ok(DaemonLockGuard { file })
}

pub fn probeDaemonRunning(path: &Path) -> result<(bool, Option<i32>)> {
    if !path.exists() {
        return Ok((false, None));
    }
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            let mut content = String::new();
            file.read_to_string(&mut content)?;
            let pid = content.trim().parse::<i32>().ok();
            return Ok((true, pid));
        }
        return Err(error::io(err));
    }
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
    Ok((false, None))
}

fn isWritableDir(dir: &Path) -> bool {
    if create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".ab-lock-probe-{}", std::process::id()));
    match OpenOptions::new().create_new(true).write(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn lockExcludesSecondAcquireAndProbeReflectsRelease() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("lslaNoe-ab-lock-{}-{nanos}", std::process::id()));
        assert_eq!(probeDaemonRunning(&path).unwrap(), (false, None));
        {
            let guard = acquireDaemonLock(&path).unwrap();
            assert_eq!(
                probeDaemonRunning(&path).unwrap(),
                (true, Some(std::process::id() as i32))
            );
            assert!(acquireDaemonLock(&path).is_err());
            drop(guard);
        }
        assert_eq!(probeDaemonRunning(&path).unwrap(), (false, None));
        let _ = std::fs::remove_file(&path);
    }
}
