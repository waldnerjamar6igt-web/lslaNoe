/* Shell 抽象语法树与基础语法工具。 */

/* 合法 Shell 变量名：字母或下划线开头，后接字母、数字、下划线。 */
pub fn isValidVariableName(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/* 单词片段：字面量与变量展开；quoted 决定是否参与无引号分词。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum wordPart {
    literal { text: String, quoted: bool },
    variable { name: String, quoted: bool },
}

/* 一个展开前的单词。空引号会保留空字面量片段，以维持空字段语义。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct shellWord {
    pub parts: Vec<wordPart>,
}

/* 赋值前缀：NAME=value。value 本身仍是一个未展开的单词。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct shellAssignment {
    pub name: String,
    pub value: shellWord,
}

/* 重定向类型。 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum shellRedirectionOp {
    read,
    write,
    append,
    duplicateOutput,
}

/* 重定向节点：fd 已在解析器阶段归一化。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct shellRedirection {
    pub fd: i32,
    pub operator: shellRedirectionOp,
    pub target: shellWord,
}

/* 简单命令：可选赋值、命令词、重定向。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct shellSimpleCommand {
    pub assignments: Vec<shellAssignment>,
    pub words: Vec<shellWord>,
    pub redirections: Vec<shellRedirection>,
}

/* 管道：若干简单命令与可选逻辑取反。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct shellPipeline {
    pub commands: Vec<shellSimpleCommand>,
    pub negated: bool,
}

/* 条件链运算符。 */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum shellAndOrOperator {
    andIf,
    orIf,
}

/* 条件链分支。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct shellAndOrBranch {
    pub operator: shellAndOrOperator,
    pub pipeline: shellPipeline,
}

/* 条件链：first 后接若干 && / || 分支。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct shellAndOr {
    pub first: shellPipeline,
    pub rest: Vec<shellAndOrBranch>,
}

/* 完整脚本：以分号/换行分隔的条件链列表。 */
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct shellScript {
    pub items: Vec<shellAndOr>,
}
