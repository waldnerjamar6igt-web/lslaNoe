use std::collections::{BTreeSet, HashMap, HashSet};

use super::verifyReportModule::{chunkIssueKind, chunkIssueVO, chunkUsageVO};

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
