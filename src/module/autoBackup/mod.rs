pub mod Infru;
pub mod api;
pub mod applicationService;
pub mod constants;
pub mod domain;

use std::fs;
use std::path::PathBuf;

use crate::error::{error, result};
use crate::module::Core::Infru::mapper::sqliteRuntime;
use crate::module::Core::Infru::system::appPaths::appPaths;

use self::applicationService::coreGateway::CoreGateway;
use self::Infru::sqlite::daemonLock;
use self::Infru::sqlite::schema;
use self::Infru::sqlite::store::AutoBackupStore;

pub struct AutoBackupRuntime {
    pub store: AutoBackupStore,
    pub gateway: CoreGateway,
    pub lockPath: PathBuf,
}

pub fn openDefaultAutoBackupRuntime() -> result<AutoBackupRuntime> {
    let paths = appPaths::resolve()?;
    let runtime = sqliteRuntime::open(&paths)?;
    fs::create_dir_all(&paths.tempChunkRoot)
        .map_err(|e| error::dbOf(format!("创建备份临时目录失败: {e}")))?;
    let store = AutoBackupStore::open(&paths.dbPath)?;
    schema::initialize(store.connection())?;
    let gateway = CoreGateway::new(&runtime, paths.tempChunkRoot.clone());
    let lockPath = daemonLock::resolveDaemonLockPath(&paths)?;
    Ok(AutoBackupRuntime {
        store,
        gateway,
        lockPath,
    })
}
