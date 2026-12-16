use super::shellError;
use super::{isValidVariableName, shellRedirectionOp, shellWord, wordPart};

/* 词法记号类型。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum shellTokenKind {
    word(shellWord),
    semicolon,
    andIf,
    orIf,
    pipe,
    redirection {
        fd: Option<i32>,
        operator: shellRedirectionOp,
    },
}

/* 带源码位置的词法记号。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct shellToken {
    pub kind: shellTokenKind,
    pub line: usize,
    pub column: usize,
}

/* Shell 词法分析器：把单行文本或脚本转为带位置的记号流。
只做语法识别，不展开变量、不识别内建命令、不访问文件系统。 */
pub struct shellLexer;

impl shellLexer {
    pub fn tokenize(source: &str) -> Result<Vec<shellToken>, shellError> {
        let chars: Vec<char> = source.chars().collect();
        let mut index = 0usize;
        let mut line = 1usize;
        let mut column = 1usize;

        let mut tokens: Vec<shellToken> = Vec::new();
        let mut current: Option<Vec<wordPart>> = None;
        let mut wordStartLine = 1usize;
        let mut wordStartColumn = 1usize;
        let mut quote: Option<char> = None;
        let mut quoteStartLine = 1usize;
        let mut quoteStartColumn = 1usize;
        let mut escaped = false;
        let mut escapeLine = 1usize;
        let mut escapeColumn = 1usize;
        let mut comment = false;

        while let Some(&ch) = chars.get(index) {
            let charLine = line;
            let charColumn = column;

            if comment {
                bump(&chars, &mut index, &mut line, &mut column);
                if ch == '\n' {
                    comment = false;
                    tokens.push(shellToken {
                        kind: shellTokenKind::semicolon,
                        line: charLine,
                        column: charColumn,
                    });
                }
                continue;
            }

            if escaped {
                bump(&chars, &mut index, &mut line, &mut column);
                escaped = false;
                if ch == '\n' {
                    continue;
                }
                appendLiteral(
                    current.as_mut().expect("转义前已开始词"),
                    ch.to_string(),
                    true,
                );
                continue;
            }

            match quote {
                Some('\'') => {
                    bump(&chars, &mut index, &mut line, &mut column);
                    if ch == '\'' {
                        quote = None;
                    } else {
                        appendLiteral(
                            current.as_mut().expect("单引号内已开始词"),
                            ch.to_string(),
                            true,
                        );
                    }
                    continue;
                }
                Some('"') => {
                    if ch == '"' {
                        bump(&chars, &mut index, &mut line, &mut column);
                        quote = None;
                        continue;
                    }
                    if ch == '\\' {
                        if let Some(&next) = chars.get(index + 1) {
                            if next == '\n' {
                                bump(&chars, &mut index, &mut line, &mut column);
                                bump(&chars, &mut index, &mut line, &mut column);
                                continue;
                            }
                            if next == '$' || next == '`' || next == '"' || next == '\\' {
                                bump(&chars, &mut index, &mut line, &mut column);
                                bump(&chars, &mut index, &mut line, &mut column);
                                appendLiteral(
                                    current.as_mut().expect("双引号内已开始词"),
                                    next.to_string(),
                                    true,
                                );
                                continue;
                            }
                        }
                        bump(&chars, &mut index, &mut line, &mut column);
                        appendLiteral(current.as_mut().expect("双引号内已开始词"), "\\", true);
                        continue;
                    }
                    if ch == '`' {
                        return Err(shellError::parse(
                            "不支持命令替换 `...`",
                            charLine,
                            charColumn,
                        ));
                    }
                    if ch == '$' {
                        match parseVariable(&chars, &mut index, &mut line, &mut column, true)? {
                            Some(part) => current.as_mut().expect("双引号内已开始词").push(part),
                            None => appendLiteral(
                                current.as_mut().expect("双引号内已开始词"),
                                "$",
                                true,
                            ),
                        }
                        continue;
                    }
                    bump(&chars, &mut index, &mut line, &mut column);
                    appendLiteral(
                        current.as_mut().expect("双引号内已开始词"),
                        ch.to_string(),
                        true,
                    );
                    continue;
                }
                Some(_) => {
                    return Err(shellError::parse(
                        format!("不支持的引号 : {ch}"),
                        charLine,
                        charColumn,
                    ));
                }
                None => {}
            }

            /* 词首数字后紧跟重定向符号时识别为 fd 重定向，例如 2>file / 2>&1。 */
            if current.is_none() && ch.is_ascii_digit() {
                let mut scan = index;
                let mut fdText = String::new();
                while let Some(&digit) = chars.get(scan) {
                    if digit.is_ascii_digit() {
                        fdText.push(digit);
                        scan += 1;
                    } else {
                        break;
                    }
                }
                if matches!(chars.get(scan), Some('<') | Some('>')) {
                    for _ in 0..fdText.len() {
                        bump(&chars, &mut index, &mut line, &mut column);
                    }
                    let fd = fdText.parse::<i32>().map_err(|_| {
                        shellError::parse("文件描述符不是合法整数", charLine, charColumn)
                    })?;
                    let operator =
                        consumeRedirectionOperator(&chars, &mut index, &mut line, &mut column)?;
                    tokens.push(shellToken {
                        kind: shellTokenKind::redirection {
                            fd: Some(fd),
                            operator,
                        },
                        line: charLine,
                        column: charColumn,
                    });
                    continue;
                }
            }

            if ch.is_whitespace() {
                bump(&chars, &mut index, &mut line, &mut column);
                flushCurrent(&mut tokens, &mut current, wordStartLine, wordStartColumn);
                if ch == '\n' {
                    tokens.push(shellToken {
                        kind: shellTokenKind::semicolon,
                        line: charLine,
                        column: charColumn,
                    });
                }
                continue;
            }

            match ch {
                '#' if current.is_none() => {
                    comment = true;
                    bump(&chars, &mut index, &mut line, &mut column);
                }
                '\\' => {
                    if chars.get(index + 1) == Some(&'\n') {
                        bump(&chars, &mut index, &mut line, &mut column);
                        bump(&chars, &mut index, &mut line, &mut column);
                        continue;
                    }
                    startWord(
                        &mut current,
                        &mut wordStartLine,
                        &mut wordStartColumn,
                        charLine,
                        charColumn,
                    );
                    bump(&chars, &mut index, &mut line, &mut column);
                    escaped = true;
                    escapeLine = charLine;
                    escapeColumn = charColumn;
                }
                '\'' => {
                    startWord(
                        &mut current,
                        &mut wordStartLine,
                        &mut wordStartColumn,
                        charLine,
                        charColumn,
                    );
                    appendLiteral(current.as_mut().expect("已开始词"), "", true);
                    quote = Some('\'');
                    quoteStartLine = charLine;
                    quoteStartColumn = charColumn;
                    bump(&chars, &mut index, &mut line, &mut column);
                }
                '"' => {
                    startWord(
                        &mut current,
                        &mut wordStartLine,
                        &mut wordStartColumn,
                        charLine,
                        charColumn,
                    );
                    appendLiteral(current.as_mut().expect("已开始词"), "", true);
                    quote = Some('"');
                    quoteStartLine = charLine;
                    quoteStartColumn = charColumn;
                    bump(&chars, &mut index, &mut line, &mut column);
                }
                '$' => {
                    startWord(
                        &mut current,
                        &mut wordStartLine,
                        &mut wordStartColumn,
                        charLine,
                        charColumn,
                    );
                    match parseVariable(&chars, &mut index, &mut line, &mut column, false)? {
                        Some(part) => current.as_mut().expect("已开始词").push(part),
                        None => appendLiteral(current.as_mut().expect("已开始词"), "$", false),
                    }
                }
                '`' => {
                    return Err(shellError::parse(
                        "不支持命令替换 `...`",
                        charLine,
                        charColumn,
                    ));
                }
                ';' => {
                    bump(&chars, &mut index, &mut line, &mut column);
                    flushCurrent(&mut tokens, &mut current, wordStartLine, wordStartColumn);
                    tokens.push(shellToken {
                        kind: shellTokenKind::semicolon,
                        line: charLine,
                        column: charColumn,
                    });
                }
                '|' => {
                    bump(&chars, &mut index, &mut line, &mut column);
                    flushCurrent(&mut tokens, &mut current, wordStartLine, wordStartColumn);
                    let kind = if chars.get(index) == Some(&'|') {
                        bump(&chars, &mut index, &mut line, &mut column);
                        shellTokenKind::orIf
                    } else {
                        shellTokenKind::pipe
                    };
                    tokens.push(shellToken {
                        kind,
                        line: charLine,
                        column: charColumn,
                    });
                }
                '&' => {
                    if chars.get(index + 1) == Some(&'&') {
                        bump(&chars, &mut index, &mut line, &mut column);
                        bump(&chars, &mut index, &mut line, &mut column);
                        flushCurrent(&mut tokens, &mut current, wordStartLine, wordStartColumn);
                        tokens.push(shellToken {
                            kind: shellTokenKind::andIf,
                            line: charLine,
                            column: charColumn,
                        });
                    } else {
                        return Err(shellError::parse(
                            "不支持后台作业 &（会话状态保持单进程顺序执行）",
                            charLine,
                            charColumn,
                        ));
                    }
                }
                '<' | '>' => {
                    flushCurrent(&mut tokens, &mut current, wordStartLine, wordStartColumn);
                    let operator =
                        consumeRedirectionOperator(&chars, &mut index, &mut line, &mut column)?;
                    tokens.push(shellToken {
                        kind: shellTokenKind::redirection { fd: None, operator },
                        line: charLine,
                        column: charColumn,
                    });
                }
                _ => {
                    startWord(
                        &mut current,
                        &mut wordStartLine,
                        &mut wordStartColumn,
                        charLine,
                        charColumn,
                    );
                    bump(&chars, &mut index, &mut line, &mut column);
                    appendLiteral(current.as_mut().expect("已开始词"), ch.to_string(), false);
                }
            }
        }

        if escaped {
            return Err(shellError::parse(
                "命令末尾的反斜杠转义未完成",
                escapeLine,
                escapeColumn,
            ));
        }
        if let Some(openQuote) = quote {
            return Err(shellError::parse(
                format!("引号未闭合 : {openQuote}"),
                quoteStartLine,
                quoteStartColumn,
            ));
        }

        flushCurrent(&mut tokens, &mut current, wordStartLine, wordStartColumn);
        Ok(tokens)
    }
}

