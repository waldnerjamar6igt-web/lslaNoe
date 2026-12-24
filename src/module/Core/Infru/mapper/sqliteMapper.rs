// 基础设施层持久化具体实现：commandMapper / queryMapper 的 SQLite 版（Infru::mapper）。
// 元信息（repo / version / 文件元信息 / 文件夹树 / 表1 / 表2）
// 全部存放在 SQLite 数据库中；通过共享的 Arc<sqliteStore> 与 sqliteChunkManager
// 共用同一个连接与事务，因此 rollback 会同时恢复元数据与 chunk 内容。
// 本文件只实现 domain::mapper 定义的接口，不承载业务编排或锁规则。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension};

use crate::error::{error, errorCode, result};
use crate::module::Core::applicationService::queryService::chunkUsageVO;
use crate::module::Core::applicationService::queryService::fileVO;
use crate::module::Core::applicationService::queryService::folderNodeVO;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::others::metainfo::file;
use crate::module::Core::domain::repository::others::metainfo::folderStructure;
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::repo::repoFactory;
use crate::module::Core::domain::repository::version::loadScope;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::domain::repository::version::versionFactory;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::time;

use super::sqliteCodecModule as codec;
use super::sqliteStoreModule::mapSqliteError;
use super::sqliteStoreModule::sqliteStore;

#[derive(Clone)]
pub struct sqliteMapper {
    store: Arc<sqliteStore>,
}

impl sqliteMapper {
    pub fn new(store: Arc<sqliteStore>) -> Self {
        logging::initialize();
        log::debug!("sqliteMapper 装配完成");
        Self { store }
    }

    pub fn store(&self) -> Arc<sqliteStore> {
        self.store.clone()
    }
}

struct repoHeader {
    repoId: i64,
    targetPath: Option<String>,
    generateTime: String,
    pathStatus: String,
}

struct versionHeader {
    repoId: i64,
    versionId: i64,
    generateTime: String,
    targetPath: String,
}

struct folderDbRow {
    nodeId: i64,
    parentNodeId: Option<i64>,
    childIndex: i64,
    relativePath: String,
    lastModifiedTime: String,
    permissions: String,
    owner: Option<String>,
    groupName: Option<String>,
}

struct fileDbRow {
    fileIndex: i64,
    relativePath: String,
    size: i64,
    lastModifiedTime: String,
    permissions: String,
    owner: Option<String>,
    groupName: Option<String>,
    fileId: i64,
    intnlFileId: Option<i64>,
}

fn queryRepoHeader(conn: &Connection, repoId: i64) -> result<Option<repoHeader>> {
    conn.query_row(
        "SELECT repo_id, target_path, generate_time, path_status FROM repos WHERE repo_id = ?1",
        params![repoId],
        |row| {
            Ok(repoHeader {
                repoId: row.get(0)?,
                targetPath: row.get(1)?,
                generateTime: row.get(2)?,
                pathStatus: row.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|e| mapSqliteError("查询 repo 失败", e))
}

fn queryAllRepoHeaders(conn: &Connection) -> result<Vec<repoHeader>> {
    let mut stmt = conn
        .prepare("SELECT repo_id, target_path, generate_time, path_status FROM repos ORDER BY repo_id ASC")
        .map_err(|e| mapSqliteError("准备 repo 列表查询失败", e))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(repoHeader {
                repoId: row.get(0)?,
                targetPath: row.get(1)?,
                generateTime: row.get(2)?,
                pathStatus: row.get(3)?,
            })
        })
        .map_err(|e| mapSqliteError("查询 repo 列表失败", e))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| mapSqliteError("读取 repo 列表行失败", e))?);
    }
    Ok(out)
}

fn loadVersionIds(conn: &Connection, repoId: i64) -> result<Vec<i64>> {
    let mut stmt = conn
        .prepare("SELECT version_id FROM repo_version_refs WHERE repo_id = ?1 ORDER BY position ASC, version_id ASC")
        .map_err(|e| mapSqliteError("准备 repo 版本引用查询失败", e))?;
    let rows = stmt
        .query_map(params![repoId], |row| row.get::<_, i64>(0))
        .map_err(|e| mapSqliteError("查询 repo 版本引用失败", e))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| mapSqliteError("读取 repo 版本引用行失败", e))?);
    }
    Ok(out)
}

fn buildRepoFromHeader(conn: &Connection, header: &repoHeader) -> result<repo> {
    let versionIds = loadVersionIds(conn, header.repoId)?;
    let targetPath = codec::decodeOptionalPath(header.targetPath.clone());
    let generateTime = codec::decodeInstant(&header.generateTime)?;
    let status = codec::decodePathStatus(&header.pathStatus)?;
    Ok(repoFactory::newRepo(
        header.repoId,
        targetPath,
        generateTime,
        versionIds,
        status,
    ))
}

