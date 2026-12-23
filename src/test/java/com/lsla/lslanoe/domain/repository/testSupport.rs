#![allow(
    dead_code,
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables,
    unused_imports
)]

// 测试支撑组件（基于 Infru::mapper 的 SQLite 具体实现 + 测试辅助工具）。
// - 所有持久化测试统一使用 SQLite 文件数据库；
// - seed* / 查询辅助函数通过独立 SQLite 连接读写同一个临时数据库文件；
// - 其余函数为测试专用工具：临时目录、临时版本号清理、确定性随机字节、
//   权限文本转换、UTF-8 读取与文件投影构造。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{params, Connection};

use lslaNoe::module::Core::applicationService::queryService::fileVO;
use lslaNoe::module::Core::domain::mapper::autoBackupView;
use lslaNoe::module::Core::domain::mapper::queryMapper;
use lslaNoe::module::Core::domain::repository::others::metainfo::file;
use lslaNoe::module::Core::domain::repository::others::metainfo::folderStructure;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::Infru::system::pathUtil;
use lslaNoe::module::Core::Infru::system::posix;
use lslaNoe::module::Core::Infru::system::time;
use lslaNoe::module::Core::Infru::system::time::instant;

pub use lslaNoe::module::Core::Infru::mapper::sqliteChunkManager;
pub use lslaNoe::module::Core::Infru::mapper::sqliteMapper;
pub use lslaNoe::module::Core::Infru::mapper::sqliteStore;

/* ------------------------------------------------------------------ */
/* 临时目录与随机字节工具                                              */
/* ------------------------------------------------------------------ */

static tempDirCounter: AtomicU64 = AtomicU64::new(0);
static tempVersionCounter: AtomicI64 = AtomicI64::new(0);

