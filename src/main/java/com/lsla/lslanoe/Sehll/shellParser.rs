use super::shellError;
use super::shellLexerModule::{shellLexer, shellToken, shellTokenKind};
use super::{
    isValidVariableName, shellAndOr, shellAndOrBranch, shellAndOrOperator, shellAssignment,
    shellPipeline, shellRedirection, shellRedirectionOp, shellScript, shellSimpleCommand,
    shellWord, wordPart,
};

/* Shell 语法分析器：把记号流解析为脚本 AST。
优先级从低到高：列表（; / 换行） → 条件链（&& / ||） → 管道（|，可前置 !） → 简单命令。 */
pub struct shellParser;

impl shellParser {
    pub fn parse(source: &str) -> Result<shellScript, shellError> {
        let tokens = shellLexer::tokenize(source)?;
        let mut state = parserState {
            tokens,
            position: 0,
        };
        state.parseScript()
    }
}

struct parserState {
    tokens: Vec<shellToken>,
    position: usize,
}

impl parserState {
    fn parseScript(&mut self) -> Result<shellScript, shellError> {
        let mut items = Vec::new();
        loop {
            while self.peekIsSemicolon() {
                self.position += 1;
            }
            if self.peek().is_none() {
                break;
            }
            let chain = self.parseAndOr()?;
            items.push(chain);
            if self.peek().is_none() {
                break;
            }
            if self.peekIsSemicolon() {
                self.position += 1;
            } else {
                return Err(self.errorHere("命令之间缺少分隔符"));
            }
        }
        Ok(shellScript { items })
    }

    fn parseAndOr(&mut self) -> Result<shellAndOr, shellError> {
        let first = self.parsePipeline()?;
        let mut rest = Vec::new();
        loop {
            let operator = match self.peekKind() {
                Some(shellTokenKind::andIf) => shellAndOrOperator::andIf,
                Some(shellTokenKind::orIf) => shellAndOrOperator::orIf,
                _ => break,
            };
            self.position += 1;
            let pipeline = self.parsePipeline()?;
            rest.push(shellAndOrBranch { operator, pipeline });
        }
        Ok(shellAndOr { first, rest })
    }

    fn parsePipeline(&mut self) -> Result<shellPipeline, shellError> {
        let mut negated = false;
        while let Some(token) = self.peek() {
            let isBang = match &token.kind {
                shellTokenKind::word(word) => wordIsUnquotedLiteral(word, "!"),
                _ => false,
            };
            if !isBang {
                break;
            }
            negated = !negated;
            self.position += 1;
        }

        let first = self.parseSimpleCommand()?;
        let mut commands = vec![first];
        while self.peekIsPipe() {
            self.position += 1;
            commands.push(self.parseSimpleCommand()?);
        }
        Ok(shellPipeline { commands, negated })
    }

    fn parseSimpleCommand(&mut self) -> Result<shellSimpleCommand, shellError> {
        let mut assignments = Vec::new();
        let mut words = Vec::new();
        let mut redirections = Vec::new();

        while let Some(token) = self.peek() {
            let nextToken = (token.kind.clone(), token.line, token.column);
            let (kind, tokenLine, tokenColumn) = nextToken;
            match kind {
                shellTokenKind::redirection { fd, operator } => {
                    self.position += 1;
                    let (targetKind, targetLine, targetColumn) = match self.peek() {
                        Some(token) => (token.kind.clone(), token.line, token.column),
                        None => {
                            return Err(shellError::parse(
                                "重定向缺少目标词",
                                tokenLine,
                                tokenColumn,
                            ));
                        }
                    };
                    let target = match targetKind {
                        shellTokenKind::word(word) => {
                            self.position += 1;
                            word
                        }
                        _ => {
                            return Err(shellError::parse(
                                "重定向目标词不合法",
                                targetLine,
                                targetColumn,
                            ));
                        }
                    };
                    let normalizedFd = normalizeFd(fd, operator, tokenLine, tokenColumn)?;
                    redirections.push(shellRedirection {
                        fd: normalizedFd,
                        operator,
                        target,
                    });
                }
                shellTokenKind::word(word) => {
                    if words.is_empty() {
                        if let Some((name, value)) = splitAssignment(&word) {
                            self.position += 1;
                            assignments.push(shellAssignment { name, value });
                            continue;
                        }
                    }
                    self.position += 1;
                    words.push(word);
                }
                _ => break,
            }
        }

        if assignments.is_empty() && words.is_empty() && redirections.is_empty() {
            let (line, column) = self.currentOrEndPosition();
            return Err(shellError::parse("空命令或缺少命令词", line, column));
        }

        Ok(shellSimpleCommand {
            assignments,
            words,
            redirections,
        })
    }

