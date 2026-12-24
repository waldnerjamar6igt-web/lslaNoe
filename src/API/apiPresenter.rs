// API 层文本呈现器：把统一响应排成终端可打印的文本行。
//
// 它是模块级自由函数集合，不写终端、不判断业务；CLI 前端与 Shell 指令可直接逐行打印，
// 也可以不调用本呈现器，直接读取 apiResponse 的结构化字段自行渲染。
// 查询侧复用 queryService 模块的格式化自由函数，保持与核心既有呈现口径一致。

use super::apiError;
use super::apiResponse;
use super::apiResult;
use super::versionDiff;
use crate::module::Core::applicationService::queryService::{
    formatRepoDetail, formatRepoStats, formatRepoVerify, formatRepos, formatVersionDetail,
    formatVersionVerify, formatVersions,
};
use crate::module::Core::Infru::system::time::formatLocal;

/* 把成功响应排成文本行。 */
pub fn render(response: &apiResponse) -> Vec<String> {
    match response {
        apiResponse::help(lines) => lines.clone(),
        apiResponse::repoCreated(created) => {
            let targetPath = created
                .targetPath
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "(未初始化)".to_string());
            let mut lines = vec![format!(
                "仓库已创建 : repoId={}, targetPath={}, pathStatus={}, generateTime={}",
                created.repoId,
                targetPath,
                created.pathStatus.name(),
                formatLocal(created.generateTime)
            )];
            lines.extend(created.autoBackupLines.iter().cloned());
            lines
        }
        apiResponse::versionBackedUp(backedUp) => vec![format!(
            "备份完成 : repoId={}, versionId={}",
            backedUp.repoId, backedUp.versionId
        )],
        apiResponse::versionRestored(restored) => vec![format!(
            "还原完成 : versionId={}, targetPath={}",
            restored.versionId,
            restored.targetPath.display()
        )],
        apiResponse::versionRemoved(removed) => {
            vec![format!("版本已删除 : versionId={}", removed.versionId)]
        }
        apiResponse::repoRemoved(removed) => {
            vec![format!("仓库已删除 : repoId={}", removed.repoId)]
        }
        apiResponse::repoPathStatusMaintained(maintained) => vec![format!(
            "路径状态检查完成 : repoId={}, change={}",
            maintained.repoId, maintained.change
        )],
        apiResponse::reposListed(repos) => formatRepos(repos),
        apiResponse::repoFetched(detail) => formatRepoDetail(detail),
        apiResponse::versionsListed(page) => formatVersions(page),
        apiResponse::versionFetched(detail) => formatVersionDetail(detail),
        apiResponse::repoStatsFetched(stats) => formatRepoStats(stats),
        apiResponse::versionDiffed(diff) => formatVersionDiff(diff),
        apiResponse::versionVerified(report) => formatVersionVerify(report),
        apiResponse::repoVerified(report) => formatRepoVerify(report),
        apiResponse::autoCommandResult(lines) => lines.clone(),
    }
}

/* 把执行结果排成文本行：成功走 render，失败走稳定错误码 + 消息。 */
pub fn renderResult(result: &apiResult<apiResponse>) -> Vec<String> {
    match result {
        Ok(response) => render(response),
        Err(error) => renderError(error),
    }
}

/* 把统一错误排成一行。 */
pub fn renderError(error: &apiError) -> Vec<String> {
    vec![format!("错误 [{}] : {}", error.code.name(), error.message)]
}

fn formatVersionDiff(diff: &versionDiff) -> Vec<String> {
    let summary = &diff.summary;
    let delta = &diff.chunkDelta;
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("版本对比 : repoId={}", diff.repoId));
    lines.push(format!(
        "文件总账 : 新增={}, 删除={}, 搬家={}, 改名={}, 换目录={}, 内容变化={}, 属性变化={}, 未变={}",
        summary.added,
        summary.removed,
        summary.moved,
        summary.renamed,
        summary.relocated,
        summary.contentChanged,
        summary.metadataChanged,
        summary.unchanged
    ));
    lines.push(format!(
        "字节总账 : 新增={}, 删除={}, 修改={}",
        summary.bytesAdded, summary.bytesRemoved, summary.bytesModified
    ));
    lines.push(format!(
        "chunk 总账 : 前={}, 后={}, 共用={}, 仅前={}, 仅后={}",
        delta.chunksBefore,
        delta.chunksAfter,
        delta.sharedChunks,
        delta.onlyInBefore,
        delta.onlyInAfter
    ));
    for file in &diff.files {
        lines.push(format!(
            "  文件 {:?} {}",
            file.operation,
            file.path.display()
        ));
        if !file.explanation.is_empty() {
            lines.push(format!("    说明 : {}", file.explanation));
        }
    }
    for folder in &diff.folders {
        lines.push(format!(
            "  目录 {:?} {}",
            folder.kind,
            folder.path.display()
        ));
    }
    for note in &diff.notes {
        lines.push(format!("  注 : {note}"));
    }
    lines
}