fn queryVersionHeader(conn: &Connection, versionId: i64) -> result<Option<versionHeader>> {
    conn.query_row(
        "SELECT repo_id, version_id, generate_time, target_path FROM versions WHERE version_id = ?1",
        params![versionId],
        |row| {
            Ok(versionHeader {
                repoId: row.get(0)?,
                versionId: row.get(1)?,
                generateTime: row.get(2)?,
                targetPath: row.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|e| mapSqliteError("查询 version 失败", e))
}

fn loadFolderStructure(conn: &Connection, versionId: i64) -> result<Option<folderStructure>> {
    let mut stmt = conn
        .prepare(
            "SELECT node_id, parent_node_id, child_index, relative_path, last_modified_time, permissions, owner, group_name FROM folder_nodes WHERE version_id = ?1 ORDER BY node_id ASC",
        )
        .map_err(|e| mapSqliteError("准备 folder_nodes 查询失败", e))?;
    let rows = stmt
        .query_map(params![versionId], |row| {
            Ok(folderDbRow {
                nodeId: row.get(0)?,
                parentNodeId: row.get(1)?,
                childIndex: row.get(2)?,
                relativePath: row.get(3)?,
                lastModifiedTime: row.get(4)?,
                permissions: row.get(5)?,
                owner: row.get(6)?,
                groupName: row.get(7)?,
            })
        })
        .map_err(|e| mapSqliteError("查询 folder_nodes 失败", e))?;
    let mut nodeRows = Vec::new();
    for row in rows {
        nodeRows.push(row.map_err(|e| mapSqliteError("读取 folder_nodes 行失败", e))?);
    }
    if nodeRows.is_empty() {
        return Ok(None);
    }
    let mut nodes: HashMap<i64, folderDbRow> = HashMap::new();
    for row in nodeRows {
        if nodes.insert(row.nodeId, row).is_some() {
            return Err(error::dbOf("folder_nodes 中存在重复 node_id"));
        }
    }
    let rootIds: Vec<i64> = nodes
        .values()
        .filter(|row| row.parentNodeId.is_none())
        .map(|row| row.nodeId)
        .collect();
    if rootIds.len() != 1 {
        return Err(error::dbOf(format!(
            "folder_nodes 根节点数量非法: {}",
            rootIds.len()
        )));
    }
    let mut children: HashMap<Option<i64>, Vec<i64>> = HashMap::new();
    for row in nodes.values() {
        children
            .entry(row.parentNodeId)
            .or_default()
            .push(row.nodeId);
    }
    for childIds in children.values_mut() {
        childIds.sort_by_key(|id| (nodes[id].childIndex, *id));
    }
    let mut visited = HashSet::new();
    let root = buildFolderNode(rootIds[0], &nodes, &children, &mut visited)?;
    if visited.len() != nodes.len() {
        return Err(error::dbOf("folder_nodes 存在不可达节点或环"));
    }
    Ok(Some(root))
}

fn buildFolderNode(
    nodeId: i64,
    nodes: &HashMap<i64, folderDbRow>,
    children: &HashMap<Option<i64>, Vec<i64>>,
    visited: &mut HashSet<i64>,
) -> result<folderStructure> {
    if !visited.insert(nodeId) {
        return Err(error::dbOf("folder_nodes 存在环或重复引用"));
    }
    let row = nodes
        .get(&nodeId)
        .ok_or_else(|| error::dbOf(format!("folder_nodes 缺少节点 {nodeId}")))?;
    let mut childStructures = Vec::new();
    if let Some(childIds) = children.get(&Some(nodeId)) {
        for childId in childIds {
            childStructures.push(buildFolderNode(*childId, nodes, children, visited)?);
        }
    }
    let lastModifiedTime = codec::decodeInstant(&row.lastModifiedTime)?;
    let permissions = codec::decodePermissions(&row.permissions)?;
    Ok(folderStructure::new(
        PathBuf::from(&row.relativePath),
        lastModifiedTime,
        permissions,
        row.owner.clone(),
        row.groupName.clone(),
        childStructures,
    ))
}

fn saveFolderStructure(
    conn: &Connection,
    versionId: i64,
    folder: Option<&folderStructure>,
) -> result<()> {
    conn.execute(
        "DELETE FROM folder_nodes WHERE version_id = ?1",
        params![versionId],
    )
    .map_err(|e| mapSqliteError("清理旧 folder_nodes 失败", e))?;
    let Some(root) = folder else {
        return Ok(());
    };
    let mut stmt = conn
        .prepare(
            "INSERT INTO folder_nodes (version_id, node_id, parent_node_id, child_index, relative_path, last_modified_time, permissions, owner, group_name) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )
        .map_err(|e| mapSqliteError("准备 folder_nodes 写入失败", e))?;
    let mut nextNodeId = 0i64;
    insertFolderNode(&mut stmt, versionId, root, None, 0, &mut nextNodeId)
}

fn insertFolderNode(
    stmt: &mut rusqlite::Statement<'_>,
    versionId: i64,
    node: &folderStructure,
    parentNodeId: Option<i64>,
    childIndex: i64,
    nextNodeId: &mut i64,
) -> result<()> {
    let nodeId = *nextNodeId;
    *nextNodeId += 1;
    stmt.execute(params![
        versionId,
        nodeId,
        parentNodeId,
        childIndex,
        codec::encodePath(node.getRelativePath()),
        codec::encodeInstant(node.getLastModifiedTime()),
        codec::encodePermissions(node.getPermissions()),
        node.getOwner(),
        node.getGroup(),
    ])
    .map_err(|e| mapSqliteError("写 folder_nodes 失败", e))?;
    for (index, child) in node.getChildren().iter().enumerate() {
        insertFolderNode(
            stmt,
            versionId,
            child,
            Some(nodeId),
            index as i64,
            nextNodeId,
        )?;
    }
    Ok(())
}

fn loadFileRows(conn: &Connection, versionId: i64) -> result<Vec<fileDbRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id FROM version_files WHERE version_id = ?1 ORDER BY file_index ASC",
        )
        .map_err(|e| mapSqliteError("准备 version_files 查询失败", e))?;
    let rows = stmt
        .query_map(params![versionId], |row| {
            Ok(fileDbRow {
                fileIndex: row.get(0)?,
                relativePath: row.get(1)?,
                size: row.get(2)?,
                lastModifiedTime: row.get(3)?,
                permissions: row.get(4)?,
                owner: row.get(5)?,
                groupName: row.get(6)?,
                fileId: row.get(7)?,
                intnlFileId: row.get(8)?,
            })
        })
        .map_err(|e| mapSqliteError("查询 version_files 失败", e))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| mapSqliteError("读取 version_files 行失败", e))?);
    }
    Ok(out)
}

