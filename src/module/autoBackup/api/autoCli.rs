use std::path::Path;

use chrono::{DateTime, Utc};

use crate::error::{error, result};
use crate::module::autoBackup::applicationService::coreGateway::CoreGateway;
use crate::module::autoBackup::applicationService::{scheduleService, statusQuery};
use crate::module::autoBackup::constants::{MAX_INTERVAL_SECS, MIN_INTERVAL_SECS};
use crate::module::autoBackup::domain::model::{AutoBackupStatusReport, OutcomeKind, RunSummary};
use crate::module::autoBackup::domain::rule::{resolveEffectiveInterval, validateIntervalSecs};
use crate::module::autoBackup::Infru::sqlite::store::AutoBackupStore;
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::Infru::system::time;

const MIN_INTERVAL_MINUTES: i64 = MIN_INTERVAL_SECS / 60;
const MAX_INTERVAL_MINUTES: i64 = MAX_INTERVAL_SECS / 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoCommand {
    Status {
        repoId: Option<i64>,
        page: i32,
        size: i32,
    },
    Enable {
        repoId: i64,
    },
    Disable {
        repoId: i64,
    },
    SetInterval {
        repoId: i64,
        minutes: i64,
    },
    ResetInterval {
        repoId: i64,
    },
    SetGlobalInterval {
        minutes: i64,
    },
    Help,
}

fn parseIntervalMinutes(token: &str) -> result<i64> {
    let minutes = token.parse::<i64>().map_err(|_| {
        error::illegalArgumentOf(format!(
            "自动备份间隔必须是 {MIN_INTERVAL_MINUTES} 到 {MAX_INTERVAL_MINUTES} 之间的整数分钟"
        ))
    })?;
    if minutes < MIN_INTERVAL_MINUTES || minutes > MAX_INTERVAL_MINUTES {
        return Err(error::illegalArgumentOf(
            "自动备份间隔必须在 20 分钟到 30 天之间",
        ));
    }
    Ok(minutes)
}

fn intervalSecsFromMinutes(minutes: i64) -> result<i64> {
    let secs = minutes
        .checked_mul(60)
        .ok_or_else(|| error::illegalArgumentOf("自动备份间隔必须在 20 分钟到 30 天之间"))?;
    validateIntervalSecs(secs)?;
    Ok(secs)
}

fn parsePositiveId(token: &str, label: &str) -> result<i64> {
    let id = token
        .parse::<i64>()
        .map_err(|_| error::illegalArgumentOf(format!("{label} 必须是正整数")))?;
    if id < 1 {
        return Err(error::illegalArgumentOf(format!("{label} 必须是正整数")));
    }
    Ok(id)
}

fn parsePositiveI32(token: &str, label: &str) -> result<i32> {
    let value = token
        .parse::<i32>()
        .map_err(|_| error::illegalArgumentOf(format!("{label} 必须是正整数")))?;
    if value < 1 {
        return Err(error::illegalArgumentOf(format!("{label} 必须是正整数")));
    }
    Ok(value)
}

fn parseSingleId(tokens: &[String], usage: &str, label: &str) -> result<i64> {
    if tokens.len() != 1 {
        return Err(error::illegalArgumentOf(format!("用法: {usage}")));
    }
    parsePositiveId(&tokens[0], label)
}

