// 包释意 :
//    **持久化接口 domain::mapper 的具体实现层（Infru::mapper）** .
//    接口留在 domain/mapper , 定义业务层需要哪些持久化操作 ;
//    本包提供这些接口的 SQLite 实现 , 不承载业务编排与锁规则 .
//    持久化数据与 chunk 内容统一存放在同一个 SQLite 数据库文件中 .
//    sqliteMapper 与 sqliteChunkManager 共享同一个 Arc<sqliteStore> ,
//    因此元数据写入与 chunk 写入处于同一个 SQLite 事务 , 回滚时一起恢复 ;
//    sqliteRuntime 按 appPaths 解析的数据目录打开数据库并完成共享存储装配 .

#[path = "sqliteSchema.rs"]
mod sqliteSchemaModule;

#[path = "sqliteCodec.rs"]
mod sqliteCodecModule;

#[path = "sqliteStore.rs"]
mod sqliteStoreModule;
pub use sqliteStoreModule::sqliteStore;
pub(crate) use sqliteStoreModule::{isConflictError, mapSqliteError};

#[path = "sqliteChunkManager.rs"]
mod sqliteChunkManagerModule;
pub use sqliteChunkManagerModule::sqliteChunkManager;

#[path = "sqliteMapper.rs"]
mod sqliteMapperModule;
pub use sqliteMapperModule::sqliteMapper;

#[path = "sqliteRuntime.rs"]
mod sqliteRuntimeModule;
pub use sqliteRuntimeModule::sqliteRuntime;

#[cfg(test)]
#[path = "sqlitePersistenceTest.rs"]
mod sqlitePersistenceTestModule;