/* 前进一个字符并维护行列位置。 */
fn bump(chars: &[char], index: &mut usize, line: &mut usize, column: &mut usize) -> char {
    let ch = chars[*index];
    *index += 1;
    if ch == '\n' {
        *line += 1;
        *column = 1;
    } else {
        *column += 1;
    }
    ch
}

/* 开始一个词并记录起始位置。 */
fn startWord(
    current: &mut Option<Vec<wordPart>>,
    startLine: &mut usize,
    startColumn: &mut usize,
    line: usize,
    column: usize,
) {
    if current.is_none() {
        *current = Some(Vec::new());
        *startLine = line;
        *startColumn = column;
    }
}

/* 向当前词追加字面量；相邻且同引号语义的字面量合并。 */
fn appendLiteral(parts: &mut Vec<wordPart>, text: impl Into<String>, quoted: bool) {
    let text = text.into();
    if let Some(wordPart::literal {
        text: existing,
        quoted: lastQuoted,
    }) = parts.last_mut()
    {
        if *lastQuoted == quoted {
            existing.push_str(&text);
            return;
        }
    }
    parts.push(wordPart::literal { text, quoted });
}

/* 结束当前词并写入记号流。 */
fn flushCurrent(
    tokens: &mut Vec<shellToken>,
    current: &mut Option<Vec<wordPart>>,
    startLine: usize,
    startColumn: usize,
) {
    if let Some(parts) = current.take() {
        tokens.push(shellToken {
            kind: shellTokenKind::word(shellWord { parts }),
            line: startLine,
            column: startColumn,
        });
    }
}

