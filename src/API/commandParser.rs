// API 层指令解析器：把两种操作入口统一解析成 apiRequest。
//
// 一，CLI 模式：parseCliArgs 接收 argv 数组（不含程序名）；
// 二，Shell 指令模式：parseShellLine 接收单行文本，支持单/双引号与反斜杠转义。
// 两种入口最终共用同一套命令文法与参数校验规则（parseTokens），
// 因此 CLI 与 Shell 的能力完全一致，不会出现"能用 CLI 不能写进指令"的分叉。

use std::path::PathBuf;

use crate::module::autoBackup::api::autoCli;

use super::apiError;
use super::apiRequest;
use super::apiResult;

/* CLI 模式入口。无参数或 --help / -h / help 返回帮助请求。 */
pub fn parseCliArgs(args: &[String]) -> apiResult<apiRequest> {
    if args.is_empty() {
        return Ok(apiRequest::help);
    }
    parseTokens(args)
}

/* Shell 指令模式入口。空行返回帮助请求；支持引号包裹带空格的路径。 */
pub fn parseShellLine(line: &str) -> apiResult<apiRequest> {
    let tokens = tokenize(line)?;
    if tokens.is_empty() {
        return Ok(apiRequest::help);
    }
    parseTokens(&tokens)
}

/* 指令帮助文本；Shell 的 help 与 CLI 的 --help 共用本清单。 */
pub fn usageLines() -> Vec<String> {
    vec![
        "lslaNoe API 指令帮助".to_string(),
        "  repo generate <targetPath> [--interval <minutes>] [--no-auto]  创建仓库并指向目标路径"
            .to_string(),
        "  repo backUp <repoId>                        备份指定仓库，生成新版本".to_string(),
        "  repo restore <versionId> <targetPath>       把指定版本还原到目标路径".to_string(),
        "  repo removeVersion <versionId>              删除指定版本及无头 chunk".to_string(),
        "  repo remove <repoId>                        删除整个仓库".to_string(),
        "  repo maintainPathStatus <repoId>            重新检查仓库路径状态".to_string(),
        "  repo list                                   列出全部仓库摘要".to_string(),
        "  repo detail <repoId>                        查看仓库详情".to_string(),
        "  repo versions <repoId> [page] [size]        分页列出仓库版本（默认 page=1,size=20）"
            .to_string(),
        "  repo stats <repoId>                         查看仓库逻辑体量统计".to_string(),
        "  repo verify <repoId>                        检验仓库所有版本与库存块".to_string(),
        "  version detail <versionId>                  查看版本内容详情".to_string(),
        "  version diff <beforeVersionId> <afterVersionId>  对比同一仓库的两个版本".to_string(),
        "  version verify <versionId>                  检验版本引用块完整性".to_string(),
        "  auto status [repoId] [--page N] [--size M]  查看自动备份状态".to_string(),
        "  auto enable <repoId>                        启用自动备份".to_string(),
        "  auto disable <repoId>                       停用自动备份".to_string(),
        "  auto set-interval <repoId> <minutes>        设置单仓库间隔（20..43200 分钟）"
            .to_string(),
        "  auto reset-interval <repoId>                清除单仓库间隔，恢复跟随全局默认"
            .to_string(),
        "  auto set-global-interval <minutes>          设置全局默认间隔（20..43200 分钟）"
            .to_string(),
        "  auto help                                   显示自动备份命令帮助".to_string(),
        "  repo generate 选项: --interval <minutes> 初始间隔；--no-auto 创建时不开启自动备份"
            .to_string(),
        "  help                                        显示本帮助".to_string(),
        "说明：Shell 指令支持单引号、双引号与反斜杠转义；路径含空格时请加引号。".to_string(),
    ]
}

