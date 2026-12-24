// 组件释意 :
//    **只读校验用例的编排层** : verifyVersion / verifyRepo .
//    与 queryService 同属读侧 : 接收只读 queryMapper 与只读借用 &dyn chunkManager ,
//    不取锁、不开事务、不调用任何写端口。
//    存在性 → 取引用集合 → 取库存哈希 → 逐块校验 → 查坏块位置 → 组装报告。
//    多次端口调用之间不是同一数据库快照；并发删除可能短暂表现为缺失，不为此加锁。

use std::collections::HashSet;

use crate::error::{error, result};
use crate::module::Core::Infru::hash::chunkHashes;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::time;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::queryMapper;

use super::verifyEngineModule::{self, chunkBadObservation};
use super::verifyReportModule::{chunkIssueKind, repoVerifyReport, versionVerifyReport};

/* 职责实现 :
    对去重引用块逐个核对 : 先按集合差找出缺失块 ,
    再对"既被引用又存在"的块读一次、重算一次 SHA-256 。
    返回坏块观察列表与升序去重的坏块哈希列表。
*/
fn inspectChunks(
    chunks: &dyn chunkManager,
    repoId: i64,
    referenced: &HashSet<String>,
    stored: &HashSet<String>,
) -> (Vec<chunkBadObservation>, Vec<String>) {
    let missing = verifyEngineModule::diffMissing(referenced, stored);
    let mut bad: Vec<chunkBadObservation> = missing
        .iter()
        .map(|h| chunkBadObservation {
            chunkHash: h.clone(),
            kind: chunkIssueKind::missing,
            detail: None,
        })
        .collect();

    let mut toRead: Vec<&String> = referenced.intersection(stored).collect();
    toRead.sort();
    for hash in toRead {
        match chunks.readChunk(repoId, hash) {
            Ok(bytes) => {
                if chunkHashes::sha256(&bytes) != *hash {
                    bad.push(chunkBadObservation {
                        chunkHash: hash.clone(),
                        kind: chunkIssueKind::hashMismatch,
                        detail: None,
                    });
                }
            }
            Err(e) => bad.push(chunkBadObservation {
                chunkHash: hash.clone(),
                kind: chunkIssueKind::unreadable,
                detail: Some(e.to_string()),
            }),
        }
    }

    let mut badHashes: Vec<String> = bad.iter().map(|b| b.chunkHash.clone()).collect();
    badHashes.sort();
    (bad, badHashes)
}

/* 职责实现 :
    检验一个版本能否完整还原其文件内容。
    只检查该版本在 file_chunks 中引用的去重块；空目录版本 0 文件也合法。
*/
pub fn verifyVersion<q: queryMapper>(
    queryMapper: &q,
    chunks: &dyn chunkManager,
    versionId: i64,
) -> result<versionVerifyReport> {
    logging::withUseCase("verifyVersion", &format!("versionId={versionId}"), || {
        let version = queryMapper
            .getVersionIdentity(versionId)?
            .ok_or_else(|| error::illegalArgumentOf(format!("没有这个版本 : {versionId}")))?;
        let repoId = version.getRepoId();

        let referenced = queryMapper.listReferencedChunkHashes(repoId, Some(versionId))?;
        let stored = chunks.listHashesFor(repoId)?;
        let (bad, badHashes) = inspectChunks(chunks, repoId, &referenced, &stored);
        let usages: Vec<_> = if badHashes.is_empty() {
            Vec::new()
        } else {
            queryMapper
                .listChunkUsages(repoId, &badHashes)?
                .into_iter()
                .filter(|u| u.versionId == versionId)
                .collect()
        };
        let issues = verifyEngineModule::assembleIssues(bad, usages);
        let healthy = issues.is_empty();
        let referencedChunkCount = referenced.len() as i64;
        log::info!(
            "verifyVersion 汇总: versionId={versionId}, repoId={repoId}, referencedChunkCount={referencedChunkCount}, healthy={healthy}, issues={}",
            issues.len()
        );
        let damagedFiles = if issues.is_empty() {
            Vec::new()
        } else {
            let fileChunks = queryMapper.countReferencedChunksByFile(repoId, &[versionId])?;
            verifyEngineModule::buildDamagedFileSummaries(&issues, versionId, &fileChunks)
        };
        Ok(versionVerifyReport {
            versionId,
            repoId,
            checkedAt: time::now(),
            referencedChunkCount,
            healthy,
            issues,
            damagedFiles,
        })
    })
}

/* 职责实现 :
    检验仓库所有版本引用的去重块，并给出孤儿块与清理账本风险。
    共享块只读一次、只哈希一次；orphanChunks 与 unprotectedChunks 均不影响 healthy。
*/
pub fn verifyRepo<q: queryMapper>(
    queryMapper: &q,
    chunks: &dyn chunkManager,
    repoId: i64,
) -> result<repoVerifyReport> {
    logging::withUseCase("verifyRepo", &format!("repoId={repoId}"), || {
        queryMapper
            .getRepo(repoId)?
            .ok_or_else(|| error::illegalArgumentOf(format!("没有这个仓库 : {repoId}")))?;
        let versionIds = queryMapper.listVersionIds(repoId)?;
        let checkedVersionCount = versionIds.len() as i64;

        let referenced = queryMapper.listReferencedChunkHashes(repoId, None)?;
        let stored = chunks.listHashesFor(repoId)?;
        let storedChunkCount = stored.len() as i64;
        let (bad, badHashes) = inspectChunks(chunks, repoId, &referenced, &stored);
        let usages = if badHashes.is_empty() {
            Vec::new()
        } else {
            queryMapper.listChunkUsages(repoId, &badHashes)?
        };
        let issues = verifyEngineModule::assembleIssues(bad, usages);
        let damagedVersions = verifyEngineModule::collectDamagedVersionIds(&issues);
        let orphanChunks = verifyEngineModule::findOrphanHashes(&stored, &referenced);
        let ledger = queryMapper.listLedgerChunkHashes(repoId)?;
        let unprotectedChunks = verifyEngineModule::findUnprotectedHashes(&referenced, &ledger);
        let referencedChunkCount = referenced.len() as i64;
        let healthy = issues.is_empty();
        log::info!(
            "verifyRepo 汇总: repoId={repoId}, checkedVersionCount={checkedVersionCount}, referencedChunkCount={referencedChunkCount}, damagedVersions={}, orphanChunks={}, unprotectedChunks={}, healthy={healthy}",
            damagedVersions.len(),
            orphanChunks.len(),
            unprotectedChunks.len()
        );
        let damagedVersionSummaries = if damagedVersions.is_empty() {
            Vec::new()
        } else {
            let versionChunks =
                queryMapper.countReferencedChunksByVersion(repoId, &damagedVersions)?;
            let fileChunks = queryMapper.countReferencedChunksByFile(repoId, &damagedVersions)?;
            verifyEngineModule::buildDamagedVersionSummaries(
                &issues,
                &versionChunks,
                &fileChunks,
            )
        };
        Ok(repoVerifyReport {
            repoId,
            checkedAt: time::now(),
            checkedVersionCount,
            referencedChunkCount,
            storedChunkCount,
            healthy,
            damagedVersions,
            issues,
            orphanChunks,
            unprotectedChunks,
            damagedVersionSummaries,
        })
    })
}
