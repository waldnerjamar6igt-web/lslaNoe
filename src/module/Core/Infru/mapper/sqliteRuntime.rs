// 基础设施层 SQLite 运行时装配（Infru::mapper::sqliteRuntime）。
//
// 按 appPaths 解析出的数据目录打开 lslaNoe.db，并让 sqliteMapper 与
// sqliteChunkManager 共享同一个 Arc<sqliteStore>（同一连接与事务）。
// 软件本体目录不参与数据库落盘。

use std::sync::Arc;

use crate::error::result;
use crate::module::Core::Infru::system::appPaths::appPaths;

use super::sqliteChunkManagerModule::sqliteChunkManager;
use super::sqliteMapperModule::sqliteMapper;
use super::sqliteStoreModule::sqliteStore;

pub struct sqliteRuntime {
    pub store: Arc<sqliteStore>,
    pub mapper: sqliteMapper,
    pub chunkManager: sqliteChunkManager,
}

impl sqliteRuntime {
    /* 职责实现：按给定应用路径打开 SQLite 并装配共享存储的 Mapper / ChunkManager。 */
    pub fn open(paths: &appPaths) -> result<Self> {
        let store = sqliteStore::open(&paths.dbPath)?;
        let mapper = sqliteMapper::new(store.clone());
        let chunkManager = sqliteChunkManager::new(store.clone());
        Ok(Self {
            store,
            mapper,
            chunkManager,
        })
    }

    /* 职责实现：按当前环境解析默认 XDG / FHS 路径后打开 SQLite。 */
    pub fn openDefault() -> result<Self> {
        let paths = appPaths::resolve()?;
        Self::open(&paths)
    }
}
