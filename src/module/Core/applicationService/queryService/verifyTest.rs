use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::error::error;
use crate::module::Core::applicationService::commandService::{self, commandPorts};
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::Infru::hash::chunkHashes;
use crate::module::Core::Infru::mapper::sqliteRuntime;
use crate::module::Core::Infru::system::appPaths::appPaths;

use super::verifyEngineModule::{
    assembleIssues, chunkBadObservation, collectDamagedVersionIds, diffMissing, findOrphanHashes,
    findUnprotectedHashes,
};
use super::verifyReportModule::{chunkIssueKind, chunkUsageVO};
use super::{formatRepoVerify, formatVersionVerify, verifyRepo, verifyVersion};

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
}

fn hashOf(content: &[u8]) -> String {
    chunkHashes::sha256(content)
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
    assert!(!versionLines.is_empty());
    assert!(versionLines[0].contains(&format!("版本 {v1} 检验通过")));
    assert!(versionLines[0].contains("引用块 2，问题块 0"));

    let repoLines = formatRepoVerify(&repoReport);
    assert!(!repoLines.is_empty());
    assert!(repoLines[0].contains(&format!("仓库 {} 检验通过", fixture.repoId)));
    assert!(repoLines[0].contains("版本 4，引用块 4，库存块 4"));
    assert!(!repoLines.iter().any(|l| l.contains("孤儿块")));
    assert!(!repoLines.iter().any(|l| l.contains("风险块")));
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
    assert!(formatRepoVerify(&repoReport)[0].contains("检验失败"));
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
    assert!(!formatRepoVerify(&combined)
        .iter()
        .any(|l| l.contains(&orphanHash) && l.starts_with("[missing]")));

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
    assert!(formatRepoVerify(&orphanOnly)
        .iter()
        .any(|l| l.contains("孤儿块 1 个")));
    assert!(formatRepoVerify(&orphanOnly)
        .iter()
        .any(|l| l.trim() == orphanHash));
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
    assert!(lines.iter().any(|l| l.contains("风险块 1 个")));
    assert!(lines.iter().any(|l| l.trim() == sharedHash));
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
    assert_eq!(diffMissing(&referenced, &stored), HashSet::from(["b".to_string(), "c".to_string()]));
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
