use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::types::Value;
use rusqlite::Connection;

use crate::error::{error, result};
use crate::module::Core::applicationService::commandService::{self, commandPorts};
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::domain::mapper::{chunkManager, queryMapper};
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::Infru::hash::chunkHashes;
use crate::module::Core::Infru::mapper::{sqliteChunkManager, sqliteMapper, sqliteRuntime};
use crate::module::Core::Infru::system::appPaths::appPaths;

use super::verifyEngineModule::{
    assembleIssues, chunkBadObservation, collectDamagedVersionIds, diffMissing, findOrphanHashes,
    findUnprotectedHashes,
};
use super::verifyReportModule::{chunkIssueKind, chunkUsageVO};
use super::{formatRepoVerify, formatVersionVerify, verifyRepo, verifyVersion, versionVO};

struct verifyFixture {
    root: PathBuf,
    paths: appPaths,
    runtime: sqliteRuntime,
    target: PathBuf,
    repoId: i64,
}

impl Drop for verifyFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl verifyFixture {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|v| v.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "lsla-verify-{prefix}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let paths = appPaths::resolveWith(|key| match key {
            "LSLA_DATA_DIR" => Some(root.join("data").display().to_string()),
            "LSLA_CONFIG_DIR" => Some(root.join("config").display().to_string()),
            "LSLA_STATE_DIR" => Some(root.join("state").display().to_string()),
            "LSLA_CACHE_DIR" => Some(root.join("cache").display().to_string()),
            _ => None,
        })
        .unwrap();
        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        let runtime = sqliteRuntime::open(&paths).unwrap();
        let mut layer = commandPorts::new(
            runtime.mapper.clone(),
            runtime.mapper.clone(),
            runtime.chunkManager.clone(),
            repoLockManager::new(),
            paths.tempChunkRoot.clone(),
        );
        let repo = commandService::generateRepo(&mut layer, &target).unwrap();
        Self {
            root,
            paths,
            runtime,
            target,
            repoId: repo.getRepoId(),
        }
    }

    fn backUp(&self) -> i64 {
        let mut layer = commandPorts::new(
            self.runtime.mapper.clone(),
            self.runtime.mapper.clone(),
            self.runtime.chunkManager.clone(),
            repoLockManager::new(),
            self.paths.tempChunkRoot.clone(),
        );
        commandService::backUpRepo(&mut layer, self.repoId).unwrap()
    }

    fn openDb(&self) -> Connection {
        Connection::open(&self.paths.dbPath).unwrap()
    }

    fn generateRepoAt(&self, target: &Path) -> i64 {
        fs::create_dir_all(target).unwrap();
        let mut layer = commandPorts::new(
            self.runtime.mapper.clone(),
            self.runtime.mapper.clone(),
            self.runtime.chunkManager.clone(),
            repoLockManager::new(),
            self.paths.tempChunkRoot.clone(),
        );
        commandService::generateRepo(&mut layer, target)
            .unwrap()
            .getRepoId()
    }

    fn backUpAt(&self, repoId: i64, target: &Path) -> i64 {
        let mut layer = commandPorts::new(
            self.runtime.mapper.clone(),
            self.runtime.mapper.clone(),
            self.runtime.chunkManager.clone(),
            repoLockManager::new(),
            self.paths.tempChunkRoot.clone(),
        );
        commandService::backUpRepo(&mut layer, repoId).unwrap()
    }

    fn snapshot(&self) -> Vec<(String, Vec<String>)> {
        let conn = self.openDb();
        let mut out = Vec::new();
        for table in [
            "repos",
            "repo_version_refs",
            "versions",
            "version_files",
            "file_chunks",
            "folder_nodes",
            "version_chunk_refs",
            "chunk_identities",
            "chunks",
        ] {
            let mut stmt = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let columns = stmt.column_count();
            let mut rows: Vec<String> = stmt
                .query_map([], |row| {
                    let values: Vec<Value> = (0..columns)
                        .map(|i| row.get(i))
                        .collect::<rusqlite::Result<_>>()?;
                    Ok(format!("{values:?}"))
                })
                .unwrap()
                .map(|row| row.unwrap())
                .collect();
            rows.sort();
            out.push((table.to_string(), rows));
        }
        let userVersion: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        let applicationId: i64 = conn
            .query_row("PRAGMA application_id", [], |row| row.get(0))
            .unwrap();
        out.push((
            "pragmas".to_string(),
            vec![format!("{userVersion}:{applicationId}")],
        ));
        out
    }
}

struct unreadableChunkManager {
    inner: sqliteChunkManager,
    failHashes: HashSet<String>,
    failMessage: String,
    readCalls: Mutex<Vec<String>>,
}

impl unreadableChunkManager {
    fn new(inner: &sqliteChunkManager, failHashes: &[String], failMessage: &str) -> Self {
        Self {
            inner: inner.clone(),
            failHashes: failHashes.iter().cloned().collect(),
            failMessage: failMessage.to_string(),
            readCalls: Mutex::new(Vec::new()),
        }
    }

    fn reads(&self) -> Vec<String> {
        let mut calls = self.readCalls.lock().unwrap().clone();
        calls.sort();
        calls
    }
}