fn parseTokens(tokens: &[String]) -> apiResult<apiRequest> {
    let head = tokens[0].as_str();
    if head == "help" || head == "--help" || head == "-h" {
        if tokens.len() != 1 {
            return Err(apiError::parseOf("help 不接受额外参数"));
        }
        return Ok(apiRequest::help);
    }
    match head {
        "repo" => parseRepo(&tokens[1..]),
        "version" => parseVersion(&tokens[1..]),
        "auto" => parseAuto(tokens),
        _ => Err(apiError::parseOf(format!(
            "未知命令 : {head} ( 可用命令见 help )"
        ))),
    }
}

fn parseRepo(tokens: &[String]) -> apiResult<apiRequest> {
    if tokens.is_empty() {
        return Err(apiError::parseOf("repo 后缺少子命令 ( 可用子命令见 help )"));
    }
    let action = tokens[0].as_str();
    let rest = &tokens[1..];
    match action {
        "generate" => parseGenerate(rest),
        "backUp" => {
            requireLen(rest, 1, "repo backUp <repoId>")?;
            let repoId = parseId(&rest[0], "repoId")?;
            Ok(apiRequest::backUpRepo { repoId })
        }
        "restore" => {
            requireLen(rest, 2, "repo restore <versionId> <targetPath>")?;
            let versionId = parseId(&rest[0], "versionId")?;
            let targetPath = parsePath(&rest[1], "targetPath")?;
            Ok(apiRequest::restoreVersionTo {
                versionId,
                targetPath,
            })
        }
        "removeVersion" => {
            requireLen(rest, 1, "repo removeVersion <versionId>")?;
            let versionId = parseId(&rest[0], "versionId")?;
            Ok(apiRequest::removeVersion { versionId })
        }
        "remove" => {
            requireLen(rest, 1, "repo remove <repoId>")?;
            let repoId = parseId(&rest[0], "repoId")?;
            Ok(apiRequest::removeRepo { repoId })
        }
        "maintainPathStatus" => {
            requireLen(rest, 1, "repo maintainPathStatus <repoId>")?;
            let repoId = parseId(&rest[0], "repoId")?;
            Ok(apiRequest::maintainRepoPathStatus { repoId })
        }
        "list" => {
            requireLen(rest, 0, "repo list")?;
            Ok(apiRequest::listRepos)
        }
        "detail" => {
            requireLen(rest, 1, "repo detail <repoId>")?;
            let repoId = parseId(&rest[0], "repoId")?;
            Ok(apiRequest::getRepo { repoId })
        }
        "versions" => {
            if rest.is_empty() || rest.len() > 3 {
                return Err(apiError::parseOf(
                    "用法 : repo versions <repoId> [page] [size]",
                ));
            }
            let repoId = parseId(&rest[0], "repoId")?;
            let page = if rest.len() >= 2 {
                parsePageInt(&rest[1], "page")?
            } else {
                1
            };
            let size = if rest.len() >= 3 {
                parsePageInt(&rest[2], "size")?
            } else {
                20
            };
            Ok(apiRequest::listVersions { repoId, page, size })
        }
        "stats" => {
            requireLen(rest, 1, "repo stats <repoId>")?;
            let repoId = parseId(&rest[0], "repoId")?;
            Ok(apiRequest::getRepoStats { repoId })
        }
        "verify" => {
            requireLen(rest, 1, "repo verify <repoId>")?;
            let repoId = parseId(&rest[0], "repoId")?;
            Ok(apiRequest::verifyRepo { repoId })
        }
        _ => Err(apiError::parseOf(format!(
            "未知 repo 子命令 : {action} ( 可用子命令见 help )"
        ))),
    }
}

fn parseAuto(tokens: &[String]) -> apiResult<apiRequest> {
    let command =
        autoCli::parseAutoCommand(tokens).map_err(|error| apiError::parseOf(error.to_string()))?;
    Ok(apiRequest::autoCommand { command })
}

