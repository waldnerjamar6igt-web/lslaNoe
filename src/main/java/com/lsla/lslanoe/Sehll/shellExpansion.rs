use super::shellSession;
use super::{shellWord, wordPart};

/* 只读、无副作用的单词展开器。
变量展开不执行命令替换、不访问文件系统，也不做通配符匹配；
无引号变量值会按空白做字段拆分，带引号或转义内容保持单个字段。 */
pub struct shellExpansion;

impl shellExpansion {
    /* 解析单个变量的值：支持 $?、$$ 与普通会话变量；未设置变量展开为空串。 */
    pub fn resolveVariable(name: &str, session: &shellSession) -> String {
        match name {
            "?" => session.lastStatus.to_string(),
            "$" => std::process::id().to_string(),
            _ => session.variables.get(name).cloned().unwrap_or_default(),
        }
    }

    /* 单词单值展开：用于赋值右侧与重定向目标，不进行空白字段拆分。 */
    pub fn expandWordSingle(word: &shellWord, session: &shellSession) -> String {
        let mut result = String::new();
        for part in &word.parts {
            match part {
                wordPart::literal { text, quoted: _ } => result.push_str(text),
                wordPart::variable { name, quoted: _ } => {
                    result.push_str(&Self::resolveVariable(name, session));
                }
            }
        }
        result
    }

    /* 命令词展开：无引号变量展开按空白拆分为多个字段；空引号保留空字段。 */
    pub fn expandWordFields(word: &shellWord, session: &shellSession) -> Vec<String> {
        let mut fields = Vec::new();
        let mut current = String::new();
        let mut hasField = false;

        for part in &word.parts {
            match part {
                wordPart::literal { text, quoted } => {
                    if *quoted || !text.is_empty() {
                        current.push_str(text);
                        hasField = true;
                    }
                }
                wordPart::variable { name, quoted } => {
                    let value = Self::resolveVariable(name, session);
                    if *quoted {
                        current.push_str(&value);
                        hasField = true;
                    } else {
                        for ch in value.chars() {
                            if ch.is_whitespace() {
                                if hasField {
                                    fields.push(std::mem::take(&mut current));
                                    hasField = false;
                                }
                            } else {
                                current.push(ch);
                                hasField = true;
                            }
                        }
                    }
                }
            }
        }

        if hasField {
            fields.push(current);
        }
        fields
    }

    /* 若单词完全由未加引号的同一字面量组成，则返回其文本；用于别名与 ! 识别。 */
    pub fn unquotedLiteralText(word: &shellWord) -> Option<String> {
        let mut text = String::new();
        for part in &word.parts {
            match part {
                wordPart::literal {
                    text: literal,
                    quoted: false,
                } => text.push_str(literal),
                _ => return None,
            }
        }
        Some(text)
    }
}