fn loadChunkLists(conn: &Connection, versionId: i64) -> result<HashMap<i64, Vec<String>>> {
    let mut stmt = conn
        .prepare(
            "SELECT file_index, chunk_hash FROM file_chunks WHERE version_id = ?1 ORDER BY file_index ASC, chunk_index ASC",
        )
        .map_err(|e| mapSqliteError("准备 file_chunks 查询失败", e))?;
    let rows = stmt
        .query_map(params![versionId], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| mapSqliteError("查询 file_chunks 失败", e))?;
    let mut out: HashMap<i64, Vec<String>> = HashMap::new();
    for row in rows {
        let (fileIndex, chunkHash) =
            row.map_err(|e| mapSqliteError("读取 file_chunks 行失败", e))?;
        out.entry(fileIndex).or_default().push(chunkHash);
    }
    Ok(out)
}

fn buildFiles(
    conn: &Connection,
    versionId: i64,
    repoId: i64,
    withChunks: bool,
) -> result<Vec<file>> {
    let rows = loadFileRows(conn, versionId)?;
    let chunks = if withChunks {
        loadChunkLists(conn, versionId)?
    } else {
        HashMap::new()
    };
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let lastModifiedTime = codec::decodeInstant(&row.lastModifiedTime)?;
        let permissions = codec::decodePermissions(&row.permissions)?;
        let chunkList = if withChunks {
            chunks.get(&row.fileIndex).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        out.push(file::new(
            PathBuf::from(row.relativePath),
            row.size,
            lastModifiedTime,
            permissions,
            row.owner,
            row.groupName,
            chunkList,
            row.fileId,
            versionId,
            repoId,
        ));
    }
    Ok(out)
}

fn buildFileVOs(conn: &Connection, versionId: i64) -> result<Vec<fileVO>> {
    let rows = loadFileRows(conn, versionId)?;
    let chunks = loadChunkLists(conn, versionId)?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let lastModifiedTime = codec::decodeInstant(&row.lastModifiedTime)?;
        let permissions = codec::decodePermissions(&row.permissions)?;
        let chunkList = chunks.get(&row.fileIndex).cloned().unwrap_or_default();
        out.push(fileVO::new(
            PathBuf::from(row.relativePath),
            row.size,
            lastModifiedTime,
            permissions,
            row.owner,
            row.groupName,
            chunkList,
            row.fileId,
            row.intnlFileId,
        ));
    }
    Ok(out)
}

fn saveFiles(conn: &Connection, versionId: i64, files: &[file]) -> result<()> {
    conn.execute(
        "DELETE FROM version_files WHERE version_id = ?1",
        params![versionId],
    )
    .map_err(|e| mapSqliteError("清理旧 version_files 失败", e))?;
    let mut fileStmt = conn
        .prepare(
            "INSERT INTO version_files (version_id, file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id, is_init_finished) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0)",
        )
        .map_err(|e| mapSqliteError("准备 version_files 写入失败", e))?;
    let mut chunkStmt = conn
        .prepare(
            "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, ?2, ?3, ?4)",
        )
        .map_err(|e| mapSqliteError("准备 file_chunks 写入失败", e))?;
    for (index, entry) in files.iter().enumerate() {
        let fileIndex = index as i64;
        fileStmt
            .execute(params![
                versionId,
                fileIndex,
                codec::encodePath(entry.getRelativePath()),
                entry.getSize(),
                codec::encodeInstant(entry.getLastModifiedTime()),
                codec::encodePermissions(entry.getPermissions()),
                entry.getOwner(),
                entry.getGroup(),
                entry.getFileId(),
                entry.getIntnlFileId(),
            ])
            .map_err(|e| mapSqliteError("写 version_files 失败", e))?;
        for (chunkIndex, chunkHash) in entry.getChunkHashList().iter().enumerate() {
            chunkStmt
                .execute(params![versionId, fileIndex, chunkIndex as i64, chunkHash])
                .map_err(|e| mapSqliteError("写 file_chunks 失败", e))?;
        }
    }
    Ok(())
}

fn loadIdentityByChunk(conn: &Connection, repoId: i64) -> result<HashMap<String, HashSet<i64>>> {
    let mut stmt = conn
        .prepare("SELECT chunk_hash, intnl_file_id FROM chunk_identities WHERE repo_id = ?1")
        .map_err(|e| mapSqliteError("准备 chunk_identities 查询失败", e))?;
    let rows = stmt
        .query_map(params![repoId], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| mapSqliteError("查询 chunk_identities 失败", e))?;
    let mut out: HashMap<String, HashSet<i64>> = HashMap::new();
    for row in rows {
        let (chunkHash, identity) =
            row.map_err(|e| mapSqliteError("读取 chunk_identities 行失败", e))?;
        out.entry(chunkHash).or_default().insert(identity);
    }
    Ok(out)
}