fn parseGenerate(rest: &[String]) -> apiResult<apiRequest> {
    let mut args = Vec::with_capacity(rest.len() + 2);
    args.push("repo".to_string());
    args.push("generate".to_string());
    args.extend(rest.iter().cloned());
    let (cleanArgs, intervalSecs, autoEnabled) = autoCli::parseGenerateOptions(&args)
        .map_err(|error| apiError::parseOf(error.to_string()))?;
    let targetPath = parsePath(&cleanArgs[2], "targetPath")?;
    Ok(apiRequest::generateRepo {
        targetPath,
        intervalSecs,
        autoEnabled,
    })
}

fn parseVersion(tokens: &[String]) -> apiResult<apiRequest> {
    if tokens.is_empty() {
        return Err(apiError::parseOf(
            "version 后缺少子命令 ( 可用子命令见 help )",
        ));
    }
    let action = tokens[0].as_str();
    let rest = &tokens[1..];
    match action {
        "detail" => {
            requireLen(rest, 1, "version detail <versionId>")?;
            let versionId = parseId(&rest[0], "versionId")?;
            Ok(apiRequest::getVersion { versionId })
        }
        "diff" => {
            requireLen(rest, 2, "version diff <beforeVersionId> <afterVersionId>")?;
            let versionIdBefore = parseId(&rest[0], "beforeVersionId")?;
            let versionIdAfter = parseId(&rest[1], "afterVersionId")?;
            Ok(apiRequest::cmpVersionDiff {
                versionIdBefore,
                versionIdAfter,
            })
        }
        "verify" => {
            requireLen(rest, 1, "version verify <versionId>")?;
            let versionId = parseId(&rest[0], "versionId")?;
            Ok(apiRequest::verifyVersion { versionId })
        }
        _ => Err(apiError::parseOf(format!(
            "未知 version 子命令 : {action} ( 可用子命令见 help )"
        ))),
    }
}

fn requireLen(rest: &[String], expected: usize, usage: &str) -> apiResult<()> {
    if rest.len() != expected {
        return Err(apiError::parseOf(format!(
            "参数个数不正确 , 用法 : {usage}"
        )));
    }
    Ok(())
}

fn parseId(text: &str, name: &str) -> apiResult<i64> {
    text.parse::<i64>()
        .map_err(|_| apiError::parseOf(format!("{name} 不是合法整数 : {text}")))
}

fn parsePageInt(text: &str, name: &str) -> apiResult<i32> {
    text.parse::<i32>()
        .map_err(|_| apiError::parseOf(format!("{name} 不是合法整数 : {text}")))
}

fn parsePath(text: &str, name: &str) -> apiResult<PathBuf> {
    if text.is_empty() {
        return Err(apiError::parseOf(format!("{name} 不能为空路径")));
    }
    Ok(PathBuf::from(text))
}

fn tokenize(line: &str) -> apiResult<Vec<String>> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut hasToken = false;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in line.chars() {
        if escaped {
            current.push(ch);
            hasToken = true;
            escaped = false;
            continue;
        }
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
                hasToken = true;
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if ch == '\\' {
                    escaped = true;
                } else {
                    current.push(ch);
                }
                hasToken = true;
            }
            Some(other) => {
                return Err(apiError::parseOf(format!("不支持的引号 : {other}")));
            }
            None => {
                if ch == '\\' {
                    escaped = true;
                    hasToken = true;
                } else if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                    hasToken = true;
                } else if ch.is_whitespace() {
                    if hasToken {
                        tokens.push(std::mem::take(&mut current));
                        hasToken = false;
                    }
                } else {
                    current.push(ch);
                    hasToken = true;
                }
            }
        }
    }

    if escaped {
        return Err(apiError::parseOf("命令末尾的反斜杠转义未完成"));
    }
    if let Some(found) = quote {
        return Err(apiError::parseOf(format!("引号未闭合 : {found}")));
    }
    if hasToken {
        tokens.push(current);
    }
    Ok(tokens)
}