/* 解析 $ 开头的变量展开；已消费 $，返回 None 表示 $ 作为普通字面量。 */
fn parseVariable(
    chars: &[char],
    index: &mut usize,
    line: &mut usize,
    column: &mut usize,
    quoted: bool,
) -> Result<Option<wordPart>, shellError> {
    let dollarLine = *line;
    let dollarColumn = *column;
    bump(chars, index, line, column);

    match chars.get(*index).copied() {
        Some('{') => {
            bump(chars, index, line, column);
            let mut name = String::new();
            loop {
                match chars.get(*index).copied() {
                    Some('}') => {
                        bump(chars, index, line, column);
                        break;
                    }
                    Some('\n') | None => {
                        return Err(shellError::parse(
                            "变量展开 ${ 未闭合",
                            dollarLine,
                            dollarColumn,
                        ));
                    }
                    Some(current) => {
                        name.push(current);
                        bump(chars, index, line, column);
                    }
                }
            }
            if name == "?" || name == "$" || isValidVariableName(&name) {
                Ok(Some(wordPart::variable { name, quoted }))
            } else {
                Err(shellError::parse(
                    format!("不支持的变量展开 : ${{{name}}}"),
                    dollarLine,
                    dollarColumn,
                ))
            }
        }
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {
            let mut name = String::new();
            while let Some(&current) = chars.get(*index) {
                if current.is_ascii_alphanumeric() || current == '_' {
                    name.push(current);
                    bump(chars, index, line, column);
                } else {
                    break;
                }
            }
            Ok(Some(wordPart::variable { name, quoted }))
        }
        Some('?') | Some('$') => {
            let symbol = chars[*index];
            bump(chars, index, line, column);
            Ok(Some(wordPart::variable {
                name: symbol.to_string(),
                quoted,
            }))
        }
        Some('(') => Err(shellError::parse(
            "不支持命令替换 $()",
            dollarLine,
            dollarColumn,
        )),
        _ => Ok(None),
    }
}

