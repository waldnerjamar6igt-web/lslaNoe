// 基础设施层 SQLite 持久化自检：验证数据库身份/版本、跨重开持久化与显式事务回滚。
// 本测试放在 Infru::mapper 内部，只使用公开的 sqliteStore / sqliteMapper / sqliteChunkManager。

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::module::Core::applicationService::commandService::{self, commandPorts};
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::Infru::system::appPaths::appPaths;

use super::sqliteChunkManagerModule::sqliteChunkManager;
use super::sqliteMapperModule::sqliteMapper;
use super::sqliteRuntimeModule::sqliteRuntime;
use super::sqliteStoreModule::sqliteStore;

fn uniqueTempRoot(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!("lsla-{prefix}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn 重开数据库后元数据与chunk保持持久化且回滚不落盘() {
    let root = uniqueTempRoot("sqlite-persistence");
    let dbPath = root.join("lslaNoe.db");
    let target = root.join("中文 空格 目录");
    fs::create_dir_all(&target).unwrap();

    let repoId: i64;
    let versionId: i64;
    {
        let store = sqliteStore::open(&dbPath).unwrap();
        let mut mapper = sqliteMapper::new(store.clone());
        let chunks = sqliteChunkManager::new(store);

        let mut repo = mapper.generateRepo().unwrap();
        repoId = repo.getRepoId();
        repo.init(&target).unwrap();
        mapper.save(&repo).unwrap();
        versionId = mapper.generateVersion(repoId).unwrap().getVersionId();

        chunks.writeChunk(repoId, "中文-hash", b"abc").unwrap();
        mapper.beginTransaction().unwrap();
        chunks
            .writeChunk(repoId, "rollback-hash", b"rollback")
            .unwrap();
        mapper.rollbackTransaction().unwrap();
        assert!(chunks.readChunk(repoId, "rollback-hash").is_err());
    }

    let store = sqliteStore::open(&dbPath).unwrap();
    let mapper = sqliteMapper::new(store.clone());
    let chunks = sqliteChunkManager::new(store);

    let loaded = mapper.getRepo(repoId).unwrap().unwrap();
    assert_eq!(loaded.getTargetPath(), Some(target.as_path()));
    assert!(mapper.getVersionIdentity(versionId).unwrap().is_some());
    assert_eq!(
        chunks.readChunk(repoId, "中文-hash").unwrap(),
        b"abc".to_vec()
    );
    assert!(chunks.readChunk(repoId, "rollback-hash").is_err());

    let conn = Connection::open(&dbPath).unwrap();
    let applicationId: i64 = conn
        .query_row("PRAGMA application_id", [], |row| row.get(0))
        .unwrap();
    let userVersion: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(applicationId, 0x4C534C41);
    assert_eq!(userVersion, 1);

    drop(conn);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn 应用路径装配把数据库与临时chunk隔离到XDG目录() {
    let root = uniqueTempRoot("sqlite-runtime");
    let dataDir = root.join("data");
    let configDir = root.join("config");
    let stateDir = root.join("state");
    let cacheDir = root.join("cache");
    let paths = appPaths::resolveWith(|key| match key {
        "LSLA_DATA_DIR" => Some(dataDir.display().to_string()),
        "LSLA_CONFIG_DIR" => Some(configDir.display().to_string()),
        "LSLA_STATE_DIR" => Some(stateDir.display().to_string()),
        "LSLA_CACHE_DIR" => Some(cacheDir.display().to_string()),
        _ => None,
    })
    .unwrap();

    let target = root.join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("a.txt"), "runtime content").unwrap();

    let versionId;
    {
        let runtime = sqliteRuntime::open(&paths).unwrap();
        assert_eq!(runtime.store.path(), paths.dbPath.as_path());
        let mut layer = commandPorts::new(
            runtime.mapper.clone(),
            runtime.mapper.clone(),
            runtime.chunkManager.clone(),
            repoLockManager::new(),
            paths.tempChunkRoot.clone(),
        );
        let repo = commandService::generateRepo(&mut layer, &target).unwrap();
        versionId = commandService::backUpRepo(&mut layer, repo.getRepoId()).unwrap();
    }

    assert!(paths.dbPath.is_file());
    assert!(paths.dbPath.starts_with(&paths.dataDir));
    assert!(paths.tempChunkRoot.starts_with(&paths.cacheDir));
    assert!(!paths.tempChunkRoot.join(versionId.to_string()).exists());

    {
        let runtime = sqliteRuntime::open(&paths).unwrap();
        assert!(runtime
            .mapper
            .getVersionIdentity(versionId)
            .unwrap()
            .is_some());
    }

    fs::remove_dir_all(&root).unwrap();
}