pub fn tempDir(prefix: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let index = tempDirCounter.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!(
        "lsla-{prefix}-{}-{}-{}",
        std::process::id(),
        nanos,
        index
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

/* 测试临时版本号用；与 SQLite 中的自增 id 无耦合。 */
pub fn uniqueVersionId() -> i64 {
    let base = (std::process::id() as i64 % 1_000_000) * 1_000 + 100;
    base + tempVersionCounter.fetch_add(1, Ordering::SeqCst)
}

/* 确定性伪随机字节（对应测试里的 new Random(seed).nextBytes）。 */
pub fn randomBytes(size: usize, seed: u64) -> Vec<u8> {
    let mut state = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let mut out = Vec::with_capacity(size);
    for _ in 0..size {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        out.push((state >> 33) as u8);
    }
    out
}

pub fn writeRandom(path: &Path, size: usize, seed: u64) {
    std::fs::write(path, randomBytes(size, seed)).unwrap();
}

/* ------------------------------------------------------------------ */
/* SQLite 测试数据库构造与共享存储                                     */
/* ------------------------------------------------------------------ */

pub fn newTestStore(prefix: &str) -> Arc<sqliteStore> {
    let dir = tempDir(prefix);
    let dbPath = dir.join("lslaNoe.db");
    let store = sqliteStore::open(dbPath).unwrap();
    // 并行测试各自使用独立数据库文件与临时 chunk 根目录；
    // 仍把版本自增起点挪到进程内唯一区间，避免多个测试库同时分配到相同 versionId。
    let versionBase = uniqueVersionId() * 1_000_000;
    let conn = Connection::open(store.path()).unwrap();
    conn.execute("DELETE FROM sqlite_sequence WHERE name = 'versions'", [])
        .unwrap();
    conn.execute(
        "INSERT INTO sqlite_sequence (name, seq) VALUES ('versions', ?1)",
        params![versionBase],
    )
    .unwrap();
    store
}

pub fn newSqliteMapper(prefix: &str) -> sqliteMapper {
    sqliteMapper::new(newTestStore(prefix))
}

pub fn newSqliteChunkManager(prefix: &str) -> sqliteChunkManager {
    sqliteChunkManager::new(newTestStore(prefix))
}

pub fn newSqlitePair(prefix: &str) -> (sqliteMapper, Arc<sqliteChunkManager>) {
    let store = newTestStore(prefix);
    let mapper = sqliteMapper::new(store.clone());
    let chunks = Arc::new(sqliteChunkManager::new(store));
    (mapper, chunks)
}

/* ------------------------------------------------------------------ */
/* 测试用的 SQLite 行模型与直接烧录 / 查询辅助                         */
/* ------------------------------------------------------------------ */

#[derive(Clone)]
pub struct repoRow {
    pub repoId: i64,
    pub targetPath: Option<PathBuf>,
    pub generateTime: instant,
    pub versionIds: Vec<i64>,
}

#[derive(Clone)]
pub struct versionRow {
    pub repoId: i64,
    pub versionId: i64,
    pub generateTime: instant,
    pub targetPath: PathBuf,
    pub folderStructure: Option<folderStructure>,
    pub files: Vec<file>,
}

fn openDb(mapper: &sqliteMapper) -> Connection {
    let conn = Connection::open(mapper.store().path()).unwrap();
    conn.busy_timeout(Duration::from_secs(5)).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    conn
}

fn insertFolderNode(
    conn: &Connection,
    versionId: i64,
    node: &folderStructure,
    parentNodeId: Option<i64>,
    childIndex: i64,
    nextNodeId: &mut i64,
) {
    let nodeId = *nextNodeId;
    *nextNodeId += 1;
    conn.execute(
        "INSERT INTO folder_nodes (version_id, node_id, parent_node_id, child_index, relative_path, last_modified_time, permissions, owner, group_name) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            versionId,
            nodeId,
            parentNodeId,
            childIndex,
            pathUtil::pathText(node.getRelativePath()),
            time::instantToString(node.getLastModifiedTime()),
            posix::toString(node.getPermissions()),
            node.getOwner(),
            node.getGroup(),
        ],
    )
    .unwrap();
    for (index, child) in node.getChildren().iter().enumerate() {
        insertFolderNode(
            conn,
            versionId,
            child,
            Some(nodeId),
            index as i64,
            nextNodeId,
        );
    }
}

pub fn seedRepo(mapper: &sqliteMapper, row: repoRow, status: pathStatus) {
    let conn = openDb(mapper);
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    conn.execute("DELETE FROM repos WHERE repo_id = ?1", params![row.repoId])
        .unwrap();
    let targetPath = row.targetPath.as_ref().map(|path| pathUtil::pathText(path));
    conn.execute(
        "INSERT INTO repos (repo_id, target_path, generate_time, path_status) VALUES (?1, ?2, ?3, ?4)",
        params![
            row.repoId,
            targetPath,
            time::instantToString(row.generateTime),
            status.name()
        ],
    )
    .unwrap();
    for (position, versionId) in row.versionIds.iter().enumerate() {
        conn.execute(
            "INSERT INTO repo_version_refs (repo_id, version_id, position) VALUES (?1, ?2, ?3)",
            params![row.repoId, versionId, position as i64],
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
}

pub fn seedVersion(mapper: &sqliteMapper, row: versionRow) {
    let conn = openDb(mapper);
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    conn.execute(
        "DELETE FROM versions WHERE version_id = ?1",
        params![row.versionId],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO versions (version_id, repo_id, generate_time, target_path) VALUES (?1, ?2, ?3, ?4)",
        params![
            row.versionId,
            row.repoId,
            time::instantToString(row.generateTime),
            pathUtil::pathText(&row.targetPath)
        ],
    )
    .unwrap();
    if let Some(folder) = row.folderStructure.as_ref() {
        let mut nextNodeId = 0i64;
        insertFolderNode(&conn, row.versionId, folder, None, 0, &mut nextNodeId);
    }
    for (fileIndex, entry) in row.files.iter().enumerate() {
        let index = fileIndex as i64;
        conn.execute(
            "INSERT INTO version_files (version_id, file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id, is_init_finished) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1)",
            params![
                row.versionId,
                index,
                pathUtil::pathText(entry.getRelativePath()),
                entry.getSize(),
                time::instantToString(entry.getLastModifiedTime()),
                posix::toString(entry.getPermissions()),
                entry.getOwner(),
                entry.getGroup(),
                entry.getFileId(),
                entry.getIntnlFileId(),
            ],
        )
        .unwrap();
        for (chunkIndex, chunkHash) in entry.getChunkHashList().iter().enumerate() {
            conn.execute(
                "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, ?2, ?3, ?4)",
                params![row.versionId, index, chunkIndex as i64, chunkHash],
            )
            .unwrap();
        }
    }
    conn.execute_batch("COMMIT").unwrap();
}

pub fn removeVersionRow(mapper: &sqliteMapper, versionId: i64) {
    let conn = openDb(mapper);
    conn.execute(
        "DELETE FROM versions WHERE version_id = ?1",
        params![versionId],
    )
    .unwrap();
}

pub fn setAutoBackup(mapper: &sqliteMapper, view: autoBackupView) {
    let conn = openDb(mapper);
    conn.execute(
        "INSERT INTO auto_backup (repo_id, interval_secs, interval_nanos, last_backup_time, next_backup_time) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(repo_id) DO UPDATE SET interval_secs = excluded.interval_secs, interval_nanos = excluded.interval_nanos, last_backup_time = excluded.last_backup_time, next_backup_time = excluded.next_backup_time",
        params![
            view.repoId,
            view.interval.as_secs() as i64,
            view.interval.subsec_nanos() as i64,
            time::instantToString(view.lastBackupTime),
            time::instantToString(view.nextBackupTime),
        ],
    )
    .unwrap();
}

pub fn countRepos(mapper: &sqliteMapper) -> usize {
    mapper.listRepos().unwrap().len()
}

pub fn countVersions(mapper: &sqliteMapper) -> usize {
    let conn = openDb(mapper);
    conn.query_row("SELECT COUNT(*) FROM versions", [], |row| {
        row.get::<_, i64>(0)
    })
    .unwrap() as usize
}

pub fn hasRepo(mapper: &sqliteMapper, repoId: i64) -> bool {
    mapper.getRepo(repoId).unwrap().is_some()
}

pub fn hasVersion(mapper: &sqliteMapper, versionId: i64) -> bool {
    mapper.getVersionIdentity(versionId).unwrap().is_some()
}

pub fn repoVersionIds(mapper: &sqliteMapper, repoId: i64) -> Option<Vec<i64>> {
    mapper
        .getRepo(repoId)
        .unwrap()
        .map(|repo| repo.getVersionIds().to_vec())
}

pub fn pathStatusOf(mapper: &sqliteMapper, repoId: i64) -> Option<pathStatus> {
    mapper
        .getRepo(repoId)
        .unwrap()
        .map(|repo| repo.getPathStatus())
}

pub fn table1OfVersion(mapper: &sqliteMapper, versionId: i64) -> HashSet<String> {
    let conn = openDb(mapper);
    let mut stmt = conn
        .prepare("SELECT chunk_hash FROM version_chunk_refs WHERE version_id = ?1")
        .unwrap();
    let rows = stmt
        .query_map(params![versionId], |row| row.get::<_, String>(0))
        .unwrap();
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row.unwrap());
    }
    out
}

pub fn table1Keys(mapper: &sqliteMapper) -> HashSet<i64> {
    let conn = openDb(mapper);
    let mut stmt = conn
        .prepare("SELECT DISTINCT version_id FROM version_chunk_refs")
        .unwrap();
    let rows = stmt.query_map([], |row| row.get::<_, i64>(0)).unwrap();
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row.unwrap());
    }
    out
}

