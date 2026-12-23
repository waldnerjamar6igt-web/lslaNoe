use crate::error::{error, result};

use super::model::{EffectiveInterval, TriggerKind};
use crate::module::autoBackup::constants::{
    CATCH_UP_THRESHOLD_MS, DEFAULT_DELAY_SECS, MAX_INTERVAL_SECS, MIN_INTERVAL_SECS,
};

pub fn validateIntervalSecs(secs: i64) -> result<()> {
    if secs < MIN_INTERVAL_SECS || secs > MAX_INTERVAL_SECS {
        Err(error::illegalArgumentOf(
            "自动备份间隔必须在 20 分钟到 30 天之间",
        ))
    } else {
        Ok(())
    }
}

pub fn computeNextRunAt(finishedAtMs: i64, intervalSecs: i64) -> i64 {
    finishedAtMs + intervalSecs * 1000
}

pub fn planDelayRunAt(nowMs: i64, regularNextRunAtMs: i64) -> Option<i64> {
    let delayMs = nowMs + DEFAULT_DELAY_SECS * 1000;
    if delayMs < regularNextRunAtMs {
        Some(delayMs)
    } else {
        None
    }
}

pub fn shouldSkipDelayForManualBackup(
    latestVersionTimeMs: Option<i64>,
    delayScheduledAtMs: i64,
) -> bool {
    latestVersionTimeMs.is_some_and(|t| t > delayScheduledAtMs)
}

pub fn resolveEffectiveInterval(overrideSecs: Option<i64>, globalSecs: i64) -> EffectiveInterval {
    match overrideSecs {
        Some(secs) => EffectiveInterval {
            secs,
            isOverride: true,
        },
        None => EffectiveInterval {
            secs: globalSecs,
            isOverride: false,
        },
    }
}

pub fn computeCatchUpTriggerKind(scheduledAtMs: i64, nowMs: i64) -> TriggerKind {
    if nowMs - scheduledAtMs > CATCH_UP_THRESHOLD_MS {
        TriggerKind::CatchUp
    } else {
        TriggerKind::Regular
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::autoBackup::constants::DEFAULT_GLOBAL_INTERVAL_SECS;

    #[test]
    fn validateIntervalSecsChecksBounds() {
        for secs in [-1, 0, 1199, 2_592_001] {
            assert!(validateIntervalSecs(secs).is_err(), "{secs} 应被拒绝");
        }
        for secs in [1200, 3600, 2_592_000] {
            assert!(validateIntervalSecs(secs).is_ok(), "{secs} 应通过");
        }
    }

    #[test]
    fn effectiveIntervalPrefersRepoOverride() {
        let effective = resolveEffectiveInterval(Some(1200), DEFAULT_GLOBAL_INTERVAL_SECS);
        assert_eq!(effective.secs, 1200);
        assert!(effective.isOverride);
        assert_eq!(computeNextRunAt(10_000, effective.secs), 1_210_000);

        let effective = resolveEffectiveInterval(None, DEFAULT_GLOBAL_INTERVAL_SECS);
        assert_eq!(effective.secs, DEFAULT_GLOBAL_INTERVAL_SECS);
        assert!(!effective.isOverride);
    }

    #[test]
    fn delayOnlyPlannedWhenMoreThanFiveMinutesBeforeRegular() {
        let nowMs = 1_000_000;
        assert_eq!(planDelayRunAt(nowMs, nowMs + 300_000), None);
        assert_eq!(planDelayRunAt(nowMs, nowMs + 299_999), None);
        assert_eq!(
            planDelayRunAt(nowMs, nowMs + 300_001),
            Some(nowMs + 300_000)
        );
    }

    #[test]
    fn manualBackupOnlySkipsDelayWhenVersionIsNewerThanSchedule() {
        let scheduledAtMs = 5_000;
        assert!(!shouldSkipDelayForManualBackup(None, scheduledAtMs));
        assert!(!shouldSkipDelayForManualBackup(
            Some(scheduledAtMs - 1),
            scheduledAtMs
        ));
        assert!(!shouldSkipDelayForManualBackup(
            Some(scheduledAtMs),
            scheduledAtMs
        ));
        assert!(shouldSkipDelayForManualBackup(
            Some(scheduledAtMs + 1),
            scheduledAtMs
        ));
    }

    #[test]
    fn catchUpRequiresMoreThanSixtySecondsOverdue() {
        let scheduledAtMs = 10_000;
        assert_eq!(
            computeCatchUpTriggerKind(scheduledAtMs, scheduledAtMs + CATCH_UP_THRESHOLD_MS),
            TriggerKind::Regular
        );
        assert_eq!(
            computeCatchUpTriggerKind(scheduledAtMs, scheduledAtMs + CATCH_UP_THRESHOLD_MS + 1),
            TriggerKind::CatchUp
        );
        assert_eq!(
            computeCatchUpTriggerKind(scheduledAtMs, scheduledAtMs - 1),
            TriggerKind::Regular
        );
    }
}