fn folderNodeVoOf(node: &folderStructure) -> folderNodeVO {
    let children = node.getChildren().iter().map(folderNodeVoOf).collect();
    folderNodeVO::new(
        node.getRelativePath().to_path_buf(),
        node.getLastModifiedTime(),
        node.getPermissions().clone(),
        node.getOwner().map(|s| s.to_string()),
        node.getGroup().map(|s| s.to_string()),
        children,
    )
}

impl commandMapper for sqliteMapper {
    fn generateRepo(&mut self) -> result<repo> {
        self.store.withAtomicConnection(|conn| {
            let generateTime = time::now();
            conn.execute(
                "INSERT INTO repos (target_path, generate_time, path_status) VALUES (NULL, ?1, ?2)",
                params![
                    codec::encodeInstant(generateTime),
                    codec::encodePathStatus(pathStatus::reachable)
                ],
            )
            .map_err(|e| mapSqliteError("写入 repo 失败", e))?;
            let repoId = conn.last_insert_rowid();
            log::debug!("sqliteMapper generateRepo: repoId={repoId}");
            Ok(repoFactory::newRepo(
                repoId,
                None,
                generateTime,
                Vec::new(),
                pathStatus::reachable,
            ))
        })
    }

    fn getRepoForCleanChunk(&mut self, repoId: i64) -> result<repo> {
        self.store.withConnection(|conn| {
            let header = queryRepoHeader(conn, repoId)?.ok_or_else(|| {
                error::illegalStateOf(format!("库里没有这个 repo: {repoId}"))
            })?;
            let mut chunkHashsOfRepo: HashSet<String> = HashSet::new();
            {
                let mut stmt = conn
                    .prepare(
                        "SELECT DISTINCT vcr.chunk_hash FROM version_chunk_refs vcr JOIN versions v ON v.version_id = vcr.version_id WHERE v.repo_id = ?1",
                    )
                    .map_err(|e| mapSqliteError("准备仓库 chunk 引用查询失败", e))?;
                let rows = stmt
                    .query_map(params![repoId], |row| row.get::<_, String>(0))
                    .map_err(|e| mapSqliteError("查询仓库 chunk 引用失败", e))?;
                for row in rows {
                    chunkHashsOfRepo
                        .insert(row.map_err(|e| mapSqliteError("读取仓库 chunk 引用行失败", e))?);
                }
            }
            let mut chunkHashOfRepoHistory: HashSet<String> = HashSet::new();
            {
                let mut stmt = conn
                    .prepare("SELECT chunk_hash FROM chunk_identities WHERE repo_id = ?1")
                    .map_err(|e| mapSqliteError("准备历史身份查询失败", e))?;
                let rows = stmt
                    .query_map(params![repoId], |row| row.get::<_, String>(0))
                    .map_err(|e| mapSqliteError("查询历史身份失败", e))?;
                for row in rows {
                    chunkHashOfRepoHistory
                        .insert(row.map_err(|e| mapSqliteError("读取历史身份行失败", e))?);
                }
            }
            let versionIds = loadVersionIds(conn, repoId)?;
            let targetPath = codec::decodeOptionalPath(header.targetPath.clone());
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let status = codec::decodePathStatus(&header.pathStatus)?;
            log::debug!(
                "sqliteMapper getRepoForCleanChunk: repoId={repoId}, current={}, history={}",
                chunkHashsOfRepo.len(),
                chunkHashOfRepoHistory.len()
            );
            Ok(repoFactory::newRepoForCleanChunk(
                repoId,
                targetPath,
                generateTime,
                versionIds,
                status,
                chunkHashsOfRepo,
                chunkHashOfRepoHistory,
            ))
        })
    }