impl chunkManager for unreadableChunkManager {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        self.readCalls.lock().unwrap().push(chunkHash.to_string());
        if self.failHashes.contains(chunkHash) {
            return Err(error::dbOf(self.failMessage.clone()));
        }
        self.inner.readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        self.inner.insertChunk(repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(
        &self,
        repo: &crate::module::Core::domain::repository::repo::repo,
    ) -> result<()> {
        self.inner.saveForCleanHeadLessChunk(repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        self.inner.removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        self.inner.bytesOfRepo(repoId)
    }
}

struct countingQueryMapper {
    inner: sqliteMapper,
    versionCalls: AtomicUsize,
    fileCalls: AtomicUsize,
}

impl countingQueryMapper {
    fn new(inner: &sqliteMapper) -> Self {
        Self {
            inner: inner.clone(),
            versionCalls: AtomicUsize::new(0),
            fileCalls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> (usize, usize) {
        (
            self.versionCalls.load(Ordering::SeqCst),
            self.fileCalls.load(Ordering::SeqCst),
        )
    }
}

impl queryMapper for countingQueryMapper {
    fn listRepos(&self) -> result<Vec<repo>> {
        self.inner.listRepos()
    }
    fn getRepo(&self, repoId: i64) -> result<Option<repo>> {
        self.inner.getRepo(repoId)
    }
    fn listVersionIds(&self, repoId: i64) -> result<Vec<i64>> {
        self.inner.listVersionIds(repoId)
    }
    fn getVersionIdentity(&self, versionId: i64) -> result<Option<version>> {
        self.inner.getVersionIdentity(versionId)
    }
    fn getVersionMetaInfo(&self, versionId: i64) -> result<Option<version>> {
        self.inner.getVersionMetaInfo(versionId)
    }
    fn requireFromSameRepo(&self, versionId1: i64, versionId2: i64) -> result<()> {
        self.inner.requireFromSameRepo(versionId1, versionId2)
    }
    fn getVersionVoForDiff(&self, versionId: i64) -> result<versionVO> {
        self.inner.getVersionVoForDiff(versionId)
    }
    fn getRepoIdForVersion(&self, versionId: i64) -> result<i64> {
        self.inner.getRepoIdForVersion(versionId)
    }
    fn listReferencedChunkHashes(
        &self,
        repoId: i64,
        versionId: Option<i64>,
    ) -> result<HashSet<String>> {
        self.inner.listReferencedChunkHashes(repoId, versionId)
    }
    fn listLedgerChunkHashes(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listLedgerChunkHashes(repoId)
    }
    fn listChunkUsages(&self, repoId: i64, chunkHashes: &[String]) -> result<Vec<chunkUsageVO>> {
        self.inner.listChunkUsages(repoId, chunkHashes)
    }
    fn countReferencedChunksByVersion(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<i64, i64>> {
        self.versionCalls.fetch_add(1, Ordering::SeqCst);
        self.inner
            .countReferencedChunksByVersion(repoId, versionIds)
    }
    fn countReferencedChunksByFile(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<(i64, PathBuf), i64>> {
        self.fileCalls.fetch_add(1, Ordering::SeqCst);
        self.inner.countReferencedChunksByFile(repoId, versionIds)
    }
}

fn hashOf(content: &[u8]) -> String {
    chunkHashes::sha256(content)
}

fn assertCleanOutput(lines: &[String]) {
    for line in lines {
        assert!(!line.contains("[]"), "输出含空数组: {line}");
        assert!(
            !line.contains("检验通过") && !line.contains("检验失败"),
            "输出含旧中文摘要: {line}"
        );
        assert!(
            !line.contains("孤儿块") && !line.contains("风险块"),
            "输出含风险段: {line}"
        );
        assert!(!line.contains("chunk="), "输出含 chunk 哈希: {line}");
        for kind in ["[missing]", "[hashMismatch]", "[unreadable]"] {
            assert!(!line.contains(kind), "输出含受损等级 {kind}: {line}");
        }
        let bytes = line.as_bytes();
        if bytes.len() >= 64 {
            for start in 0..=bytes.len() - 64 {
                assert!(
                    !bytes[start..start + 64]
                        .iter()
                        .all(|b| b.is_ascii_hexdigit()),
                    "输出含 64 位 chunk 哈希: {line}"
                );
            }
        }
    }
}

fn buildSharedVersions(f: &verifyFixture) -> (i64, i64, i64, i64, String) {
    let shared = b"shared content";
    let sharedHash = hashOf(shared);
    fs::write(f.target.join("shared.txt"), shared).unwrap();
    fs::write(f.target.join("only_v1.txt"), b"only in v1").unwrap();
    let v1 = f.backUp();

    fs::remove_file(f.target.join("only_v1.txt")).unwrap();
    fs::write(f.target.join("only_v2.txt"), b"only in v2").unwrap();
    let v2 = f.backUp();

    fs::remove_file(f.target.join("shared.txt")).unwrap();
    fs::remove_file(f.target.join("only_v2.txt")).unwrap();
    fs::write(f.target.join("independent.txt"), b"independent content").unwrap();
    let v3 = f.backUp();

    fs::remove_file(f.target.join("independent.txt")).unwrap();
    let v4 = f.backUp();
    (v1, v2, v3, v4, sharedHash)
}

#[test]
fn 健康仓库与版本含共享块和空目录版本且展示函数正常() {
    let fixture = verifyFixture::new("healthy");
    let (v1, v2, v3, v4, _) = buildSharedVersions(&fixture);
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    let r1 = verifyVersion(mapper, chunks, v1).unwrap();
    assert_eq!(r1.repoId, fixture.repoId);
    assert!(r1.healthy);
    assert!(r1.issues.is_empty());
    assert_eq!(r1.referencedChunkCount, 2);

    let r2 = verifyVersion(mapper, chunks, v2).unwrap();
    assert!(r2.healthy);
    assert_eq!(r2.referencedChunkCount, 2);

    let r3 = verifyVersion(mapper, chunks, v3).unwrap();
    assert!(r3.healthy);
    assert_eq!(r3.referencedChunkCount, 1);

    let r4 = verifyVersion(mapper, chunks, v4).unwrap();
    assert!(r4.healthy);
    assert_eq!(r4.referencedChunkCount, 0);
    assert!(r4.issues.is_empty());

    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(repoReport.healthy);
    assert!(repoReport.issues.is_empty());
    assert!(repoReport.damagedVersions.is_empty());
    assert!(repoReport.orphanChunks.is_empty());
    assert!(repoReport.unprotectedChunks.is_empty());
    assert_eq!(repoReport.checkedVersionCount, 4);
    assert_eq!(repoReport.referencedChunkCount, 4);
    assert_eq!(repoReport.storedChunkCount, 4);

    let versionLines = formatVersionVerify(&r1);
    assert_eq!(
        versionLines,
        vec![
            "{",
            &format!("  versionId: {v1}  repoId: {}  checked", fixture.repoId),
            "  status: healthy",
            "  versionChunks: 2  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanOutput(&versionLines);

    let repoLines = formatRepoVerify(&repoReport);
    assert_eq!(
        repoLines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 4  damagedVersions: 0",
            "  repoChunks: 4  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanOutput(&repoLines);
}

#[test]
fn 篡改共享块产生hashMismatch且影响所有引用版本() {
    let fixture = verifyFixture::new("tamper");
    let (v1, v2, v3, v4, sharedHash) = buildSharedVersions(&fixture);
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    let conn = fixture.openDb();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
        rusqlite::params![b"tampered content".as_slice(), fixture.repoId, sharedHash],
    )
    .unwrap();
    drop(conn);

    let issueOf = |versionId: i64| {
        let report = verifyVersion(mapper, chunks, versionId).unwrap();
        assert!(!report.healthy);
        assert_eq!(report.issues.len(), 1);
        let issue = &report.issues[0];
        assert_eq!(issue.chunkHash, sharedHash);
        assert_eq!(issue.kind, chunkIssueKind::hashMismatch);
        assert_eq!(issue.detail, None);
        issue.affected.clone()
    };
    assert_eq!(
        issueOf(v1),
        vec![chunkUsageVO {
            versionId: v1,
            relativePath: PathBuf::from("shared.txt"),
            chunkHash: sharedHash.clone(),
        }]
    );
    assert_eq!(
        issueOf(v2),
        vec![chunkUsageVO {
            versionId: v2,
            relativePath: PathBuf::from("shared.txt"),
            chunkHash: sharedHash.clone(),
        }]
    );
    assert!(verifyVersion(mapper, chunks, v3).unwrap().healthy);
    assert!(verifyVersion(mapper, chunks, v4).unwrap().healthy);

    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(!repoReport.healthy);
    assert_eq!(repoReport.damagedVersions, vec![v1, v2]);
    assert_eq!(repoReport.issues.len(), 1);
    assert_eq!(repoReport.issues[0].kind, chunkIssueKind::hashMismatch);
    assert_eq!(
        repoReport.issues[0].affected,
        vec![
            chunkUsageVO {
                versionId: v1,
                relativePath: PathBuf::from("shared.txt"),
                chunkHash: sharedHash.clone(),
            },
            chunkUsageVO {
                versionId: v2,
                relativePath: PathBuf::from("shared.txt"),
                chunkHash: sharedHash.clone(),
            },
        ]
    );
    assert_eq!(
        formatRepoVerify(&repoReport),
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: damaged",
            "  versions: 4  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 1",
            "  versions: {",
            &format!("    versionId: {v1}  versionChunks: 2  damagedChunks: 1"),
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            &format!("    versionId: {v2}  versionChunks: 2  damagedChunks: 1"),
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&formatRepoVerify(&repoReport));
    assert_eq!(
        formatVersionVerify(&verifyVersion(mapper, chunks, v1).unwrap()),
        vec![
            "{",
            &format!("  versionId: {v1}  repoId: {}  checked", fixture.repoId),
            "  status: damaged",
            "  versionChunks: 2  damagedChunks: 1",
            "  files: {",
            "    file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
}

#[test]
fn 缺失块与孤儿块分离且孤儿块不影响健康() {
    let fixture = verifyFixture::new("missing-orphan");
    let (v1, v2, _, _, sharedHash) = buildSharedVersions(&fixture);
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![fixture.repoId, sharedHash],
    )
    .unwrap();
    drop(conn);

    let missingReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(!missingReport.healthy);
    assert_eq!(missingReport.damagedVersions, vec![v1, v2]);
    assert_eq!(missingReport.issues.len(), 1);
    assert_eq!(missingReport.issues[0].kind, chunkIssueKind::missing);
    assert_eq!(missingReport.issues[0].chunkHash, sharedHash);
    assert_eq!(missingReport.issues[0].affected.len(), 2);
    let verReport = verifyVersion(mapper, chunks, v1).unwrap();
    assert!(!verReport.healthy);
    assert_eq!(verReport.issues[0].kind, chunkIssueKind::missing);

    let orphanContent = b"orphan chunk content";
    let orphanHash = hashOf(orphanContent);
    let conn = fixture.openDb();
    conn.execute(
        "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            fixture.repoId,
            orphanHash,
            orphanContent.as_slice(),
            orphanContent.len() as i64
        ],
    )
    .unwrap();
    drop(conn);

    let combined = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(!combined.healthy);
    assert_eq!(combined.issues.len(), 1);
    assert_eq!(combined.issues[0].chunkHash, sharedHash);
    assert_eq!(combined.orphanChunks, vec![orphanHash.clone()]);
    assert_eq!(combined.storedChunkCount, 4);
    assert_eq!(combined.referencedChunkCount, 4);
    let combinedLines = formatRepoVerify(&combined);
    assert!(!combinedLines.iter().any(|l| l.contains(&orphanHash)));
    assertCleanOutput(&combinedLines);

    let conn = fixture.openDb();
    conn.execute(
        "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            fixture.repoId,
            sharedHash,
            b"shared content".as_slice(),
            14_i64
        ],
    )
    .unwrap();
    drop(conn);

    let orphanOnly = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(orphanOnly.healthy);
    assert!(orphanOnly.issues.is_empty());
    assert!(orphanOnly.damagedVersions.is_empty());
    assert_eq!(orphanOnly.orphanChunks, vec![orphanHash.clone()]);
    let orphanLines = formatRepoVerify(&orphanOnly);
    assert_eq!(
        orphanLines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 4  damagedVersions: 0",
            "  repoChunks: 4  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanOutput(&orphanLines);
}

#[test]
fn 清理账本不一致时未保护块单独报告且不影响健康() {
    let fixture = verifyFixture::new("ledger");
    let (v1, v2, _, _, sharedHash) = buildSharedVersions(&fixture);
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM version_chunk_refs WHERE version_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![v1, sharedHash],
    )
    .unwrap();
    drop(conn);
    let stillProtected = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(stillProtected.healthy);
    assert!(stillProtected.unprotectedChunks.is_empty());
    assert!(stillProtected.orphanChunks.is_empty());

    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM version_chunk_refs WHERE version_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![v2, sharedHash],
    )
    .unwrap();
    drop(conn);
    let unprotected = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(unprotected.healthy);
    assert!(unprotected.issues.is_empty());
    assert!(unprotected.damagedVersions.is_empty());
    assert!(unprotected.orphanChunks.is_empty());
    assert_eq!(unprotected.unprotectedChunks, vec![sharedHash.clone()]);
    let lines = formatRepoVerify(&unprotected);
    assert!(!lines.iter().any(|l| l.contains(&sharedHash)));
    assertCleanOutput(&lines);
}

#[test]
fn 不存在id返回illegalArgument且verifyEngine纯函数行为正确() {
    let fixture = verifyFixture::new("invalid-ids");
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    match verifyRepo(mapper, chunks, 999_999) {
        Err(error::illegalArgument(message)) => assert!(message.contains("没有这个仓库")),
        other => panic!("期望 illegalArgument，实际 {other:?}"),
    }
    match verifyVersion(mapper, chunks, 999_999) {
        Err(error::illegalArgument(message)) => assert!(message.contains("没有这个版本")),
        other => panic!("期望 illegalArgument，实际 {other:?}"),
    }

    let referenced: HashSet<String> = ["c", "a", "b"].into_iter().map(String::from).collect();
    let stored: HashSet<String> = ["a", "orphan"].into_iter().map(String::from).collect();
    let ledger: HashSet<String> = ["a", "c"].into_iter().map(String::from).collect();
    assert_eq!(
        diffMissing(&referenced, &stored),
        HashSet::from(["b".to_string(), "c".to_string()])
    );
    assert_eq!(findOrphanHashes(&stored, &referenced), vec!["orphan"]);
    assert_eq!(findUnprotectedHashes(&referenced, &ledger), vec!["b"]);

    let bad = vec![
        chunkBadObservation {
            chunkHash: "b".to_string(),
            kind: chunkIssueKind::missing,
            detail: None,
        },
        chunkBadObservation {
            chunkHash: "a".to_string(),
            kind: chunkIssueKind::hashMismatch,
            detail: None,
        },
    ];
    let usage = |hash: &str, versionId: i64, path: &str| chunkUsageVO {
        versionId,
        relativePath: PathBuf::from(path),
        chunkHash: hash.to_string(),
    };
    let usages = vec![
        usage("b", 3, "z.txt"),
        usage("b", 1, "b.txt"),
        usage("b", 3, "z.txt"),
        usage("b", 1, "a.txt"),
        usage("a", 2, "shared.txt"),
    ];
    let issues = assembleIssues(bad, usages);
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].chunkHash, "a");
    assert_eq!(issues[0].kind, chunkIssueKind::hashMismatch);
    assert_eq!(issues[0].affected, vec![usage("a", 2, "shared.txt")]);
    assert_eq!(issues[1].chunkHash, "b");
    assert_eq!(issues[1].kind, chunkIssueKind::missing);
    assert_eq!(
        issues[1].affected,
        vec![
            usage("b", 1, "a.txt"),
            usage("b", 1, "b.txt"),
            usage("b", 3, "z.txt"),
        ]
    );
    assert_eq!(collectDamagedVersionIds(&issues), vec![1, 2, 3]);
}

fn usage(versionId: i64, path: &str, hash: &str) -> chunkUsageVO {
    chunkUsageVO {
        versionId,
        relativePath: PathBuf::from(path),
        chunkHash: hash.to_string(),
    }
}

fn insertOrphanChunk(conn: &Connection, repoId: i64, content: &[u8]) -> String {
    let hash = hashOf(content);
    conn.execute(
        "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![repoId, hash, content, content.len() as i64],
    )
    .unwrap();
    hash
}

#[test]
fn 块读取失败时归入unreadable并带错误详情且格式化显示受影响位置() {
    let fixture = verifyFixture::new("unreadable");
    let (v1, v2, v3, v4, sharedHash) = buildSharedVersions(&fixture);
    let mapper = &fixture.runtime.mapper;
    let message = "注入的块读取失败";
    let wrapper = unreadableChunkManager::new(
        &fixture.runtime.chunkManager,
        &[sharedHash.clone()],
        message,
    );

    let repoReport = verifyRepo(mapper, &wrapper, fixture.repoId).unwrap();
    assert!(!repoReport.healthy);
    assert_eq!(repoReport.checkedVersionCount, 4);
    assert_eq!(repoReport.referencedChunkCount, 4);
    assert_eq!(repoReport.storedChunkCount, 4);
    assert_eq!(repoReport.damagedVersions, vec![v1, v2]);
    assert!(repoReport.orphanChunks.is_empty());
    assert!(repoReport.unprotectedChunks.is_empty());
    assert_eq!(repoReport.issues.len(), 1);
    let issue = &repoReport.issues[0];
    assert_eq!(issue.chunkHash, sharedHash);
    assert_eq!(issue.kind, chunkIssueKind::unreadable);
    assert_eq!(issue.detail.as_deref(), Some(message));
    assert_eq!(
        issue.affected,
        vec![
            usage(v1, "shared.txt", &sharedHash),
            usage(v2, "shared.txt", &sharedHash),
        ]
    );
    let mut expectedReads = vec![
        sharedHash.clone(),
        hashOf(b"only in v1"),
        hashOf(b"only in v2"),
        hashOf(b"independent content"),
    ];
    expectedReads.sort();
    assert_eq!(wrapper.reads(), expectedReads);

    let versionReport = verifyVersion(mapper, &wrapper, v1).unwrap();
    assert!(!versionReport.healthy);
    assert_eq!(versionReport.referencedChunkCount, 2);
    assert_eq!(versionReport.issues.len(), 1);
    assert_eq!(versionReport.issues[0].kind, chunkIssueKind::unreadable);
    assert_eq!(versionReport.issues[0].detail.as_deref(), Some(message));
    assert_eq!(
        versionReport.issues[0].affected,
        vec![usage(v1, "shared.txt", &sharedHash)]
    );
    assert_eq!(wrapper.reads().len(), expectedReads.len() + 2);
    assert!(verifyVersion(mapper, &wrapper, v3).unwrap().healthy);
    assert!(verifyVersion(mapper, &wrapper, v4).unwrap().healthy);

    let versionLines = formatVersionVerify(&versionReport);
    assert_eq!(
        versionLines,
        vec![
            "{",
            &format!("  versionId: {v1}  repoId: {}  checked", fixture.repoId),
            "  status: damaged",
            "  versionChunks: 2  damagedChunks: 1",
            "  files: {",
            "    file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&versionLines);
    let repoLines = formatRepoVerify(&repoReport);
    assert_eq!(
        repoLines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: damaged",
            "  versions: 4  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 1",
            "  versions: {",
            &format!("    versionId: {v1}  versionChunks: 2  damagedChunks: 1"),
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            &format!("    versionId: {v2}  versionChunks: 2  damagedChunks: 1"),
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&repoLines);
}

#[test]
fn 多仓库隔离且仓库过滤不串扰受影响位置和结构风险() {
    let fixture = verifyFixture::new("multi-repo");
    let (v1, v2, v3, v4, sharedHash) = buildSharedVersions(&fixture);
    let otherTarget = fixture.root.join("target-other");
    let otherRepo = fixture.generateRepoAt(&otherTarget);
    fs::write(otherTarget.join("shared.txt"), b"shared content").unwrap();
    fs::write(otherTarget.join("other.txt"), b"other repo content").unwrap();
    let otherVersion = fixture.backUpAt(otherRepo, &otherTarget);
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![fixture.repoId, sharedHash],
    )
    .unwrap();
    let orphanHash = insertOrphanChunk(&conn, fixture.repoId, b"repo1 orphan");
    let otherOrphanHash = insertOrphanChunk(&conn, otherRepo, b"repo2 orphan");
    conn.execute(
        "DELETE FROM version_chunk_refs WHERE version_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![v3, hashOf(b"independent content")],
    )
    .unwrap();
    drop(conn);

    let otherReport = verifyRepo(mapper, chunks, otherRepo).unwrap();
    assert!(otherReport.healthy);
    assert_eq!(otherReport.repoId, otherRepo);
    assert_eq!(otherReport.checkedVersionCount, 1);
    assert_eq!(otherReport.referencedChunkCount, 2);
    assert_eq!(otherReport.storedChunkCount, 3);
    assert!(otherReport.issues.is_empty());
    assert!(otherReport.damagedVersions.is_empty());
    assert!(otherReport.unprotectedChunks.is_empty());
    assert_eq!(otherReport.orphanChunks, vec![otherOrphanHash]);
    let otherVersionReport = verifyVersion(mapper, chunks, otherVersion).unwrap();
    assert_eq!(otherVersionReport.repoId, otherRepo);
    assert!(otherVersionReport.healthy);
    assert!(otherVersionReport.issues.is_empty());

    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(!repoReport.healthy);
    assert_eq!(repoReport.damagedVersions, vec![v1, v2]);
    assert_eq!(repoReport.issues.len(), 1);
    assert_eq!(repoReport.issues[0].chunkHash, sharedHash);
    assert_eq!(repoReport.issues[0].kind, chunkIssueKind::missing);
    assert_eq!(
        repoReport.issues[0].affected,
        vec![
            usage(v1, "shared.txt", &sharedHash),
            usage(v2, "shared.txt", &sharedHash),
        ]
    );
    assert_eq!(repoReport.orphanChunks, vec![orphanHash]);
    assert_eq!(
        repoReport.unprotectedChunks,
        vec![hashOf(b"independent content")]
    );
    let versionReport = verifyVersion(mapper, chunks, v1).unwrap();
    assert!(!versionReport.healthy);
    assert_eq!(
        versionReport.issues[0].affected,
        vec![usage(v1, "shared.txt", &sharedHash)]
    );
    assert!(verifyVersion(mapper, chunks, v4).unwrap().healthy);
}

#[test]
fn 空仓库及纯孤儿块与纯未保护块不计入健康失败() {
    let empty = verifyFixture::new("empty-repo");
    let mapper = &empty.runtime.mapper;
    let chunks = &empty.runtime.chunkManager;
    let emptyReport = verifyRepo(mapper, chunks, empty.repoId).unwrap();
    assert!(emptyReport.healthy);
    assert_eq!(emptyReport.checkedVersionCount, 0);
    assert_eq!(emptyReport.referencedChunkCount, 0);
    assert_eq!(emptyReport.storedChunkCount, 0);
    assert!(emptyReport.issues.is_empty());
    assert!(emptyReport.damagedVersions.is_empty());
    assert!(emptyReport.orphanChunks.is_empty());
    assert!(emptyReport.unprotectedChunks.is_empty());
    assert_eq!(
        formatRepoVerify(&emptyReport),
        vec![
            "{",
            &format!("  repoId: {}", empty.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 0  damagedVersions: 0",
            "  repoChunks: 0  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanOutput(&formatRepoVerify(&emptyReport));

    let conn = empty.openDb();
    let orphanA = insertOrphanChunk(&conn, empty.repoId, b"orphan-a");
    let orphanB = insertOrphanChunk(&conn, empty.repoId, b"orphan-b");
    drop(conn);
    let mut expectedOrphans = vec![orphanA, orphanB];
    expectedOrphans.sort();
    let orphanReport = verifyRepo(mapper, chunks, empty.repoId).unwrap();
    assert!(orphanReport.healthy);
    assert_eq!(orphanReport.storedChunkCount, 2);
    assert_eq!(orphanReport.orphanChunks, expectedOrphans);
    assert!(orphanReport.issues.is_empty());
    assert!(orphanReport.damagedVersions.is_empty());
    let orphanLines = formatRepoVerify(&orphanReport);
    assert_eq!(
        orphanLines,
        vec![
            "{",
            &format!("  repoId: {}", empty.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 0  damagedVersions: 0",
            "  repoChunks: 0  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanOutput(&orphanLines);

    let fixture = verifyFixture::new("pure-unprotected");
    let (_, _, _, _, sharedHash) = buildSharedVersions(&fixture);
    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM version_chunk_refs WHERE chunk_hash = ?1",
        rusqlite::params![sharedHash],
    )
    .unwrap();
    drop(conn);
    let report = verifyRepo(
        &fixture.runtime.mapper,
        &fixture.runtime.chunkManager,
        fixture.repoId,
    )
    .unwrap();
    assert!(report.healthy);
    assert!(report.issues.is_empty());
    assert!(report.damagedVersions.is_empty());
    assert!(report.orphanChunks.is_empty());
    assert_eq!(report.unprotectedChunks, vec![sharedHash.clone()]);
    let lines = formatRepoVerify(&report);
    assert_eq!(
        lines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 4  damagedVersions: 0",
            "  repoChunks: 4  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanOutput(&lines);
}

#[test]
fn 重复chunk_hash在同文件多路径及根相对路径下去重排序并呈现根标记() {
    let fixture = verifyFixture::new("duplicate-usage");
    let (v1, v2, _, _, sharedHash) = buildSharedVersions(&fixture);
    let conn = fixture.openDb();
    let sharedFileIndex: i64 = conn
        .query_row(
            "SELECT file_index FROM version_files WHERE version_id = ?1 AND relative_path = 'shared.txt'",
            rusqlite::params![v1],
            |row| row.get(0),
        )
        .unwrap();
    for chunkIndex in [1_i64, 2] {
        conn.execute(
            "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![v1, sharedFileIndex, chunkIndex, sharedHash],
        )
        .unwrap();
    }
    for (fileIndex, path) in [(100_i64, "a.txt"), (101, "z.txt"), (102, "")] {
        conn.execute(
            "INSERT INTO version_files (version_id, file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id, is_init_finished) VALUES (?1, ?2, ?3, 0, '0', '644', NULL, NULL, ?2, NULL, 1)",
            rusqlite::params![v1, fileIndex, path],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, ?2, 0, ?3)",
            rusqlite::params![v1, fileIndex, sharedHash],
        )
        .unwrap();
    }
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
        rusqlite::params![b"bad content".as_slice(), fixture.repoId, sharedHash],
    )
    .unwrap();
    drop(conn);

    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;
    let versionReport = verifyVersion(mapper, chunks, v1).unwrap();
    assert_eq!(versionReport.issues.len(), 1);
    assert_eq!(versionReport.issues[0].chunkHash, sharedHash);
    assert_eq!(versionReport.issues[0].kind, chunkIssueKind::hashMismatch);
    assert_eq!(
        versionReport.issues[0].affected,
        vec![
            usage(v1, "", &sharedHash),
            usage(v1, "a.txt", &sharedHash),
            usage(v1, "shared.txt", &sharedHash),
            usage(v1, "z.txt", &sharedHash),
        ]
    );
    let versionLines = formatVersionVerify(&versionReport);
    assert_eq!(
        versionLines,
        vec![
            "{",
            &format!("  versionId: {v1}  repoId: {}  checked", fixture.repoId),
            "  status: damaged",
            "  versionChunks: 2  damagedChunks: 1",
            "  files: {",
            "    file: (根)  fileChunks: 1  damagedChunks: 1",
            "    file: a.txt  fileChunks: 1  damagedChunks: 1",
            "    file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    file: z.txt  fileChunks: 1  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&versionLines);

    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert_eq!(repoReport.damagedVersions, vec![v1, v2]);
    assert_eq!(repoReport.issues.len(), 1);
    assert_eq!(
        repoReport.issues[0].affected,
        vec![
            usage(v1, "", &sharedHash),
            usage(v1, "a.txt", &sharedHash),
            usage(v1, "shared.txt", &sharedHash),
            usage(v1, "z.txt", &sharedHash),
            usage(v2, "shared.txt", &sharedHash),
        ]
    );
    assert_eq!(
        formatRepoVerify(&repoReport),
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: damaged",
            "  versions: 4  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 1",
            "  versions: {",
            &format!("    versionId: {v1}  versionChunks: 2  damagedChunks: 1"),
            "    files: {",
            "      file: (根)  fileChunks: 1  damagedChunks: 1",
            "      file: a.txt  fileChunks: 1  damagedChunks: 1",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "      file: z.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            &format!("    versionId: {v2}  versionChunks: 2  damagedChunks: 1"),
            "    files: {",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&formatRepoVerify(&repoReport));
}

#[test]
fn 坏块超过512时listChunkUsages分批查询仍覆盖全部受影响位置() {
    let fixture = verifyFixture::new("batch-512");
    let v1 = fixture.backUp();
    let conn = fixture.openDb();
    let mut expected: Vec<(String, String)> = Vec::new();
    for i in 0..513 {
        let content = format!("batch-chunk-{i}").into_bytes();
        let hash = hashOf(&content);
        let path = format!("batch_{i:04}.txt");
        conn.execute(
            "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                fixture.repoId,
                hash,
                content.as_slice(),
                content.len() as i64
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
            rusqlite::params![v1, hash],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO version_files (version_id, file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id, is_init_finished) VALUES (?1, ?2, ?3, ?4, '0', '644', NULL, NULL, ?2, NULL, 1)",
            rusqlite::params![v1, i, path, content.len() as i64],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, ?2, 0, ?3)",
            rusqlite::params![v1, i, hash],
        )
        .unwrap();
        expected.push((hash, path));
    }
    let cleanContent = b"clean chunk";
    let cleanHash = hashOf(cleanContent);
    conn.execute(
        "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![
            fixture.repoId,
            cleanHash,
            cleanContent.as_slice(),
            cleanContent.len() as i64
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
        rusqlite::params![v1, cleanHash],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO version_files (version_id, file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id, is_init_finished) VALUES (?1, 513, 'clean.txt', 11, '0', '644', NULL, NULL, 513, NULL, 1)",
        rusqlite::params![v1],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, 513, 0, ?2)",
        rusqlite::params![v1, cleanHash],
    )
    .unwrap();
    for (hash, _) in &expected {
        conn.execute(
            "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
            rusqlite::params![b"tampered".as_slice(), fixture.repoId, hash],
        )
        .unwrap();
    }
    drop(conn);
    expected.sort_by(|a, b| a.0.cmp(&b.0));

    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;
    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(!repoReport.healthy);
    assert_eq!(repoReport.checkedVersionCount, 1);
    assert_eq!(repoReport.referencedChunkCount, 514);
    assert_eq!(repoReport.storedChunkCount, 514);
    assert_eq!(repoReport.damagedVersions, vec![v1]);
    assert!(repoReport.orphanChunks.is_empty());
    assert!(repoReport.unprotectedChunks.is_empty());
    assert_eq!(repoReport.issues.len(), 513);
    for (issue, (hash, path)) in repoReport.issues.iter().zip(&expected) {
        assert_eq!(issue.chunkHash, *hash);
        assert_eq!(issue.kind, chunkIssueKind::hashMismatch);
        assert_eq!(issue.affected, vec![usage(v1, path, hash)]);
    }

    let versionReport = verifyVersion(mapper, chunks, v1).unwrap();
    assert_eq!(versionReport.referencedChunkCount, 514);
    assert_eq!(versionReport.issues.len(), 513);
    for (issue, (hash, path)) in versionReport.issues.iter().zip(&expected) {
        assert_eq!(issue.chunkHash, *hash);
        assert_eq!(issue.affected, vec![usage(v1, path, hash)]);
    }
    assert_eq!(repoReport.damagedVersionSummaries.len(), 1);
    assert_eq!(repoReport.damagedVersionSummaries[0].versionId, v1);
    assert_eq!(repoReport.damagedVersionSummaries[0].versionChunks, 514);
    assert_eq!(repoReport.damagedVersionSummaries[0].damagedChunks, 513);
    assert_eq!(repoReport.damagedVersionSummaries[0].files.len(), 513);
    assert_eq!(versionReport.damagedFiles.len(), 513);
    assert!(versionReport.damagedFiles.iter().all(|f| f.fileChunks == 1));
    let lines = formatVersionVerify(&versionReport);
    assert_eq!(lines[3], "  versionChunks: 514  damagedChunks: 513");
    assert_eq!(lines[4], "  files: {");
    assert_eq!(
        lines[5],
        "    file: batch_0000.txt  fileChunks: 1  damagedChunks: 1"
    );
    assertCleanOutput(&lines);
}

#[test]
fn 缺失篡改不可读孤儿与未保护混合时排序计数与健康口径正确() {
    let fixture = verifyFixture::new("mixed");
    let (v1, v2, v3, v4, sharedHash) = buildSharedVersions(&fixture);
    let onlyV1 = hashOf(b"only in v1");
    let onlyV2 = hashOf(b"only in v2");
    let independent = hashOf(b"independent content");
    let wrapper = unreadableChunkManager::new(
        &fixture.runtime.chunkManager,
        &[onlyV2.clone()],
        "混合场景读取失败",
    );
    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![fixture.repoId, sharedHash],
    )
    .unwrap();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
        rusqlite::params![b"tampered".as_slice(), fixture.repoId, onlyV1],
    )
    .unwrap();
    let orphanZ = insertOrphanChunk(&conn, fixture.repoId, b"orphan-z");
    let orphanA = insertOrphanChunk(&conn, fixture.repoId, b"orphan-a");
    conn.execute(
        "DELETE FROM version_chunk_refs WHERE chunk_hash = ?1",
        rusqlite::params![independent],
    )
    .unwrap();
    drop(conn);

    let report = verifyRepo(&fixture.runtime.mapper, &wrapper, fixture.repoId).unwrap();
    assert!(!report.healthy);
    assert_eq!(report.checkedVersionCount, 4);
    assert_eq!(report.referencedChunkCount, 4);
    assert_eq!(report.storedChunkCount, 5);
    assert_eq!(report.damagedVersions, vec![v1, v2]);
    let mut expectedOrphans = vec![orphanA.clone(), orphanZ.clone()];
    expectedOrphans.sort();
    assert_eq!(report.orphanChunks, expectedOrphans);
    assert_eq!(report.unprotectedChunks, vec![independent]);
    assert_eq!(report.issues.len(), 3);
    let mut expectedIssues = vec![
        (
            onlyV1.clone(),
            chunkIssueKind::hashMismatch,
            None,
            vec![usage(v1, "only_v1.txt", &onlyV1)],
        ),
        (
            sharedHash.clone(),
            chunkIssueKind::missing,
            None,
            vec![
                usage(v1, "shared.txt", &sharedHash),
                usage(v2, "shared.txt", &sharedHash),
            ],
        ),
        (
            onlyV2.clone(),
            chunkIssueKind::unreadable,
            Some("混合场景读取失败".to_string()),
            vec![usage(v2, "only_v2.txt", &onlyV2)],
        ),
    ];
    expectedIssues.sort_by(|a, b| a.0.cmp(&b.0));
    for (issue, (hash, kind, detail, affected)) in report.issues.iter().zip(&expectedIssues) {
        assert_eq!(issue.chunkHash, *hash);
        assert_eq!(issue.kind, *kind);
        assert_eq!(issue.detail, *detail);
        assert_eq!(&issue.affected, affected);
    }
    let lines = formatRepoVerify(&report);
    assert_eq!(
        lines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: damaged",
            "  versions: 4  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 3",
            "  versions: {",
            &format!("    versionId: {v1}  versionChunks: 2  damagedChunks: 2"),
            "    files: {",
            "      file: only_v1.txt  fileChunks: 1  damagedChunks: 1",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            &format!("    versionId: {v2}  versionChunks: 2  damagedChunks: 2"),
            "    files: {",
            "      file: only_v2.txt  fileChunks: 1  damagedChunks: 1",
            "      file: shared.txt  fileChunks: 1  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&lines);
    assert!(!lines
        .iter()
        .any(|l| l.contains(&orphanA) || l.contains(&orphanZ)));
    assert_eq!(
        report
            .issues
            .iter()
            .filter(|i| i.kind == chunkIssueKind::unreadable)
            .count(),
        1
    );
    assert!(
        verifyVersion(&fixture.runtime.mapper, &wrapper, v4)
            .unwrap()
            .healthy
    );
}

#[test]
fn 校验前后数据库各表行数内容均保持不变() {
    let fixture = verifyFixture::new("readonly");
    let (v1, _, v3, v4, sharedHash) = buildSharedVersions(&fixture);
    let mapper = &fixture.runtime.mapper;
    let wrapper = unreadableChunkManager::new(
        &fixture.runtime.chunkManager,
        &[sharedHash.clone()],
        "只读断言读取失败",
    );

    let beforeHealthy = fixture.snapshot();
    assert!(
        !verifyRepo(mapper, &wrapper, fixture.repoId)
            .unwrap()
            .healthy
    );
    assert!(verifyVersion(mapper, &wrapper, v3).unwrap().healthy);
    assert_eq!(fixture.snapshot(), beforeHealthy);

    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![fixture.repoId, hashOf(b"only in v1")],
    )
    .unwrap();
    insertOrphanChunk(&conn, fixture.repoId, b"readonly orphan");
    conn.execute(
        "DELETE FROM version_chunk_refs WHERE chunk_hash = ?1",
        rusqlite::params![hashOf(b"independent content")],
    )
    .unwrap();
    drop(conn);

    let beforeDamaged = fixture.snapshot();
    assert!(
        !verifyRepo(mapper, &wrapper, fixture.repoId)
            .unwrap()
            .healthy
    );
    assert!(!verifyVersion(mapper, &wrapper, v1).unwrap().healthy);
    assert!(verifyVersion(mapper, &wrapper, v4).unwrap().healthy);
    assert_eq!(fixture.snapshot(), beforeDamaged);
}

fn seedVersionChunks(conn: &Connection, versionId: i64, files: &[(i64, &str, &[&str])]) {
    for (fileIndex, relativePath, hashes) in files {
        conn.execute(
            "INSERT INTO version_files (version_id, file_index, relative_path, size, last_modified_time, permissions, owner, group_name, file_id, intnl_file_id, is_init_finished) VALUES (?1, ?2, ?3, 0, '0', '644', NULL, NULL, ?2, NULL, 1)",
            rusqlite::params![versionId, fileIndex, relativePath],
        )
        .unwrap();
        for (chunkIndex, hash) in hashes.iter().enumerate() {
            conn.execute(
                "INSERT INTO file_chunks (version_id, file_index, chunk_index, chunk_hash) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![versionId, fileIndex, chunkIndex as i64, hash],
            )
            .unwrap();
        }
    }
}

#[test]
fn 新增统计方法去重隔离空输入与超过512批次正确() {
    let fixture = verifyFixture::new("count-methods");
    let v1 = fixture.backUp();
    let v2 = fixture.backUp();
    let v3 = fixture.backUp();
    let otherTarget = fixture.root.join("target-other");
    let otherRepo = fixture.generateRepoAt(&otherTarget);
    let otherVersion = fixture.backUpAt(otherRepo, &otherTarget);

    let hA = hashOf(b"chunk-a");
    let hB = hashOf(b"chunk-b");
    let hC = hashOf(b"chunk-c");
    let hD = hashOf(b"chunk-d");
    let hOther = hashOf(b"chunk-other");
    let conn = fixture.openDb();
    for (repoId, content) in [
        (fixture.repoId, b"chunk-a".as_slice()),
        (fixture.repoId, b"chunk-b"),
        (fixture.repoId, b"chunk-c"),
        (fixture.repoId, b"chunk-d"),
        (otherRepo, b"chunk-other"),
    ] {
        let hash = hashOf(content);
        conn.execute(
            "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![repoId, hash, content, content.len() as i64],
        )
        .unwrap();
    }
    seedVersionChunks(
        &conn,
        v1,
        &[
            (0, "", &[hA.as_str(), hA.as_str(), hB.as_str()]),
            (1, "a.txt", &[hA.as_str(), hC.as_str()]),
            (2, "a.txt", &[hB.as_str(), hC.as_str()]),
            (3, "z.txt", &[hC.as_str(), hC.as_str()]),
        ],
    );
    seedVersionChunks(
        &conn,
        v2,
        &[
            (0, "a.txt", &[hA.as_str(), hB.as_str(), hD.as_str()]),
            (1, "b.txt", &[hB.as_str()]),
        ],
    );
    seedVersionChunks(&conn, v3, &[(0, "clean.txt", &[hC.as_str()])]);
    seedVersionChunks(
        &conn,
        otherVersion,
        &[(0, "other.txt", &[hOther.as_str(), hA.as_str()])],
    );
    drop(conn);

    let mapper = &fixture.runtime.mapper;
    assert!(mapper
        .countReferencedChunksByVersion(fixture.repoId, &[])
        .unwrap()
        .is_empty());
    assert!(mapper
        .countReferencedChunksByFile(fixture.repoId, &[])
        .unwrap()
        .is_empty());
    assert_eq!(
        mapper
            .countReferencedChunksByVersion(fixture.repoId, &[v1, v2])
            .unwrap(),
        HashMap::from([(v1, 3), (v2, 3)])
    );
    assert_eq!(
        mapper
            .countReferencedChunksByVersion(fixture.repoId, &[v1, v2, v3, otherVersion])
            .unwrap(),
        HashMap::from([(v1, 3), (v2, 3), (v3, 1)])
    );
    assert_eq!(
        mapper
            .countReferencedChunksByFile(fixture.repoId, &[v1, v2])
            .unwrap(),
        HashMap::from([
            ((v1, PathBuf::from("")), 2),
            ((v1, PathBuf::from("a.txt")), 3),
            ((v1, PathBuf::from("z.txt")), 1),
            ((v2, PathBuf::from("a.txt")), 3),
            ((v2, PathBuf::from("b.txt")), 1),
        ])
    );
    assert_eq!(
        mapper
            .countReferencedChunksByFile(otherRepo, &[v1, otherVersion])
            .unwrap(),
        HashMap::from([((otherVersion, PathBuf::from("other.txt")), 2)])
    );

    let mut manyIds: Vec<i64> = (1..=513).collect();
    manyIds.extend_from_slice(&[v1, v2, v3, otherVersion]);
    assert_eq!(
        mapper
            .countReferencedChunksByVersion(fixture.repoId, &manyIds)
            .unwrap(),
        HashMap::from([(v1, 3), (v2, 3), (v3, 1)])
    );
    assert_eq!(
        mapper
            .countReferencedChunksByFile(fixture.repoId, &manyIds)
            .unwrap(),
        HashMap::from([
            ((v1, PathBuf::from("")), 2),
            ((v1, PathBuf::from("a.txt")), 3),
            ((v1, PathBuf::from("z.txt")), 1),
            ((v2, PathBuf::from("a.txt")), 3),
            ((v2, PathBuf::from("b.txt")), 1),
            ((v3, PathBuf::from("clean.txt")), 1),
        ])
    );
}

#[test]
fn 健康路径不触发新增统计查询而受损路径按需触发() {
    let fixture = verifyFixture::new("count-calls");
    let (v1, _, _, v4, sharedHash) = buildSharedVersions(&fixture);
    let mapper = countingQueryMapper::new(&fixture.runtime.mapper);
    let chunks = &fixture.runtime.chunkManager;

    assert_eq!(mapper.calls(), (0, 0));
    assert!(verifyVersion(&mapper, chunks, v1).unwrap().healthy);
    assert_eq!(mapper.calls(), (0, 0));
    assert!(verifyRepo(&mapper, chunks, fixture.repoId).unwrap().healthy);
    assert_eq!(mapper.calls(), (0, 0));

    let conn = fixture.openDb();
    conn.execute(
        "DELETE FROM chunks WHERE repo_id = ?1 AND chunk_hash = ?2",
        rusqlite::params![fixture.repoId, sharedHash],
    )
    .unwrap();
    drop(conn);

    assert!(!verifyVersion(&mapper, chunks, v1).unwrap().healthy);
    assert_eq!(mapper.calls(), (0, 1));
    assert!(verifyVersion(&mapper, chunks, v4).unwrap().healthy);
    assert_eq!(mapper.calls(), (0, 1));
    assert!(!verifyRepo(&mapper, chunks, fixture.repoId).unwrap().healthy);
    assert_eq!(mapper.calls(), (1, 2));
}

#[test]
fn 多层级去重与混合受损类型及多版本多文件排序精确输出() {
    let fixture = verifyFixture::new("dedup-mixed");
    let v1 = fixture.backUp();
    let v2 = fixture.backUp();
    let v3 = fixture.backUp();
    let hA = hashOf(b"missing-a");
    let hB = hashOf(b"tampered-b");
    let hC = hashOf(b"clean-c");
    let hD = hashOf(b"unreadable-d");
    let hE = hashOf(b"missing-e");
    let conn = fixture.openDb();
    for content in [b"tampered-b".as_slice(), b"clean-c", b"unreadable-d"] {
        let hash = hashOf(content);
        conn.execute(
            "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![fixture.repoId, hash, content, content.len() as i64],
        )
        .unwrap();
    }
    seedVersionChunks(
        &conn,
        v1,
        &[
            (0, "", &[hA.as_str(), hA.as_str(), hB.as_str(), hC.as_str()]),
            (1, "a.txt", &[hA.as_str(), hC.as_str(), hD.as_str()]),
            (2, "z.txt", &[hC.as_str(), hC.as_str()]),
        ],
    );
    seedVersionChunks(
        &conn,
        v2,
        &[
            (0, "b.txt", &[hB.as_str(), hC.as_str()]),
            (1, "a.txt", &[hE.as_str(), hA.as_str()]),
        ],
    );
    seedVersionChunks(&conn, v3, &[(0, "clean.txt", &[hC.as_str()])]);
    for (versionId, hashes) in [
        (v1, vec![&hA, &hB, &hC, &hD]),
        (v2, vec![&hA, &hB, &hC, &hE]),
        (v3, vec![&hC]),
    ] {
        for hash in hashes {
            conn.execute(
                "INSERT INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
                rusqlite::params![versionId, hash],
            )
            .unwrap();
        }
    }
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
        rusqlite::params![b"corrupted".as_slice(), fixture.repoId, hB],
    )
    .unwrap();
    drop(conn);

    let wrapper =
        unreadableChunkManager::new(&fixture.runtime.chunkManager, &[hD.clone()], "注入读取失败");
    let mapper = &fixture.runtime.mapper;
    let report = verifyRepo(mapper, &wrapper, fixture.repoId).unwrap();
    assert!(!report.healthy);
    assert_eq!(report.checkedVersionCount, 3);
    assert_eq!(report.referencedChunkCount, 5);
    assert_eq!(report.storedChunkCount, 3);
    assert_eq!(report.issues.len(), 4);
    assert_eq!(report.damagedVersions, vec![v1, v2]);
    assert!(report.orphanChunks.is_empty());
    assert!(report.unprotectedChunks.is_empty());
    let repoLines = formatRepoVerify(&report);
    assert_eq!(
        repoLines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: damaged",
            "  versions: 3  damagedVersions: 2",
            "  repoChunks: 5  damagedChunks: 4",
            "  versions: {",
            &format!("    versionId: {v1}  versionChunks: 4  damagedChunks: 3"),
            "    files: {",
            "      file: (根)  fileChunks: 3  damagedChunks: 2",
            "      file: a.txt  fileChunks: 3  damagedChunks: 2",
            "    }",
            &format!("    versionId: {v2}  versionChunks: 4  damagedChunks: 3"),
            "    files: {",
            "      file: a.txt  fileChunks: 2  damagedChunks: 2",
            "      file: b.txt  fileChunks: 2  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&repoLines);

    let v2Report = verifyVersion(mapper, &wrapper, v2).unwrap();
    assert!(!v2Report.healthy);
    assert_eq!(v2Report.referencedChunkCount, 4);
    assert_eq!(v2Report.issues.len(), 3);
    let v2Lines = formatVersionVerify(&v2Report);
    assert_eq!(
        v2Lines,
        vec![
            "{",
            &format!("  versionId: {v2}  repoId: {}  checked", fixture.repoId),
            "  status: damaged",
            "  versionChunks: 4  damagedChunks: 3",
            "  files: {",
            "    file: a.txt  fileChunks: 2  damagedChunks: 2",
            "    file: b.txt  fileChunks: 2  damagedChunks: 1",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&v2Lines);

    let v3Report = verifyVersion(mapper, &wrapper, v3).unwrap();
    assert!(v3Report.healthy);
    assert!(v3Report.issues.is_empty());
    assert!(v3Report.damagedFiles.is_empty());
    assert_eq!(
        formatVersionVerify(&v3Report),
        vec![
            "{",
            &format!("  versionId: {v3}  repoId: {}  checked", fixture.repoId),
            "  status: healthy",
            "  versionChunks: 1  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
}

#[test]
fn 空文件零块与无版本仓库及非法id契约() {
    let fixture = verifyFixture::new("empty-file");
    let mapper = &fixture.runtime.mapper;
    let chunks = &fixture.runtime.chunkManager;

    let noVersionReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(noVersionReport.healthy);
    assert_eq!(noVersionReport.checkedVersionCount, 0);
    assert_eq!(noVersionReport.referencedChunkCount, 0);
    assert_eq!(
        formatRepoVerify(&noVersionReport),
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 0  damagedVersions: 0",
            "  repoChunks: 0  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );

    for id in [0, -1, 999_999] {
        match verifyRepo(mapper, chunks, id) {
            Err(error::illegalArgument(message)) => {
                assert_eq!(message, format!("没有这个仓库 : {id}"))
            }
            other => panic!("期望 illegalArgument，实际 {other:?}"),
        }
        match verifyVersion(mapper, chunks, id) {
            Err(error::illegalArgument(message)) => {
                assert_eq!(message, format!("没有这个版本 : {id}"))
            }
            other => panic!("期望 illegalArgument，实际 {other:?}"),
        }
    }

    fs::create_dir(fixture.target.join("empty_dir")).unwrap();
    fs::write(fixture.target.join("empty.txt"), b"").unwrap();
    fs::write(fixture.target.join("data.txt"), b"payload").unwrap();
    let v1 = fixture.backUp();

    let versionReport = verifyVersion(mapper, chunks, v1).unwrap();
    assert!(versionReport.healthy);
    assert_eq!(versionReport.referencedChunkCount, 1);
    assert!(versionReport.damagedFiles.is_empty());
    let versionLines = formatVersionVerify(&versionReport);
    assert_eq!(
        versionLines,
        vec![
            "{",
            &format!("  versionId: {v1}  repoId: {}  checked", fixture.repoId),
            "  status: healthy",
            "  versionChunks: 1  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
    assertCleanOutput(&versionLines);

    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert!(repoReport.healthy);
    assert_eq!(repoReport.checkedVersionCount, 1);
    assert_eq!(repoReport.referencedChunkCount, 1);
    assert_eq!(repoReport.storedChunkCount, 1);
    let repoLines = formatRepoVerify(&repoReport);
    assert_eq!(
        repoLines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: healthy",
            "  versions: 1  damagedVersions: 0",
            "  repoChunks: 1  damagedChunks: 0",
            "  versions: {}",
            "}",
        ]
    );
    assertCleanOutput(&repoLines);

    let conn = fixture.openDb();
    let fileRows: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT file_index, relative_path FROM version_files WHERE version_id = ?1 ORDER BY file_index",
            )
            .unwrap();
        stmt.query_map(rusqlite::params![v1], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .map(|row| row.unwrap())
            .collect()
    };
    assert_eq!(fileRows.len(), 2);
    let emptyIndex = fileRows
        .iter()
        .find(|(_, path)| path == "empty.txt")
        .unwrap()
        .0;
    let emptyFileChunks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM file_chunks WHERE version_id = ?1 AND file_index = ?2",
            rusqlite::params![v1, emptyIndex],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(emptyFileChunks, 0);
}

#[test]
fn 超过512版本分批统计覆盖第二批次真实数据且不存在的版本返回空() {
    let fixture = verifyFixture::new("version-batch-512");
    let v1 = fixture.backUp();
    let hA = hashOf(b"batch-version-a");
    let hB = hashOf(b"batch-version-b");
    let conn = fixture.openDb();
    let mut versionIds = vec![v1];
    for position in 1..=514 {
        conn.execute(
            "INSERT INTO versions (repo_id, generate_time, target_path) VALUES (?1, '2025-01-01T00:00:00Z', 'p')",
            [fixture.repoId],
        )
        .unwrap();
        let versionId = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO repo_version_refs (repo_id, version_id, position) VALUES (?1, ?2, ?3)",
            rusqlite::params![fixture.repoId, versionId, position],
        )
        .unwrap();
        versionIds.push(versionId);
    }
    let highVersion = *versionIds.last().unwrap();
    assert!(highVersion > 512);
    for content in [b"batch-version-a".as_slice(), b"batch-version-b"] {
        let hash = hashOf(content);
        conn.execute(
            "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![fixture.repoId, hash, content, content.len() as i64],
        )
        .unwrap();
    }
    seedVersionChunks(&conn, v1, &[(0, "v1.txt", &[hA.as_str()])]);
    seedVersionChunks(
        &conn,
        highVersion,
        &[
            (0, "", &[hA.as_str(), hA.as_str(), hB.as_str()]),
            (1, "b.txt", &[hB.as_str()]),
        ],
    );
    for (versionId, hashes) in [(v1, vec![&hA]), (highVersion, vec![&hA, &hB])] {
        for hash in hashes {
            conn.execute(
                "INSERT INTO version_chunk_refs (version_id, chunk_hash) VALUES (?1, ?2)",
                rusqlite::params![versionId, hash],
            )
            .unwrap();
        }
    }
    drop(conn);

    let mapper = &fixture.runtime.mapper;
    assert!(mapper
        .countReferencedChunksByVersion(fixture.repoId, &[-7, 0, 999_999])
        .unwrap()
        .is_empty());
    assert!(mapper
        .countReferencedChunksByFile(fixture.repoId, &[-7, 0, 999_999])
        .unwrap()
        .is_empty());

    let versionCounts = mapper
        .countReferencedChunksByVersion(fixture.repoId, &versionIds)
        .unwrap();
    assert_eq!(versionCounts.get(&v1), Some(&1));
    assert_eq!(versionCounts.get(&highVersion), Some(&2));
    let fileCounts = mapper
        .countReferencedChunksByFile(fixture.repoId, &versionIds)
        .unwrap();
    assert_eq!(fileCounts.get(&(v1, PathBuf::from("v1.txt"))), Some(&1));
    assert_eq!(fileCounts.get(&(highVersion, PathBuf::from(""))), Some(&2));
    assert_eq!(
        fileCounts.get(&(highVersion, PathBuf::from("b.txt"))),
        Some(&1)
    );

    let conn = fixture.openDb();
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
        rusqlite::params![b"corrupted".as_slice(), fixture.repoId, hA],
    )
    .unwrap();
    drop(conn);

    let chunks = &fixture.runtime.chunkManager;
    let repoReport = verifyRepo(mapper, chunks, fixture.repoId).unwrap();
    assert_eq!(repoReport.checkedVersionCount, 515);
    assert_eq!(repoReport.referencedChunkCount, 2);
    assert_eq!(repoReport.issues.len(), 1);
    assert_eq!(repoReport.damagedVersions, vec![v1, highVersion]);
    assert_eq!(repoReport.damagedVersionSummaries.len(), 2);
    assert_eq!(repoReport.damagedVersionSummaries[1].versionId, highVersion);
    assert_eq!(repoReport.damagedVersionSummaries[1].versionChunks, 2);
    assert_eq!(repoReport.damagedVersionSummaries[1].damagedChunks, 1);
    assert_eq!(
        repoReport.damagedVersionSummaries[1].files,
        vec![super::verifyReportModule::damagedFileSummary {
            relativePath: PathBuf::from(""),
            fileChunks: 2,
            damagedChunks: 1,
        }]
    );
    let highReport = verifyVersion(mapper, chunks, highVersion).unwrap();
    assert_eq!(highReport.referencedChunkCount, 2);
    assert_eq!(highReport.issues.len(), 1);
    assert_eq!(
        highReport.damagedFiles,
        repoReport.damagedVersionSummaries[1].files
    );
    assertCleanOutput(&formatRepoVerify(&repoReport));
    assertCleanOutput(&formatVersionVerify(&highReport));
}

#[test]
fn repo与version两层输出在多版本共享与混合受损下逐版本一致() {
    let fixture = verifyFixture::new("layer-consistency");
    let v1 = fixture.backUp();
    let v2 = fixture.backUp();
    let v3 = fixture.backUp();
    let hMissing = hashOf(b"layer-missing");
    let hTampered = hashOf(b"layer-tampered");
    let hUnreadable = hashOf(b"layer-unreadable");
    let hClean = hashOf(b"layer-clean");
    let conn = fixture.openDb();
    for content in [
        b"layer-tampered".as_slice(),
        b"layer-unreadable",
        b"layer-clean",
    ] {
        let hash = hashOf(content);
        conn.execute(
            "INSERT INTO chunks (repo_id, chunk_hash, content, size) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![fixture.repoId, hash, content, content.len() as i64],
        )
        .unwrap();
    }
    seedVersionChunks(
        &conn,
        v1,
        &[
            (
                0,
                "",
                &[hMissing.as_str(), hMissing.as_str(), hTampered.as_str()],
            ),
            (1, "shared.txt", &[hClean.as_str(), hTampered.as_str()]),
        ],
    );
    seedVersionChunks(
        &conn,
        v2,
        &[
            (0, "a.txt", &[hMissing.as_str(), hUnreadable.as_str()]),
            (1, "shared.txt", &[hTampered.as_str(), hClean.as_str()]),
            (2, "ok.txt", &[hClean.as_str()]),
        ],
    );
    seedVersionChunks(&conn, v3, &[(0, "ok.txt", &[hClean.as_str()])]);
    conn.execute(
        "UPDATE chunks SET content = ?1 WHERE repo_id = ?2 AND chunk_hash = ?3",
        rusqlite::params![b"corrupted".as_slice(), fixture.repoId, hTampered],
    )
    .unwrap();
    drop(conn);

    let wrapper = unreadableChunkManager::new(
        &fixture.runtime.chunkManager,
        &[hUnreadable.clone()],
        "注入读取失败",
    );
    let mapper = &fixture.runtime.mapper;
    let repoReport = verifyRepo(mapper, &wrapper, fixture.repoId).unwrap();
    assert!(!repoReport.healthy);
    assert_eq!(repoReport.checkedVersionCount, 3);
    assert_eq!(repoReport.referencedChunkCount, 4);
    assert_eq!(repoReport.issues.len(), 3);
    assert_eq!(repoReport.damagedVersions, vec![v1, v2]);
    let repoLines = formatRepoVerify(&repoReport);
    assert_eq!(
        repoLines,
        vec![
            "{",
            &format!("  repoId: {}", fixture.repoId),
            "  checked",
            "  status: damaged",
            "  versions: 3  damagedVersions: 2",
            "  repoChunks: 4  damagedChunks: 3",
            "  versions: {",
            &format!("    versionId: {v1}  versionChunks: 3  damagedChunks: 2"),
            "    files: {",
            "      file: (根)  fileChunks: 2  damagedChunks: 2",
            "      file: shared.txt  fileChunks: 2  damagedChunks: 1",
            "    }",
            &format!("    versionId: {v2}  versionChunks: 4  damagedChunks: 3"),
            "    files: {",
            "      file: a.txt  fileChunks: 2  damagedChunks: 2",
            "      file: shared.txt  fileChunks: 2  damagedChunks: 1",
            "    }",
            "  }",
            "}",
        ]
    );
    assertCleanOutput(&repoLines);

    for (versionId, expectedIssues, expectedHeader, expectedFiles) in [
        (
            v1,
            2,
            "  versionChunks: 3  damagedChunks: 2",
            vec![
                "    file: (根)  fileChunks: 2  damagedChunks: 2",
                "    file: shared.txt  fileChunks: 2  damagedChunks: 1",
            ],
        ),
        (
            v2,
            3,
            "  versionChunks: 4  damagedChunks: 3",
            vec![
                "    file: a.txt  fileChunks: 2  damagedChunks: 2",
                "    file: shared.txt  fileChunks: 2  damagedChunks: 1",
            ],
        ),
    ] {
        let report = verifyVersion(mapper, &wrapper, versionId).unwrap();
        assert!(!report.healthy);
        assert_eq!(report.issues.len(), expectedIssues);
        assert_eq!(
            formatVersionVerify(&report),
            [
                vec![
                    "{".to_string(),
                    format!(
                        "  versionId: {versionId}  repoId: {}  checked",
                        fixture.repoId
                    ),
                    "  status: damaged".to_string(),
                    expectedHeader.to_string(),
                    "  files: {".to_string(),
                ],
                expectedFiles.into_iter().map(String::from).collect(),
                vec!["  }".to_string(), "}".to_string()],
            ]
            .concat()
        );
    }

    let v3Report = verifyVersion(mapper, &wrapper, v3).unwrap();
    assert!(v3Report.healthy);
    assert_eq!(v3Report.referencedChunkCount, 1);
    assert_eq!(
        formatVersionVerify(&v3Report),
        vec![
            "{",
            &format!("  versionId: {v3}  repoId: {}  checked", fixture.repoId),
            "  status: healthy",
            "  versionChunks: 1  damagedChunks: 0",
            "  files: {}",
            "}",
        ]
    );
}
