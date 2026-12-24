use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use super::verifyReportModule::{
    chunkIssueKind, chunkIssueVO, chunkUsageVO, damagedFileSummary, damagedVersionSummary,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct chunkBadObservation {
    pub chunkHash: String,
    pub kind: chunkIssueKind,
    pub detail: Option<String>,
}

pub fn diffMissing(referenced: &HashSet<String>, stored: &HashSet<String>) -> HashSet<String> {
    referenced.difference(stored).cloned().collect()
}

pub fn findOrphanHashes(stored: &HashSet<String>, referenced: &HashSet<String>) -> Vec<String> {
    let mut out: Vec<String> = stored.difference(referenced).cloned().collect();
    out.sort();
    out
}

pub fn findUnprotectedHashes(
    referenced: &HashSet<String>,
    ledger: &HashSet<String>,
) -> Vec<String> {
    let mut out: Vec<String> = referenced.difference(ledger).cloned().collect();
    out.sort();
    out
}

pub fn assembleIssues(
    bad: Vec<chunkBadObservation>,
    usages: Vec<chunkUsageVO>,
) -> Vec<chunkIssueVO> {
    let mut byHash: HashMap<String, Vec<chunkUsageVO>> = HashMap::new();
    for u in usages {
        byHash.entry(u.chunkHash.clone()).or_default().push(u);
    }
    let mut issues: Vec<chunkIssueVO> = bad
        .into_iter()
        .map(|b| {
            let mut affected = byHash.remove(&b.chunkHash).unwrap_or_default();
            affected.sort_by(|a, b| {
                (a.versionId, &a.relativePath).cmp(&(b.versionId, &b.relativePath))
            });
            affected.dedup();
            chunkIssueVO {
                chunkHash: b.chunkHash,
                kind: b.kind,
                detail: b.detail,
                affected,
            }
        })
        .collect();
    issues.sort_by(|a, b| a.chunkHash.cmp(&b.chunkHash));
    issues
}

pub fn collectDamagedVersionIds(issues: &[chunkIssueVO]) -> Vec<i64> {
    let set: BTreeSet<i64> = issues
        .iter()
        .flat_map(|i| i.affected.iter().map(|u| u.versionId))
        .collect();
    set.into_iter().collect()
}

fn collectDamagedHashesByFile(
    issues: &[chunkIssueVO],
    versionId: Option<i64>,
) -> BTreeMap<(i64, PathBuf), BTreeSet<String>> {
    let mut byFile: BTreeMap<(i64, PathBuf), BTreeSet<String>> = BTreeMap::new();
    for issue in issues {
        for usage in &issue.affected {
            if versionId.is_some_and(|id| id != usage.versionId) {
                continue;
            }
            byFile
                .entry((usage.versionId, usage.relativePath.clone()))
                .or_default()
                .insert(issue.chunkHash.clone());
        }
    }
    byFile
}

pub fn buildDamagedFileSummaries(
    issues: &[chunkIssueVO],
    versionId: i64,
    fileChunks: &HashMap<(i64, PathBuf), i64>,
) -> Vec<damagedFileSummary> {
    collectDamagedHashesByFile(issues, Some(versionId))
        .into_iter()
        .map(|((versionId, relativePath), hashes)| damagedFileSummary {
            fileChunks: fileChunks
                .get(&(versionId, relativePath.clone()))
                .copied()
                .unwrap_or(0),
            relativePath,
            damagedChunks: hashes.len() as i64,
        })
        .collect()
}

pub fn buildDamagedVersionSummaries(
    issues: &[chunkIssueVO],
    versionChunks: &HashMap<i64, i64>,
    fileChunks: &HashMap<(i64, PathBuf), i64>,
) -> Vec<damagedVersionSummary> {
    let mut byVersion: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
    for issue in issues {
        for usage in &issue.affected {
            byVersion
                .entry(usage.versionId)
                .or_default()
                .insert(issue.chunkHash.clone());
        }
    }
    let filesByVersion = collectDamagedHashesByFile(issues, None);
    byVersion
        .into_iter()
        .map(|(versionId, hashes)| damagedVersionSummary {
            versionId,
            versionChunks: versionChunks.get(&versionId).copied().unwrap_or(0),
            damagedChunks: hashes.len() as i64,
            files: filesByVersion
                .iter()
                .filter(|((fileVersionId, _), _)| *fileVersionId == versionId)
                .map(|((_, relativePath), fileHashes)| damagedFileSummary {
                    relativePath: relativePath.clone(),
                    fileChunks: fileChunks
                        .get(&(versionId, relativePath.clone()))
                        .copied()
                        .unwrap_or(0),
                    damagedChunks: fileHashes.len() as i64,
                })
                .collect(),
        })
        .collect()
}