    fn save(&mut self, repo: &repo) -> result<()> {
        self.store.withAtomicConnection(|conn| {
            conn.execute(
                "INSERT INTO repos (repo_id, target_path, generate_time, path_status) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(repo_id) DO UPDATE SET target_path = excluded.target_path, generate_time = excluded.generate_time",
                params![
                    repo.getRepoId(),
                    codec::encodeOptionalPath(repo.getTargetPath()),
                    codec::encodeInstant(repo.getGenerateTime()),
                    codec::encodePathStatus(repo.getPathStatus())
                ],
            )
            .map_err(|e| mapSqliteError("保存 repo 失败", e))?;
            conn.execute(
                "DELETE FROM repo_version_refs WHERE repo_id = ?1",
                params![repo.getRepoId()],
            )
            .map_err(|e| mapSqliteError("清理 repo 版本引用失败", e))?;
            let mut stmt = conn
                .prepare(
                    "INSERT INTO repo_version_refs (repo_id, version_id, position) VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| mapSqliteError("准备 repo 版本引用写入失败", e))?;
            for (position, versionId) in repo.getVersionIds().iter().enumerate() {
                stmt.execute(params![repo.getRepoId(), versionId, position as i64])
                    .map_err(|e| mapSqliteError("写 repo 版本引用失败", e))?;
            }
            Ok(())
        })
    }

    fn generateVersion(&mut self, repoId: i64) -> result<version> {
        self.store.withAtomicConnection(|conn| {
            let header = queryRepoHeader(conn, repoId)?.ok_or_else(|| {
                error::illegalStateOf(format!("库里没有这个 repo: {repoId}"))
            })?;
            let targetPathText = header.targetPath.ok_or_else(|| {
                error::illegalStateOf(format!("该 repo 尚未 init 目标路径: {repoId}"))
            })?;
            let targetPath = PathBuf::from(targetPathText);
            let versionIds = loadVersionIds(conn, repoId)?;
            let mut chunkHashsOfRepo: HashSet<String> = HashSet::new();
            for versionId in &versionIds {
                let mut stmt = conn
                    .prepare("SELECT chunk_hash FROM version_chunk_refs WHERE version_id = ?1")
                    .map_err(|e| mapSqliteError("准备版本 chunk 引用查询失败", e))?;
                let rows = stmt
                    .query_map(params![versionId], |row| row.get::<_, String>(0))
                    .map_err(|e| mapSqliteError("查询版本 chunk 引用失败", e))?;
                for row in rows {
                    chunkHashsOfRepo
                        .insert(row.map_err(|e| mapSqliteError("读取版本 chunk 引用行失败", e))?);
                }
            }
            let identityMap = loadIdentityByChunk(conn, repoId)?;
            let generateTime = time::now();
            conn.execute(
                "INSERT INTO versions (repo_id, generate_time, target_path) VALUES (?1, ?2, ?3)",
                params![
                    repoId,
                    codec::encodeInstant(generateTime),
                    codec::encodePath(&targetPath)
                ],
            )
            .map_err(|e| mapSqliteError("写入 version 失败", e))?;
            let versionId = conn.last_insert_rowid();
            let nextPosition: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(position), -1) + 1 FROM repo_version_refs WHERE repo_id = ?1",
                    params![repoId],
                    |row| row.get(0),
                )
                .map_err(|e| mapSqliteError("计算 repo 版本引用位置失败", e))?;
            conn.execute(
                "INSERT INTO repo_version_refs (repo_id, version_id, position) VALUES (?1, ?2, ?3)",
                params![repoId, versionId, nextPosition],
            )
            .map_err(|e| mapSqliteError("写入 repo 版本引用失败", e))?;
            log::debug!(
                "sqliteMapper generateVersion: repoId={repoId}, versionId={versionId}"
            );
            Ok(versionFactory::newVersionForGenerate(
                repoId,
                versionId,
                generateTime,
                targetPath,
                chunkHashsOfRepo,
                identityMap,
            ))
        })
    }

    fn getVersionForRestore(&mut self, versionId: i64) -> result<version> {
        self.store.withConnection(|conn| {
            let header = queryVersionHeader(conn, versionId)?
                .ok_or_else(|| error::illegalStateOf(format!("库里没有这个版本: {versionId}")))?;
            let folder = loadFolderStructure(conn, versionId)?;
            let files = buildFiles(conn, versionId, header.repoId, true)?;
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let targetPath = PathBuf::from(header.targetPath);
            Ok(versionFactory::newVersionLoaded(
                header.repoId,
                versionId,
                generateTime,
                targetPath,
                folder,
                files,
                loadScope::content,
            ))
        })
    }

    fn finishGenerateVersion(&mut self, version: &version) -> result<()> {
        let folder = version.getFolderStructure()?.cloned();
        let files = version.getFiles()?.to_vec();
        let versionId = version.getVersionId();
        self.store.withAtomicConnection(|conn| {
            let repoId: i64 = conn
                .query_row(
                    "SELECT repo_id FROM versions WHERE version_id = ?1",
                    params![versionId],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| mapSqliteError("查询 version 所属 repo 失败", e))?
                .ok_or_else(|| {
                    error::illegalStateOf(format!("库里没有这个版本: {versionId}"))
                })?;
            saveFolderStructure(conn, versionId, folder.as_ref())?;
            saveFiles(conn, versionId, &files)?;
            conn.execute(
                "DELETE FROM version_chunk_refs WHERE version_id = ?1",
                params![versionId],
            )
            .map_err(|e| mapSqliteError("清理旧表1失败", e))?;
            let mut refs: HashSet<String> = HashSet::new();
            for entry in &files {
                refs.extend(entry.getChunkHashList().iter().cloned());
            }
            let mut refStmt = conn
                .prepare(
                    "INSERT OR IGNORE INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
                )
                .map_err(|e| mapSqliteError("准备表1写入失败", e))?;
            for chunkHash in &refs {
                refStmt
                    .execute(params![versionId, chunkHash])
                    .map_err(|e| mapSqliteError("写表1失败", e))?;
            }
            let mut identityStmt = conn
                .prepare(
                    "INSERT OR IGNORE INTO chunk_identities (chunk_hash, repo_id, intnl_file_id) VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| mapSqliteError("准备表2写入失败", e))?;
            for entry in &files {
                let identity = entry.getIntnlFileId().unwrap_or(entry.getFileId());
                for chunkHash in entry.getChunkHashList() {
                    identityStmt
                        .execute(params![chunkHash, repoId, identity])
                        .map_err(|e| mapSqliteError("写表2失败", e))?;
                }
            }
            log::debug!(
                "sqliteMapper finishGenerateVersion: repoId={repoId}, versionId={versionId}, files={}, refs={}",
                files.len(),
                refs.len()
            );
            Ok(())
        })
    }

    fn removeVersion(&mut self, versionId: i64) -> result<i64> {
        self.store.withAtomicConnection(|conn| {
            let repoId: i64 = conn
                .query_row(
                    "SELECT repo_id FROM versions WHERE version_id = ?1",
                    params![versionId],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| mapSqliteError("查询待删除 version 失败", e))?
                .ok_or_else(|| error::illegalStateOf(format!("库里没有这个版本: {versionId}")))?;
            conn.execute(
                "DELETE FROM versions WHERE version_id = ?1",
                params![versionId],
            )
            .map_err(|e| mapSqliteError("删除 version 失败", e))?;
            conn.execute(
                "DELETE FROM version_chunk_refs WHERE version_id = ?1",
                params![versionId],
            )
            .map_err(|e| mapSqliteError("删除版本表1失败", e))?;
            conn.execute(
                "DELETE FROM repo_version_refs WHERE version_id = ?1",
                params![versionId],
            )
            .map_err(|e| mapSqliteError("删除 repo 版本引用失败", e))?;
            log::debug!("sqliteMapper removeVersion: repoId={repoId}, versionId={versionId}");
            Ok(repoId)
        })
    }

    fn removeRepo(&mut self, repoId: i64) -> result<()> {
        self.store.withAtomicConnection(|conn| {
            conn.execute("DELETE FROM versions WHERE repo_id = ?1", params![repoId])
                .map_err(|e| mapSqliteError("删除 repo 的 version 失败", e))?;
            conn.execute(
                "DELETE FROM version_chunk_refs WHERE version_id NOT IN (SELECT version_id FROM versions)",
                [],
            )
            .map_err(|e| mapSqliteError("清理无主表1失败", e))?;
            conn.execute(
                "DELETE FROM chunk_identities WHERE chunk_hash NOT IN (SELECT DISTINCT chunk_hash FROM file_chunks)",
                [],
            )
            .map_err(|e| mapSqliteError("清理无引用表2失败", e))?;
            conn.execute(
                "DELETE FROM repo_version_refs WHERE repo_id = ?1",
                params![repoId],
            )
            .map_err(|e| mapSqliteError("删除 repo 版本引用失败", e))?;
            conn.execute("DELETE FROM repos WHERE repo_id = ?1", params![repoId])
                .map_err(|e| mapSqliteError("删除 repo 失败", e))?;
            log::debug!("sqliteMapper removeRepo: repoId={repoId}");
            Ok(())
        })
    }

    fn saveForCleanHeadLessChunk(&mut self, repo: &mut repo) -> result<()> {
        let waiting: Vec<String> = repo.getChunksWaitingDlt().iter().cloned().collect();
        log::debug!(
            "sqliteMapper saveForCleanHeadLessChunk: repoId={}, table2Rows={}",
            repo.getRepoId(),
            waiting.len()
        );
        self.store.withAtomicConnection(|conn| {
            let mut stmt = conn
                .prepare("DELETE FROM chunk_identities WHERE chunk_hash = ?1")
                .map_err(|e| mapSqliteError("准备清理表2语句失败", e))?;
            for chunkHash in &waiting {
                stmt.execute(params![chunkHash])
                    .map_err(|e| mapSqliteError("清理表2失败", e))?;
            }
            Ok(())
        })
    }

    fn beginTransaction(&mut self) -> result<()> {
        self.store.beginTransaction()?;
        log::debug!("sqliteMapper beginTransaction");
        Ok(())
    }

    fn commitTransaction(&mut self) -> result<()> {
        self.store.commitTransaction()?;
        log::debug!("sqliteMapper commitTransaction");
        Ok(())
    }

    fn rollbackTransaction(&mut self) -> result<()> {
        self.store.rollbackTransaction()?;
        log::debug!("sqliteMapper rollbackTransaction");
        Ok(())
    }

    fn getRepoForMaintainPath(&mut self, repoId: i64) -> result<repo> {
        self.store.withConnection(|conn| {
            let header = queryRepoHeader(conn, repoId)?.ok_or_else(|| {
                error::illegalStateOf(format!("库里没有这个 repo: {repoId}"))
                    .withCode(errorCode::repoNotFound)
            })?;
            let targetPath = codec::decodeOptionalPath(header.targetPath.clone());
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let status = codec::decodePathStatus(&header.pathStatus)?;
            Ok(repoFactory::newRepo(
                repoId,
                targetPath,
                generateTime,
                Vec::new(),
                status,
            ))
        })
    }

    fn getRepoForMaintainPathStatus(&mut self, repoId: i64) -> result<repo> {
        self.store.withConnection(|conn| {
            let header = queryRepoHeader(conn, repoId)?.ok_or_else(|| {
                error::illegalStateOf(format!("库里没有这个 repo: {repoId}"))
                    .withCode(errorCode::repoNotFound)
            })?;
            let targetPath = codec::decodeOptionalPath(header.targetPath.clone());
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let status = codec::decodePathStatus(&header.pathStatus)?;
            Ok(repoFactory::newRepo(
                repoId,
                targetPath,
                generateTime,
                Vec::new(),
                status,
            ))
        })
    }

    fn saveForMaintPthSts(&mut self, repo: &repo) -> result<()> {
        log::debug!(
            "sqliteMapper saveForMaintPthSts: repoId={}, pathStatus={:?}",
            repo.getRepoId(),
            repo.getPathStatus()
        );
        self.store.withAtomicConnection(|conn| {
            conn.execute(
                "UPDATE repos SET path_status = ?1 WHERE repo_id = ?2",
                params![
                    codec::encodePathStatus(repo.getPathStatus()),
                    repo.getRepoId()
                ],
            )
            .map_err(|e| mapSqliteError("更新 pathStatus 失败", e))?;
            Ok(())
        })
    }
}