fn parseStatusCommand(tokens: &[String]) -> result<AutoCommand> {
    let mut repoId: Option<i64> = None;
    let mut page: Option<i32> = None;
    let mut size: Option<i32> = None;
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if token == "--page" || token == "--size" {
            index += 1;
            let value = tokens
                .get(index)
                .ok_or_else(|| error::illegalArgumentOf(format!("{token} 缺少数值")))?;
            let parsed = parsePositiveI32(value, token)?;
            if token == "--page" {
                if page.is_some() {
                    return Err(error::illegalArgumentOf("重复的 --page 选项"));
                }
                page = Some(parsed);
            } else {
                if size.is_some() {
                    return Err(error::illegalArgumentOf("重复的 --size 选项"));
                }
                size = Some(parsed);
            }
        } else if token.starts_with('-') {
            return Err(error::illegalArgumentOf(format!("未知选项: {token}")));
        } else {
            if repoId.is_some() {
                return Err(error::illegalArgumentOf("多余的位置参数"));
            }
            repoId = Some(parsePositiveId(token, "repoId")?);
        }
        index += 1;
    }
    if repoId.is_some() && (page.is_some() || size.is_some()) {
        return Err(error::illegalArgumentOf(
            "指定 repoId 时不能同时使用 --page/--size",
        ));
    }
    Ok(AutoCommand::Status {
        repoId,
        page: page.unwrap_or(1),
        size: size.unwrap_or(20),
    })
}

pub fn parseAutoCommand(args: &[String]) -> result<AutoCommand> {
    if args.first().map(String::as_str) != Some("auto") {
        return Err(error::illegalArgumentOf("非法参数: 应为 auto 命令"));
    }
    let rest = &args[1..];
    let Some(subcommand) = rest.first().map(String::as_str) else {
        return Ok(AutoCommand::Help);
    };
    match subcommand {
        "help" | "--help" | "-h" => {
            if rest.len() != 1 {
                return Err(error::illegalArgumentOf("auto help 不接受额外参数"));
            }
            Ok(AutoCommand::Help)
        }
        "status" => parseStatusCommand(&rest[1..]),
        "enable" => Ok(AutoCommand::Enable {
            repoId: parseSingleId(&rest[1..], "auto enable <repoId>", "repoId")?,
        }),
        "disable" => Ok(AutoCommand::Disable {
            repoId: parseSingleId(&rest[1..], "auto disable <repoId>", "repoId")?,
        }),
        "set-interval" => {
            if rest.len() != 3 {
                return Err(error::illegalArgumentOf(
                    "用法: auto set-interval <repoId> <minutes>",
                ));
            }
            let repoId = parsePositiveId(&rest[1], "repoId")?;
            let minutes = parseIntervalMinutes(&rest[2])?;
            Ok(AutoCommand::SetInterval { repoId, minutes })
        }
        "reset-interval" => Ok(AutoCommand::ResetInterval {
            repoId: parseSingleId(&rest[1..], "auto reset-interval <repoId>", "repoId")?,
        }),
        "set-global-interval" => {
            if rest.len() != 2 {
                return Err(error::illegalArgumentOf(
                    "用法: auto set-global-interval <minutes>",
                ));
            }
            let minutes = parseIntervalMinutes(&rest[1])?;
            Ok(AutoCommand::SetGlobalInterval { minutes })
        }
        other => Err(error::illegalArgumentOf(format!(
            "未知 auto 子命令: {other}"
        ))),
    }
}

pub fn parseGenerateOptions(args: &[String]) -> result<(Vec<String>, Option<i64>, bool)> {
    if args.len() < 3 || args[0] != "repo" || args[1] != "generate" {
        return Err(error::illegalArgumentOf(
            "用法: repo generate <targetPath> [--interval <minutes>] [--no-auto]",
        ));
    }
    let mut targetPath: Option<String> = None;
    let mut intervalSecsOpt: Option<i64> = None;
    let mut noAuto = false;
    let mut index = 2;
    while index < args.len() {
        let token = args[index].as_str();
        match token {
            "--interval" => {
                if intervalSecsOpt.is_some() {
                    return Err(error::illegalArgumentOf("重复的 --interval 选项"));
                }
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| error::illegalArgumentOf("--interval 缺少分钟数"))?;
                let minutes = parseIntervalMinutes(value)?;
                intervalSecsOpt = Some(minutes * 60);
            }
            "--no-auto" => {
                if noAuto {
                    return Err(error::illegalArgumentOf("重复的 --no-auto 选项"));
                }
                noAuto = true;
            }
            _ if token.starts_with('-') => {
                return Err(error::illegalArgumentOf(format!("未知选项: {token}")));
            }
            _ => {
                if targetPath.is_some() {
                    return Err(error::illegalArgumentOf("多余的位置参数"));
                }
                targetPath = Some(token.to_string());
            }
        }
        index += 1;
    }
    let Some(targetPath) = targetPath else {
        return Err(error::illegalArgumentOf("缺少 targetPath 参数"));
    };
    Ok((
        vec!["repo".to_string(), "generate".to_string(), targetPath],
        intervalSecsOpt,
        !noAuto,
    ))
}