pub fn table2FirstIntnlFileId(mapper: &sqliteMapper) -> Option<i64> {
    let conn = openDb(mapper);
    conn.query_row(
        "SELECT intnl_file_id FROM chunk_identities LIMIT 1",
        [],
        |row| row.get::<_, i64>(0),
    )
    .ok()
}

pub fn table2Keys(mapper: &sqliteMapper) -> HashSet<String> {
    let conn = openDb(mapper);
    let mut stmt = conn
        .prepare("SELECT chunk_hash FROM chunk_identities")
        .unwrap();
    let rows = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row.unwrap());
    }
    out
}

pub fn table2OwnerHashes(mapper: &sqliteMapper, repoId: i64) -> HashSet<String> {
    let conn = openDb(mapper);
    let mut stmt = conn
        .prepare("SELECT chunk_hash FROM chunk_identities WHERE repo_id = ?1")
        .unwrap();
    let rows = stmt
        .query_map(params![repoId], |row| row.get::<_, String>(0))
        .unwrap();
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row.unwrap());
    }
    out
}

pub fn unionTable1Hashes(mapper: &sqliteMapper, versionIds: &[i64]) -> HashSet<String> {
    let mut out = HashSet::new();
    for versionId in versionIds {
        out.extend(table1OfVersion(mapper, *versionId));
    }
    out
}

pub fn seedVersionChunkRefs(mapper: &sqliteMapper, versionId: i64, hashes: &[&str]) {
    let conn = openDb(mapper);
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    for hash in hashes {
        conn.execute(
            "INSERT OR IGNORE INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
            params![versionId, hash],
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
}

pub fn seedChunkIdentity(mapper: &sqliteMapper, repoId: i64, chunkHash: &str, intnlFileId: i64) {
    let conn = openDb(mapper);
    conn.execute(
        "INSERT OR REPLACE INTO chunk_identities (chunk_hash, repo_id, intnl_file_id) VALUES (?1, ?2, ?3)",
        params![chunkHash, repoId, intnlFileId],
    )
    .unwrap();
}

pub fn versionFiles(mapper: &sqliteMapper, versionId: i64) -> Vec<fileVO> {
    mapper.getVersionVoForDiff(versionId).unwrap().files
}

pub fn autoBackupOf(mapper: &sqliteMapper, repoId: i64) -> Option<autoBackupView> {
    mapper.getAutoBackup(repoId).unwrap()
}

/* ------------------------------------------------------------------ */
/* 其它小工具                                                          */
/* ------------------------------------------------------------------ */

pub fn setPermsString(path: &Path, text: &str) {
    let set = posix::fromString(text);
    posix::setPermissions(path, &set).unwrap();
}

pub fn permsString(path: &Path) -> String {
    let meta = std::fs::metadata(path).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let set = posix::permissionsFromMode(meta.permissions().mode());
    posix::toString(&set)
}

pub fn readUtf8(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/* 供测试灵活构造版本 / 文件。 */
pub fn fileForTest(
    relativePath: &str,
    size: i64,
    chunks: Vec<&str>,
    fileId: i64,
    intnlFileId: Option<i64>,
) -> file {
    file::new(
        PathBuf::from(relativePath),
        size,
        time::epoch(),
        posix::permissionSet::new(),
        None,
        None,
        chunks.into_iter().map(|s| s.to_string()).collect(),
        fileId,
        1,
        1,
    )
}