impl queryMapper for sqliteMapper {
    fn listRepos(&self) -> result<Vec<repo>> {
        self.store.withConnection(|conn| {
            let headers = queryAllRepoHeaders(conn)?;
            let mut repos = Vec::with_capacity(headers.len());
            for header in headers {
                repos.push(buildRepoFromHeader(conn, &header)?);
            }
            Ok(repos)
        })
    }

    fn getRepo(&self, repoId: i64) -> result<Option<repo>> {
        self.store
            .withConnection(|conn| match queryRepoHeader(conn, repoId)? {
                Some(header) => Ok(Some(buildRepoFromHeader(conn, &header)?)),
                None => Ok(None),
            })
    }

    fn listVersionIds(&self, repoId: i64) -> result<Vec<i64>> {
        self.store
            .withConnection(|conn| loadVersionIds(conn, repoId))
    }

    fn getVersionIdentity(&self, versionId: i64) -> result<Option<version>> {
        self.store.withConnection(|conn| {
            let Some(header) = queryVersionHeader(conn, versionId)? else {
                return Ok(None);
            };
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let targetPath = PathBuf::from(header.targetPath);
            Ok(Some(versionFactory::newVersion(
                header.repoId,
                header.versionId,
                generateTime,
                targetPath,
            )))
        })
    }