fn formatMs(ms: Option<i64>, noneText: &str) -> String {
    match ms.and_then(DateTime::<Utc>::from_timestamp_millis) {
        Some(instant) => time::formatLocal(instant),
        None => noneText.to_string(),
    }
}

fn outcomeText(outcome: OutcomeKind) -> &'static str {
    match outcome {
        OutcomeKind::Success => "成功",
        OutcomeKind::SkippedUnreachable => "跳过 (目标路径不可达)",
        OutcomeKind::SkippedConflict => "跳过 (操作冲突)",
        OutcomeKind::SkippedDelayMerged => "跳过 (延迟窗口内已有手动备份)",
        OutcomeKind::Failed => "失败",
    }
}

fn pathText(status: pathStatus) -> &'static str {
    match status {
        pathStatus::reachable => "可达",
        pathStatus::unreachable => "不可达",
    }
}

fn switchText(enabled: bool, pausedBySystem: bool) -> &'static str {
    if enabled {
        "启用"
    } else if pausedBySystem {
        "停用 (因路径不可达暂停)"
    } else {
        "停用"
    }
}

fn intervalText(secs: i64, isOverride: bool) -> String {
    if isOverride {
        format!("单独间隔 {} 分钟", secs / 60)
    } else {
        format!("跟随全局默认 {} 分钟", secs / 60)
    }
}

pub fn helpLines() -> Vec<String> {
    vec![
        "lslaNoe auto 自动备份命令帮助".to_string(),
        "  auto status [repoId] [--page N] [--size M]        查看自动备份状态".to_string(),
        "  auto enable <repoId>                              启用自动备份".to_string(),
        "  auto disable <repoId>                             停用自动备份".to_string(),
        "  auto set-interval <repoId> <minutes>              设置单仓库间隔（20..43200 分钟）"
            .to_string(),
        "  auto reset-interval <repoId>                      清除单仓库间隔，恢复跟随全局默认"
            .to_string(),
        "  auto set-global-interval <minutes>                设置全局默认间隔（20..43200 分钟）"
            .to_string(),
        "  auto help                                         显示本帮助".to_string(),
        "  repo generate <targetPath> [--interval <minutes>] [--no-auto]".to_string(),
        "      --interval <minutes>  指定该仓库初始自动备份间隔（20..43200 分钟）".to_string(),
        "      --no-auto             创建时不开启自动备份（仍执行首次基线备份）".to_string(),
    ]
}

