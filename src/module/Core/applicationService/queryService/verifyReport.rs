use std::path::PathBuf;

use crate::module::Core::Infru::system::time::instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum chunkIssueKind {
    missing,
    hashMismatch,
    unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct chunkUsageVO {
    pub versionId: i64,
    pub relativePath: PathBuf,
    pub chunkHash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct chunkIssueVO {
    pub chunkHash: String,
    pub kind: chunkIssueKind,
    pub detail: Option<String>,
    pub affected: Vec<chunkUsageVO>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct damagedFileSummary {
    pub relativePath: PathBuf,
    pub fileChunks: i64,
    pub damagedChunks: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct damagedVersionSummary {
    pub versionId: i64,
    pub versionChunks: i64,
    pub damagedChunks: i64,
    pub files: Vec<damagedFileSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct versionVerifyReport {
    pub versionId: i64,
    pub repoId: i64,
    pub checkedAt: instant,
    pub referencedChunkCount: i64,
    pub healthy: bool,
    pub issues: Vec<chunkIssueVO>,
    pub damagedFiles: Vec<damagedFileSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct repoVerifyReport {
    pub repoId: i64,
    pub checkedAt: instant,
    pub checkedVersionCount: i64,
    pub referencedChunkCount: i64,
    pub storedChunkCount: i64,
    pub healthy: bool,
    pub damagedVersions: Vec<i64>,
    pub issues: Vec<chunkIssueVO>,
    pub orphanChunks: Vec<String>,
    pub unprotectedChunks: Vec<String>,
    pub damagedVersionSummaries: Vec<damagedVersionSummary>,
}