    fn getVersionMetaInfo(&self, versionId: i64) -> result<Option<version>> {
        self.store.withConnection(|conn| {
            let Some(header) = queryVersionHeader(conn, versionId)? else {
                return Ok(None);
            };
            let folder = loadFolderStructure(conn, versionId)?;
            let files = buildFiles(conn, versionId, header.repoId, false)?;
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let targetPath = PathBuf::from(header.targetPath);
            Ok(Some(versionFactory::newVersionLoaded(
                header.repoId,
                header.versionId,
                generateTime,
                targetPath,
                folder,
                files,
                loadScope::metaInfo,
            )))
        })
    }

    fn requireFromSameRepo(&self, versionId1: i64, versionId2: i64) -> result<()> {
        self.store.withConnection(|conn| {
            let header1 = queryVersionHeader(conn, versionId1)?
                .ok_or_else(|| error::illegalStateOf(format!("库里没有这个版本: {versionId1}")))?;
            let header2 = queryVersionHeader(conn, versionId2)?
                .ok_or_else(|| error::illegalStateOf(format!("库里没有这个版本: {versionId2}")))?;
            if header1.repoId != header2.repoId {
                return Err(error::illegalArgumentOf(format!(
                    "不同仓 : {versionId1} / {versionId2}"
                )));
            }
            Ok(())
        })
    }

    fn getVersionVoForDiff(&self, versionId: i64) -> result<versionVO> {
        self.store.withConnection(|conn| {
            let header = queryVersionHeader(conn, versionId)?
                .ok_or_else(|| error::illegalStateOf(format!("库里没有这个版本: {versionId}")))?;
            let files = buildFileVOs(conn, versionId)?;
            let folder = loadFolderStructure(conn, versionId)?;
            let folderVO = folder.as_ref().map(folderNodeVoOf);
            let generateTime = codec::decodeInstant(&header.generateTime)?;
            let targetPath = PathBuf::from(header.targetPath);
            Ok(versionVO::new(
                header.repoId,
                header.versionId,
                generateTime,
                targetPath,
                files,
                folderVO,
            ))
        })
    }

    fn getRepoIdForVersion(&self, versionId: i64) -> result<i64> {
        self.store.withConnection(|conn| {
            let header = queryVersionHeader(conn, versionId)?
                .ok_or_else(|| error::illegalStateOf(format!("库里没有这个版本: {versionId}")))?;
            Ok(header.repoId)
        })
    }

