// 组件释意 :
//    把查询结果**排成给人看的文字** .
//    它是一组纯自由函数 : 无状态 , 不持有任何东西 , 也不知道终端在哪里 .
//
//    **它为什么与 QueryService 分开** :
//    QueryService 的职责是"取什么、怎么排" ,
//    本类的职责是"怎么写得让人一眼看懂" ——
//    两件事的变化原因不同 ( 换界面 , 换列宽 , 换语言 ) ,
//    合在一起就会让"多显示一列"变成"改查询层" .
//    原话 : "本组件只做编排 , 不做终端输出" —— 故输出落在这里 .
//
// 影射的数据 :
//    无 .
//
// 拥有的状态 :
//    无 ( 全部为自由函数 ) .
//
// 职责和边界 :
//    1. **只做格式化** : 输入记录 , 输出字符串行 , 不查任何东西 .
//    2. **不写终端** : 它返回行 , 由调用方决定印到哪里 ( 控制台 / 日志 / 测试断言 ) .
//       这样同一份格式化逻辑可以在测试里被断言 , 而不必去截获标准输出 .
//    3. 边界 : 不排序 , 不汇总 , 不判断 — 顺序由 QueryService 决定 .
//
// 一致性 :
//    竞写 : 无 . 纯函数 , 不触碰任何共享状态 .
//    原子性 : 不涉及 .
//
// 职责实现 :
//        把仓库摘要列表排成一行一条 .
//
//
// 一致性 : 竞写无 ; 原子性不适用 .
//
// 职责实现 :
//        把一个仓库的详情排成若干行 .
//
//
// 一致性 : 竞写无 ; 原子性不适用 .
//
// 职责实现 :
//        把一页版本摘要排成一行一条 , 末行给出分页信息 .
//
//
// 一致性 : 竞写无 ; 原子性不适用 .
//
// 职责实现 :
//        把一个版本的内容详情排成"树 + 文件表" .
//
//
// 一致性 : 竞写无 ; 原子性不适用 .
//
// 职责实现 :
//        把仓库统计排成若干行 , 并且**必须把"不是磁盘实占"写在结果里** .
//
//
// 一致性 : 竞写无 ; 原子性不适用 .
//
// 职责 : 只取相对路径的末段 —— 缩进已经表达了层级 ,
//       再写一遍全路径会让树读起来像列表 .

use crate::module::Core::applicationService::queryService::damagedFileSummary;
use crate::module::Core::applicationService::queryService::folderNodeView;
use crate::module::Core::applicationService::queryService::page;
use crate::module::Core::applicationService::queryService::repoDetail;
use crate::module::Core::applicationService::queryService::repoStats;
use crate::module::Core::applicationService::queryService::repoSummary;
use crate::module::Core::applicationService::queryService::repoVerifyReport;
use crate::module::Core::applicationService::queryService::versionDetail;
use crate::module::Core::applicationService::queryService::versionSummary;
use crate::module::Core::applicationService::queryService::versionVerifyReport;
use crate::module::Core::Infru::system::pathUtil::lastSegmentOrRoot;
use crate::module::Core::Infru::system::time::formatLocal;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    把查询结果**排成给人看的文字**。
    全部为模块级自由函数：无状态，不持有任何东西，也不知道终端在哪里。

    只做格式化；不写终端；不排序、不汇总、不判断 —— 顺序由 QueryService 决定。
*/

/* 职责实现 :
    把仓库摘要列表排成一行一条。
*/
pub fn formatRepos(repos: &[repoSummary]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::with_capacity(repos.len() + 1);
    lines.push("repoId  版本数  路径状态       形态        备份目标".to_string());
    for repo in repos {
        lines.push(format!(
            "{:<6}  {:<6}  {:<12}  {:<10}  {}",
            repo.repoId,
            repo.versionCount,
            repo.pathStatus.name(),
            repo.repoType.as_deref().unwrap_or("-"),
            repo.targetPath
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "(未初始化)".to_string())
        ));
    }
    if repos.is_empty() {
        lines.push("(还没有任何仓库)".to_string());
    }
    lines
}

/* 职责实现 :
    把一个仓库的详情排成若干行。
*/
pub fn formatRepoDetail(detail: &repoDetail) -> Vec<String> {
    let mut lines = formatRepos(std::slice::from_ref(&detail.summary));
    lines.push(format!("版本数      : {}", detail.versionCount));
    lines.push(format!(
        "最早备份    : {}",
        time(detail.earliestVersionTime)
    ));
    lines.push(format!("最晚备份    : {}", time(detail.latestVersionTime)));
    lines
}

/* 职责实现 :
    把一页版本摘要排成一行一条，末行给出分页信息。
*/
pub fn formatVersions(page: &page<versionSummary>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::with_capacity(page.items.len() + 2);
    lines.push("versionId  备份时刻             备份目标".to_string());
    for version in &page.items {
        lines.push(format!(
            "{:<10}  {:<19}  {}",
            version.versionId,
            time(Some(version.generateTime)),
            version.targetPath.to_string_lossy()
        ));
    }
    if page.items.is_empty() {
        lines.push("(本页没有版本)".to_string());
    }
    lines.push(format!(
        "第 {} / {} 页 , 共 {} 个版本 , 本页 {} 条",
        page.page,
        page.totalPages().max(1),
        page.total,
        page.items.len()
    ));
    lines
}