/* 消费 < / > 开头的重定向运算符并返回语义类型。 */
fn consumeRedirectionOperator(
    chars: &[char],
    index: &mut usize,
    line: &mut usize,
    column: &mut usize,
) -> Result<shellRedirectionOp, shellError> {
    let opLine = *line;
    let opColumn = *column;
    let first = bump(chars, index, line, column);
    let next = chars.get(*index).copied();
    match first {
        '<' => {
            if next == Some('<') {
                return Err(shellError::parse(
                    "不支持 heredoc / here-string (<<)",
                    opLine,
                    opColumn,
                ));
            }
            if next == Some('>') {
                return Err(shellError::parse("不支持读写重定向 (<>)", opLine, opColumn));
            }
            if next == Some('&') {
                return Err(shellError::parse(
                    "不支持输入描述符复制 (<&)",
                    opLine,
                    opColumn,
                ));
            }
            Ok(shellRedirectionOp::read)
        }
        '>' => {
            if next == Some('>') {
                bump(chars, index, line, column);
                Ok(shellRedirectionOp::append)
            } else if next == Some('&') {
                bump(chars, index, line, column);
                Ok(shellRedirectionOp::duplicateOutput)
            } else {
                Ok(shellRedirectionOp::write)
            }
        }
        _ => unreachable!("仅由 < 或 > 进入"),
    }
}