pub fn formatStatusReport(report: &AutoBackupStatusReport) -> Vec<String> {
    let mut lines = Vec::new();
    let daemonText = if report.daemonRunning {
        let base = match report.daemonPid {
            Some(pid) => format!("运行中 (pid={pid})"),
            None => "运行中".to_string(),
        };
        match report
            .daemonLastBeatAtMs
            .and_then(DateTime::<Utc>::from_timestamp_millis)
        {
            Some(instant) => format!("{base}, 最近心跳={}", time::formatLocal(instant)),
            None => base,
        }
    } else {
        "未运行（当前不会自动执行定时备份）".to_string()
    };
    lines.push(format!("后台运行状态: {daemonText}"));
    lines.push(format!(
        "全局默认间隔: {} 分钟",
        report.globalIntervalSecs / 60
    ));
    let size = report.size.max(1);
    let totalPages = ((report.total + size - 1) / size).max(1);
    lines.push(format!(
        "分页: 第 {}/{} 页，共 {} 个仓库 (page={}, size={})",
        report.page, totalPages, report.total, report.page, report.size
    ));
    for item in &report.items {
        let path = item
            .targetPath
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "(未知)".to_string());
        lines.push(format!("  repoId={}  路径={}", item.repoId, path));
        lines.push(format!(
            "    开关: {} ({})    路径状态: {}",
            switchText(item.enabled, item.pausedBySystem),
            intervalText(item.effectiveIntervalSecs, item.isIntervalOverride),
            pathText(item.pathStatus)
        ));
        let resultText = match item.lastOutcome {
            Some(outcome) => match item.lastMessage.as_deref().filter(|m| !m.is_empty()) {
                Some(message) => format!("{} ({message})", outcomeText(outcome)),
                None => outcomeText(outcome).to_string(),
            },
            None => "无".to_string(),
        };
        lines.push(format!(
            "    上次尝试: {}  最近结果: {}",
            formatMs(item.lastAttemptAtMs, "无"),
            resultText
        ));
        lines.push(format!(
            "    上次成功: {}  下次触发: {}  延迟补备份: {}",
            formatMs(item.lastSuccessAtMs, "无"),
            formatMs(item.nextRunAtMs, "未排期"),
            formatMs(item.delayRunAtMs, "无")
        ));
    }
    lines
}

pub fn formatRunSummary(
    summary: &RunSummary,
    store: &AutoBackupStore,
    repoId: i64,
) -> result<Vec<String>> {
    let baseline = match summary.outcome {
        OutcomeKind::Success => format!(
            "自动备份基线: 成功 (版本 {})",
            summary
                .versionId
                .map(|versionId| versionId.to_string())
                .unwrap_or_else(|| "未知".to_string())
        ),
        outcome => {
            let mut line = format!("警告: 自动备份基线: {}", outcomeText(outcome));
            if let Some(message) = summary.message.as_deref().filter(|m| !m.is_empty()) {
                line.push_str(&format!("，{message}"));
            }
            line
        }
    };
    let schedule = store.getSchedule(repoId)?;
    let globalIntervalSecs = store.getGlobalIntervalSecs()?;
    let effective = resolveEffectiveInterval(
        schedule
            .as_ref()
            .and_then(|record| record.intervalOverrideSecs),
        globalIntervalSecs,
    );
    let config = format!(
        "自动备份配置: repoId={repoId}, 开关={}, 生效间隔={}, 下次触发={}, 延迟补备份={}",
        switchText(
            schedule.as_ref().is_some_and(|record| record.enabled),
            schedule
                .as_ref()
                .is_some_and(|record| record.pausedBySystem)
        ),
        intervalText(effective.secs, effective.isOverride),
        formatMs(
            schedule.as_ref().and_then(|record| record.nextRunAtMs),
            "未排期"
        ),
        formatMs(
            schedule.as_ref().and_then(|record| record.delayRunAtMs),
            "无"
        )
    );
    Ok(vec![baseline, config])
}