/* 职责实现 :
    把一个版本的内容详情排成"树 + 文件表"。
*/
pub fn formatVersionDetail(detail: &versionDetail) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "版本 {}  备份时刻 {}",
        detail.summary.versionId,
        time(Some(detail.summary.generateTime))
    ));
    lines.push(format!(
        "文件夹结构 : {}",
        if detail.folderTree.is_none() {
            "(单文件备份 , 无目录树)"
        } else {
            ""
        }
    ));
    if let Some(tree) = &detail.folderTree {
        walk(tree, 1, &mut lines);
    }
    lines.push(format!(
        "文件 ({} 个 , 共 {} 字节) :",
        detail.files.len(),
        detail.totalBytes
    ));
    for file in &detail.files {
        lines.push(format!(
            "  {:<12}  {}",
            file.size,
            if file.relativePath.is_empty() {
                "(根 , 单文件)".to_string()
            } else {
                file.relativePath.clone()
            }
        ));
    }
    lines
}

/* 职责实现 :
    把仓库统计排成若干行，并且**必须把"不是磁盘实占"写在结果里**。
*/
pub fn formatRepoStats(stats: &repoStats) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("仓库        : {}", stats.repoId));
    lines.push(format!("版本数      : {}", stats.versionCount));
    lines.push(format!("文件总条数  : {}", stats.fileCount));
    lines.push(format!(
        "逻辑总字节  : {} ( 各版本各自那份相加 )",
        stats.logicalBytes
    ));
    lines.push(format!("最大单版字节: {}", stats.largestVersionBytes));
    lines.push(format!(
        "多版重叠路径: {} 条 ( 被一个以上版本备份过 )",
        stats.multiVersionPaths
    ));
    lines.push(
        "注 : 以上是**逻辑量** , 不是磁盘实占 . 实占要看 chunk 去重之后库里存了多少 ,".to_string(),
    );
    lines.push("     那需要 chunk 侧清单 , 本查询拿不到 .".to_string());
    lines
}

/* 职责实现 :
    把版本检验报告排成结构化文本。
*/
pub fn formatVersionVerify(report: &versionVerifyReport) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.push("{".to_string());
    lines.push(format!(
        "  versionId: {}  repoId: {}  checked",
        report.versionId, report.repoId
    ));
    lines.push(format!(
        "  status: {}",
        if report.healthy { "healthy" } else { "damaged" }
    ));
    lines.push(format!(
        "  versionChunks: {}  damagedChunks: {}",
        report.referencedChunkCount,
        report.issues.len()
    ));
    if report.damagedFiles.is_empty() {
        lines.push("  files: {}".to_string());
    } else {
        lines.push("  files: {".to_string());
        pushDamagedFiles(&mut lines, &report.damagedFiles, "    ");
        lines.push("  }".to_string());
    }
    lines.push("}".to_string());
    lines
}

/* 职责实现 :
    把仓库检验报告排成结构化文本。
*/
pub fn formatRepoVerify(report: &repoVerifyReport) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.push("{".to_string());
    lines.push(format!("  repoId: {}", report.repoId));
    lines.push("  checked".to_string());
    lines.push(format!(
        "  status: {}",
        if report.healthy { "healthy" } else { "damaged" }
    ));
    lines.push(format!(
        "  versions: {}  damagedVersions: {}",
        report.checkedVersionCount,
        report.damagedVersions.len()
    ));
    lines.push(format!(
        "  repoChunks: {}  damagedChunks: {}",
        report.referencedChunkCount,
        report.issues.len()
    ));
    if report.damagedVersionSummaries.is_empty() {
        lines.push("  versions: {}".to_string());
    } else {
        lines.push("  versions: {".to_string());
        for version in &report.damagedVersionSummaries {
            lines.push(format!(
                "    versionId: {}  versionChunks: {}  damagedChunks: {}",
                version.versionId, version.versionChunks, version.damagedChunks
            ));
            if version.files.is_empty() {
                lines.push("    files: {}".to_string());
            } else {
                lines.push("    files: {".to_string());
                pushDamagedFiles(&mut lines, &version.files, "      ");
                lines.push("    }".to_string());
            }
        }
        lines.push("  }".to_string());
    }
    lines.push("}".to_string());
    lines
}

fn pushDamagedFiles(lines: &mut Vec<String>, files: &[damagedFileSummary], indent: &str) {
    for file in files {
        let relativePath = if file.relativePath.as_os_str().is_empty() {
            "(根)".to_string()
        } else {
            file.relativePath.to_string_lossy().into_owned()
        };
        lines.push(format!(
            "{indent}file: {relativePath}  fileChunks: {}  damagedChunks: {}",
            file.fileChunks, file.damagedChunks
        ));
    }
}

fn walk(node: &folderNodeView, depth: usize, lines: &mut Vec<String>) {
    let indent = "  ".repeat(depth);
    lines.push(format!("{}{}/", indent, name(node)));
    for child in &node.children {
        walk(child, depth + 1, lines);
    }
}

/* 职责 : 只取相对路径的末段 —— 缩进已经表达了层级。 */
fn name(node: &folderNodeView) -> String {
    let path = &node.relativePath;
    if path.is_empty() {
        return "(根)".to_string();
    }
    lastSegmentOrRoot(std::path::Path::new(path))
}

fn time(instant: Option<instant>) -> String {
    match instant {
        None => "-".to_string(),
        Some(t) => formatLocal(t),
    }
}