    fn peek(&self) -> Option<&shellToken> {
        self.tokens.get(self.position)
    }

    fn peekKind(&self) -> Option<&shellTokenKind> {
        self.peek().map(|token| &token.kind)
    }

    fn peekIsSemicolon(&self) -> bool {
        matches!(self.peekKind(), Some(shellTokenKind::semicolon))
    }

    fn peekIsPipe(&self) -> bool {
        matches!(self.peekKind(), Some(shellTokenKind::pipe))
    }

    fn currentOrEndPosition(&self) -> (usize, usize) {
        match self.peek() {
            Some(token) => (token.line, token.column),
            None => match self.tokens.last() {
                Some(token) => (token.line, token.column),
                None => (1, 1),
            },
        }
    }

    fn errorHere(&self, message: &str) -> shellError {
        let (line, column) = self.currentOrEndPosition();
        shellError::parse(message, line, column)
    }
}

/* 校验并归一化重定向文件描述符。 */
fn normalizeFd(
    fd: Option<i32>,
    operator: shellRedirectionOp,
    line: usize,
    column: usize,
) -> Result<i32, shellError> {
    match operator {
        shellRedirectionOp::read => {
            let actual = fd.unwrap_or(0);
            if actual != 0 {
                Err(shellError::parse(
                    "输入重定向仅支持文件描述符 0",
                    line,
                    column,
                ))
            } else {
                Ok(0)
            }
        }
        shellRedirectionOp::write
        | shellRedirectionOp::append
        | shellRedirectionOp::duplicateOutput => {
            let actual = fd.unwrap_or(1);
            if actual != 1 && actual != 2 {
                Err(shellError::parse(
                    "输出重定向仅支持文件描述符 1 或 2",
                    line,
                    column,
                ))
            } else {
                Ok(actual)
            }
        }
    }
}

/* 判断单词是否为指定的未引用字面量（用于识别管道前置 !）。 */
fn wordIsUnquotedLiteral(word: &shellWord, expected: &str) -> bool {
    if word.parts.len() != 1 {
        return false;
    }
    match &word.parts[0] {
        wordPart::literal {
            text,
            quoted: false,
        } => text == expected,
        _ => false,
    }
}

/* 识别并拆分命令前缀赋值 NAME=value。
仅在等号前全部为未引用字面量且名字合法时成立；value 保留原始单词片段。 */
fn splitAssignment(word: &shellWord) -> Option<(String, shellWord)> {
    let mut name = String::new();
    for (index, part) in word.parts.iter().enumerate() {
        match part {
            wordPart::literal {
                text,
                quoted: false,
            } => {
                if let Some(equalIndex) = text.find('=') {
                    name.push_str(&text[..equalIndex]);
                    if !isValidVariableName(&name) {
                        return None;
                    }
                    let mut valueParts = Vec::new();
                    let rest = &text[equalIndex + 1..];
                    if !rest.is_empty() {
                        valueParts.push(wordPart::literal {
                            text: rest.to_string(),
                            quoted: false,
                        });
                    }
                    for after in &word.parts[index + 1..] {
                        valueParts.push(after.clone());
                    }
                    return Some((name, shellWord { parts: valueParts }));
                }
                name.push_str(text);
            }
            _ => return None,
        }
    }
    None
}