    fn listReferencedChunkHashes(
        &self,
        repoId: i64,
        versionId: Option<i64>,
    ) -> result<HashSet<String>> {
        self.store.withConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT DISTINCT fc.chunk_hash FROM file_chunks fc JOIN versions v ON v.version_id = fc.version_id WHERE v.repo_id = ?1 AND (?2 IS NULL OR v.version_id = ?2)")
                .map_err(|e| mapSqliteError("准备引用块哈希查询失败", e))?;
            let rows = stmt
                .query_map(params![repoId, versionId], |row| row.get::<_, String>(0))
                .map_err(|e| mapSqliteError("查询引用块哈希失败", e))?;
            let mut out = HashSet::new();
            for row in rows {
                out.insert(row.map_err(|e| mapSqliteError("读取引用块哈希行失败", e))?);
            }
            Ok(out)
        })
    }

    fn listLedgerChunkHashes(&self, repoId: i64) -> result<HashSet<String>> {
        self.store.withConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT DISTINCT vcr.chunk_hash FROM version_chunk_refs vcr JOIN versions v ON v.version_id = vcr.version_id WHERE v.repo_id = ?1")
                .map_err(|e| mapSqliteError("准备清理账本块哈希查询失败", e))?;
            let rows = stmt
                .query_map(params![repoId], |row| row.get::<_, String>(0))
                .map_err(|e| mapSqliteError("查询清理账本块哈希失败", e))?;
            let mut out = HashSet::new();
            for row in rows {
                out.insert(row.map_err(|e| mapSqliteError("读取清理账本块哈希行失败", e))?);
            }
            Ok(out)
        })
    }

    fn listChunkUsages(&self, repoId: i64, chunkHashes: &[String]) -> result<Vec<chunkUsageVO>> {
        if chunkHashes.is_empty() {
            return Ok(Vec::new());
        }
        self.store.withConnection(|conn| {
            let mut out = Vec::new();
            for batch in chunkHashes.chunks(512) {
                let placeholders = vec!["?"; batch.len()].join(", ");
                let sql = format!("SELECT DISTINCT fc.chunk_hash, fc.version_id, vf.relative_path FROM file_chunks fc JOIN version_files vf ON vf.version_id = fc.version_id AND vf.file_index = fc.file_index JOIN versions v ON v.version_id = fc.version_id WHERE v.repo_id = ? AND fc.chunk_hash IN ({placeholders})");
                let mut values: Vec<Value> = Vec::with_capacity(batch.len() + 1);
                values.push(repoId.into());
                for hash in batch {
                    values.push(hash.clone().into());
                }
                let mut stmt = conn
                    .prepare(&sql)
                    .map_err(|e| mapSqliteError("准备块引用位置查询失败", e))?;
                let rows = stmt
                    .query_map(params_from_iter(values), |row| {
                        Ok(chunkUsageVO {
                            chunkHash: row.get(0)?,
                            versionId: row.get(1)?,
                            relativePath: PathBuf::from(row.get::<_, String>(2)?),
                        })
                    })
                    .map_err(|e| mapSqliteError("查询块引用位置失败", e))?;
                for row in rows {
                    out.push(row.map_err(|e| mapSqliteError("读取块引用位置行失败", e))?);
                }
            }
            out.sort_by(|a, b| {
                (&a.chunkHash, a.versionId, &a.relativePath)
                    .cmp(&(&b.chunkHash, b.versionId, &b.relativePath))
            });
            out.dedup();
            Ok(out)
        })
    }

    fn countReferencedChunksByVersion(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<i64, i64>> {
        if versionIds.is_empty() {
            return Ok(HashMap::new());
        }
        self.store.withConnection(|conn| {
            let mut out = HashMap::new();
            for batch in versionIds.chunks(512) {
                let placeholders = vec!["?"; batch.len()].join(", ");
                let sql = format!("SELECT fc.version_id, COUNT(DISTINCT fc.chunk_hash) FROM file_chunks fc JOIN versions v ON v.version_id = fc.version_id WHERE v.repo_id = ? AND fc.version_id IN ({placeholders}) GROUP BY fc.version_id");
                let mut values: Vec<Value> = Vec::with_capacity(batch.len() + 1);
                values.push(repoId.into());
                for versionId in batch {
                    values.push((*versionId).into());
                }
                let mut stmt = conn
                    .prepare(&sql)
                    .map_err(|e| mapSqliteError("准备版本引用块统计查询失败", e))?;
                let rows = stmt
                    .query_map(params_from_iter(values), |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
                    })
                    .map_err(|e| mapSqliteError("查询版本引用块统计失败", e))?;
                for row in rows {
                    let (versionId, count) =
                        row.map_err(|e| mapSqliteError("读取版本引用块统计行失败", e))?;
                    out.insert(versionId, count);
                }
            }
            Ok(out)
        })
    }

    fn countReferencedChunksByFile(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<(i64, PathBuf), i64>> {
        if versionIds.is_empty() {
            return Ok(HashMap::new());
        }
        self.store.withConnection(|conn| {
            let mut out = HashMap::new();
            for batch in versionIds.chunks(512) {
                let placeholders = vec!["?"; batch.len()].join(", ");
                let sql = format!("SELECT fc.version_id, vf.relative_path, COUNT(DISTINCT fc.chunk_hash) FROM file_chunks fc JOIN version_files vf ON vf.version_id = fc.version_id AND vf.file_index = fc.file_index JOIN versions v ON v.version_id = fc.version_id WHERE v.repo_id = ? AND fc.version_id IN ({placeholders}) GROUP BY fc.version_id, vf.relative_path");
                let mut values: Vec<Value> = Vec::with_capacity(batch.len() + 1);
                values.push(repoId.into());
                for versionId in batch {
                    values.push((*versionId).into());
                }
                let mut stmt = conn
                    .prepare(&sql)
                    .map_err(|e| mapSqliteError("准备文件引用块统计查询失败", e))?;
                let rows = stmt
                    .query_map(params_from_iter(values), |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            PathBuf::from(row.get::<_, String>(1)?),
                            row.get::<_, i64>(2)?,
                        ))
                    })
                    .map_err(|e| mapSqliteError("查询文件引用块统计失败", e))?;
                for row in rows {
                    let (versionId, relativePath, count) =
                        row.map_err(|e| mapSqliteError("读取文件引用块统计行失败", e))?;
                    out.insert((versionId, relativePath), count);
                }
            }
            Ok(out)
        })
    }
}