pub fn runAutoCommand(
    cmd: AutoCommand,
    store: &AutoBackupStore,
    gateway: &mut CoreGateway,
    lockPath: &Path,
) -> result<Vec<String>> {
    let nowMs = time::now().timestamp_millis();
    match &cmd {
        AutoCommand::SetInterval { minutes, .. } => {
            let _ = intervalSecsFromMinutes(*minutes)?;
        }
        AutoCommand::SetGlobalInterval { minutes } => {
            let _ = intervalSecsFromMinutes(*minutes)?;
        }
        AutoCommand::Status {
            repoId: Some(_),
            page,
            size,
        } if *page != 1 || *size != 20 => {
            return Err(error::illegalArgumentOf(
                "指定 repoId 时不能同时使用 --page/--size",
            ));
        }
        _ => {}
    }
    if !matches!(&cmd, AutoCommand::Status { .. } | AutoCommand::Help) {
        scheduleService::ensureRegisteredRepos(store, gateway, nowMs)?;
    }
    match cmd {
        AutoCommand::Status {
            repoId: Some(repoId),
            ..
        } => {
            let report = statusQuery::queryRepoAutoBackupStatus(store, gateway, lockPath, repoId)?;
            Ok(formatStatusReport(&report))
        }
        AutoCommand::Status {
            repoId: None,
            page,
            size,
        } => {
            let report = statusQuery::queryAutoBackupStatus(store, gateway, lockPath, page, size)?;
            Ok(formatStatusReport(&report))
        }
        AutoCommand::Enable { repoId } => {
            let nextRunAtMs = scheduleService::enableAutoBackup(store, gateway, repoId, nowMs)?;
            Ok(vec![format!(
                "自动备份已启用 : repoId={repoId}, 下次触发={}",
                formatMs(Some(nextRunAtMs), "未排期")
            )])
        }
        AutoCommand::Disable { repoId } => {
            scheduleService::disableAutoBackup(store, gateway, repoId, nowMs)?;
            Ok(vec![format!("自动备份已停用 : repoId={repoId}")])
        }
        AutoCommand::SetInterval { repoId, minutes } => {
            let secs = intervalSecsFromMinutes(minutes)?;
            scheduleService::setRepoInterval(store, gateway, repoId, secs, nowMs)?;
            Ok(vec![format!(
                "已设置自动备份间隔 : repoId={repoId}, 间隔={minutes} 分钟"
            )])
        }
        AutoCommand::ResetInterval { repoId } => {
            scheduleService::clearRepoInterval(store, gateway, repoId, nowMs)?;
            Ok(vec![format!(
                "已清除单独间隔 : repoId={repoId}, 恢复跟随全局默认间隔"
            )])
        }
        AutoCommand::SetGlobalInterval { minutes } => {
            let secs = intervalSecsFromMinutes(minutes)?;
            scheduleService::setGlobalInterval(store, secs, nowMs)?;
            Ok(vec![format!("已设置全局默认间隔 : {minutes} 分钟")])
        }
        AutoCommand::Help => Ok(helpLines()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module::autoBackup::domain::model::AutoBackupStatusItem;

    fn argv(tokens: &[&str]) -> Vec<String> {
        tokens.iter().map(|token| token.to_string()).collect()
    }

    #[test]
    fn parseAutoCommandCoversEverySubcommand() {
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "status"])).unwrap(),
            AutoCommand::Status {
                repoId: None,
                page: 1,
                size: 20
            }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "status", "--size", "10", "--page", "2"])).unwrap(),
            AutoCommand::Status {
                repoId: None,
                page: 2,
                size: 10
            }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "status", "3"])).unwrap(),
            AutoCommand::Status {
                repoId: Some(3),
                page: 1,
                size: 20
            }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "--help"])).unwrap(),
            AutoCommand::Help
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "enable", "1"])).unwrap(),
            AutoCommand::Enable { repoId: 1 }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "disable", "1"])).unwrap(),
            AutoCommand::Disable { repoId: 1 }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "set-interval", "1", "30"])).unwrap(),
            AutoCommand::SetInterval {
                repoId: 1,
                minutes: 30
            }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "reset-interval", "1"])).unwrap(),
            AutoCommand::ResetInterval { repoId: 1 }
        );
        assert_eq!(
            parseAutoCommand(&argv(&["auto", "set-global-interval", "45"])).unwrap(),
            AutoCommand::SetGlobalInterval { minutes: 45 }
        );
    }

    #[test]
    fn parseAutoCommandRejectsInvalidArguments() {
        for tokens in [
            vec!["auto", "status", "1", "--page", "2"],
            vec!["auto", "status", "--page", "0"],
            vec!["auto", "status", "--size", "abc"],
            vec!["auto", "status", "--unknown"],
            vec!["auto", "status", "1", "2"],
            vec!["auto", "set-global-interval", "19"],
            vec!["auto", "set-global-interval", "43201"],
            vec!["auto", "set-interval", "1", "notANumber"],
            vec!["auto", "enable"],
            vec!["auto", "unknown"],
        ] {
            assert!(
                parseAutoCommand(&argv(&tokens)).is_err(),
                "{tokens:?} 应被拒绝"
            );
        }
    }

    #[test]
    fn parseGenerateOptionsStripsOptionsInAnyOrder() {
        assert_eq!(
            parseGenerateOptions(&argv(&[
                "repo",
                "generate",
                "/tmp/target",
                "--interval",
                "30",
                "--no-auto"
            ]))
            .unwrap(),
            (
                argv(&["repo", "generate", "/tmp/target"]),
                Some(1800),
                false
            )
        );
        assert_eq!(
            parseGenerateOptions(&argv(&[
                "repo",
                "generate",
                "--no-auto",
                "--interval",
                "20",
                "/tmp/target"
            ]))
            .unwrap(),
            (
                argv(&["repo", "generate", "/tmp/target"]),
                Some(1200),
                false
            )
        );
        assert_eq!(
            parseGenerateOptions(&argv(&["repo", "generate", "/tmp/target"])).unwrap(),
            (argv(&["repo", "generate", "/tmp/target"]), None, true)
        );
        for tokens in [
            vec!["repo", "generate", "/tmp/target", "--interval", "19"],
            vec![
                "repo",
                "generate",
                "/tmp/target",
                "--interval",
                "30",
                "--interval",
                "40",
            ],
            vec!["repo", "generate", "/tmp/target", "--no-auto", "--no-auto"],
            vec!["repo", "generate", "/tmp/target", "--interval"],
            vec!["repo", "generate", "/tmp/target", "--other"],
            vec!["repo", "generate", "/tmp/target", "/tmp/other"],
            vec!["repo", "generate", "--no-auto"],
        ] {
            assert!(
                parseGenerateOptions(&argv(&tokens)).is_err(),
                "{tokens:?} 应被拒绝"
            );
        }
    }

    #[test]
    fn formatStatusReportCoversRequiredFields() {
        let report = AutoBackupStatusReport {
            daemonRunning: true,
            daemonPid: Some(12345),
            daemonLastBeatAtMs: Some(1_700_000_000_000),
            globalIntervalSecs: 3600,
            page: 1,
            size: 20,
            total: 2,
            items: vec![AutoBackupStatusItem {
                repoId: 1,
                targetPath: Some("/home/xana/docs".into()),
                pathStatus: pathStatus::reachable,
                enabled: true,
                pausedBySystem: false,
                effectiveIntervalSecs: 1800,
                isIntervalOverride: true,
                nextRunAtMs: Some(1_700_000_000_000),
                delayRunAtMs: None,
                lastAttemptAtMs: Some(1_700_000_000_000),
                lastSuccessAtMs: Some(1_700_000_000_000),
                lastOutcome: Some(OutcomeKind::Success),
                lastMessage: None,
            }],
        };
        let text = formatStatusReport(&report).join("\n");
        assert!(text.contains("后台运行状态: 运行中 (pid=12345)"));
        assert!(text.contains("全局默认间隔: 60 分钟"));
        assert!(text.contains("分页: 第 1/1 页，共 2 个仓库 (page=1, size=20)"));
        assert!(text.contains("开关: 启用 (单独间隔 30 分钟)"));
        assert!(text.contains("路径状态: 可达"));
        assert!(text.contains("最近结果: 成功"));
        assert!(text.contains("延迟补备份: 无"));
    }
}
