use std::path::PathBuf;

use crate::module::Core::domain::repository::repo::pathStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Initial,
    Regular,
    Delay,
    CatchUp,
}

impl TriggerKind {
    pub fn asStr(&self) -> &'static str {
        match self {
            TriggerKind::Initial => "initial",
            TriggerKind::Regular => "regular",
            TriggerKind::Delay => "delay",
            TriggerKind::CatchUp => "catch_up",
        }
    }

    pub fn fromStr(s: &str) -> Option<Self> {
        match s {
            "initial" => Some(TriggerKind::Initial),
            "regular" => Some(TriggerKind::Regular),
            "delay" => Some(TriggerKind::Delay),
            "catch_up" => Some(TriggerKind::CatchUp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeKind {
    Success,
    SkippedUnreachable,
    SkippedConflict,
    SkippedDelayMerged,
    Failed,
}

impl OutcomeKind {
    pub fn asStr(&self) -> &'static str {
        match self {
            OutcomeKind::Success => "success",
            OutcomeKind::SkippedUnreachable => "skipped_unreachable",
            OutcomeKind::SkippedConflict => "skipped_conflict",
            OutcomeKind::SkippedDelayMerged => "skipped_delay_merged",
            OutcomeKind::Failed => "failed",
        }
    }

    pub fn fromStr(s: &str) -> Option<Self> {
        match s {
            "success" => Some(OutcomeKind::Success),
            "skipped_unreachable" => Some(OutcomeKind::SkippedUnreachable),
            "skipped_conflict" => Some(OutcomeKind::SkippedConflict),
            "skipped_delay_merged" => Some(OutcomeKind::SkippedDelayMerged),
            "failed" => Some(OutcomeKind::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleRecord {
    pub repoId: i64,
    pub intervalOverrideSecs: Option<i64>,
    pub enabled: bool,
    pub pausedBySystem: bool,
    pub resumeSnapshotEnabled: Option<bool>,
    pub nextRunAtMs: Option<i64>,
    pub delayRunAtMs: Option<i64>,
    pub delayScheduledAtMs: Option<i64>,
    pub runningSinceMs: Option<i64>,
    pub lastAttemptAtMs: Option<i64>,
    pub lastSuccessAtMs: Option<i64>,
    pub lastOutcome: Option<OutcomeKind>,
    pub lastMessage: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveInterval {
    pub secs: i64,
    pub isOverride: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoBackupStatusItem {
    pub repoId: i64,
    pub targetPath: Option<PathBuf>,
    pub pathStatus: pathStatus,
    pub enabled: bool,
    pub pausedBySystem: bool,
    pub effectiveIntervalSecs: i64,
    pub isIntervalOverride: bool,
    pub nextRunAtMs: Option<i64>,
    pub delayRunAtMs: Option<i64>,
    pub lastAttemptAtMs: Option<i64>,
    pub lastSuccessAtMs: Option<i64>,
    pub lastOutcome: Option<OutcomeKind>,
    pub lastMessage: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoBackupStatusReport {
    pub daemonRunning: bool,
    pub daemonPid: Option<i32>,
    pub daemonLastBeatAtMs: Option<i64>,
    pub globalIntervalSecs: i64,
    pub page: i32,
    pub size: i32,
    pub total: i32,
    pub items: Vec<AutoBackupStatusItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSummary {
    pub repoId: i64,
    pub triggerKind: TriggerKind,
    pub startedAtMs: i64,
    pub finishedAtMs: i64,
    pub outcome: OutcomeKind,
    pub versionId: Option<i64>,
    pub message: Option<String>,
}
