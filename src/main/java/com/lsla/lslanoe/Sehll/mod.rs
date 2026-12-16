// Sehll：lslaNoe 内嵌 Shell 解析与执行引擎。
//
// 设计目标：
//   一，解析与执行引擎运行在核心进程内，会话状态（cwd、变量、导出集合、别名、
//       历史、最近状态）与核心逻辑在同一进程内维护，不依赖外部常驻进程；
//   二，所有可能产生副作用的命令（Shell 内建、API 指令、外部进程、变量赋值、
//       仅重定向命令）统一经过唯一的安全策略出口 shellPolicy::authorize；
//   三，解析器只负责纯语法分析，变量展开只读会话，不触发命令替换或隐式文件访问；
//   四，执行以调用边界同步返回结果，并通过 shellCancelToken 在命令/管道阶段之间
//       协作式中断，保证内嵌调用方随时可以取消当前脚本；
//   五，API 指令完全委托核心 API 层（apiOperations），不绕过 commandService /
//       queryService 的业务规则，门锁与事务仍由核心拥有。
//
// 支持的 Shell 子集：
//   - 列表：`;`、换行；
//   - 条件链：`&&`、`||`；
//   - 管道：`|`（阶段间以字节缓冲区串接，同一进程内顺序执行）；
//   - 取反：管道前的 `!`；
//   - 引号与转义：单引号、双引号、反斜杠、行续接、`#` 注释；
//   - 变量：`$NAME`、`${NAME}`、`$?`、`$$`，无引号变量展开参与空白分词；
//   - 赋值：`NAME=value`（仅赋值时持久化；命令前赋值作为临时环境传给外部命令）；
//   - 重定向：`<`、`>`、`>>`、`[2]>`、`[2]>>`、`2>&1`、`1>&2`、`>&-` / `2>&-`；
//   - 内建命令：`:`、`true`、`false`、`echo`、`pwd`、`cd`、`export`、`unset`、
//     `set`、`env`、`alias`、`unalias`、`history`、`read`、`exit`、`help`。
//
// 明确不支持（解析期直接报错或文档标注）：
//   - 后台作业 `&`（避免并发修改同一进程内的会话状态）；
//   - 命令替换 `` `...` `` / `$(...)`（避免绕过统一安全策略出口的隐式命令）；
//   - heredoc / here-string `<<`、`<<<`；
//   - 通配符 glob、算术展开、位置参数、子 shell 括号；
//   - 自定义复合控制流（if/for/while/function），仅提供列表、条件链与管道。

#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unused_variables
)]

//! lslaNoe 内嵌 Shell 解析与执行引擎。

#[path = "shellError.rs"]
mod shellErrorModule;
pub use shellErrorModule::shellError;

#[path = "shellCancel.rs"]
mod shellCancelModule;
pub use shellCancelModule::shellCancelToken;

#[path = "shellAst.rs"]
mod shellAstModule;
pub use shellAstModule::isValidVariableName;
pub use shellAstModule::shellAndOr;
pub use shellAstModule::shellAndOrBranch;
pub use shellAstModule::shellAndOrOperator;
pub use shellAstModule::shellAssignment;
pub use shellAstModule::shellPipeline;
pub use shellAstModule::shellRedirection;
pub use shellAstModule::shellRedirectionOp;
pub use shellAstModule::shellScript;
pub use shellAstModule::shellSimpleCommand;
pub use shellAstModule::shellWord;
pub use shellAstModule::wordPart;

#[path = "shellSession.rs"]
mod shellSessionModule;
pub use shellSessionModule::shellSession;

#[path = "shellExpansion.rs"]
mod shellExpansionModule;
pub use shellExpansionModule::shellExpansion;

#[path = "shellLexer.rs"]
mod shellLexerModule;
pub use shellLexerModule::shellLexer;

#[path = "shellParser.rs"]
mod shellParserModule;
pub use shellParserModule::shellParser;

#[path = "shellRedirection.rs"]
mod shellRedirectionModule;
pub use shellRedirectionModule::resolvedRedirection;
pub use shellRedirectionModule::resolvedRedirectionKind;
pub use shellRedirectionModule::shellRedirectionEngine;

#[path = "shellPolicy.rs"]
mod shellPolicyModule;
pub use shellPolicyModule::policyDecision;
pub use shellPolicyModule::policyRequest;
pub use shellPolicyModule::shellCommandKind;
pub use shellPolicyModule::shellPolicy;
pub use shellPolicyModule::shellPolicyConfig;

#[path = "shellExternal.rs"]
mod shellExternalModule;
pub use shellExternalModule::externalCommandRunner;
pub use shellExternalModule::externalInvocation;
pub use shellExternalModule::externalResult;
pub use shellExternalModule::osCommandRunner;

#[path = "shellBuiltins.rs"]
mod shellBuiltinsModule;
pub use shellBuiltinsModule::builtinOutcome;
pub use shellBuiltinsModule::shellBuiltins;

#[path = "shellExecutor.rs"]
mod shellExecutorModule;
pub use shellExecutorModule::shellRunResult;

#[path = "shellEngine.rs"]
mod shellEngineModule;
pub use shellEngineModule::shellEngine;

#[cfg(test)]
#[path = "shellEngineTest.rs"]
mod shellEngineTest;
