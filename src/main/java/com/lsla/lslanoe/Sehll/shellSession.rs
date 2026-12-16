use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::isValidVariableName;

/* Shell 会话状态：全部驻留在当前进程内，与核心逻辑同生命周期维护。
每个 shellEngine 持有一份独立会话；需要多会话时创建多个引擎实例。 */
#[derive(Debug, Clone)]
pub struct shellSession {
    pub cwd: PathBuf,
    pub previousCwd: Option<PathBuf>,
    pub variables: BTreeMap<String, String>,
    pub exported: BTreeSet<String>,
    pub aliases: BTreeMap<String, String>,
    pub history: Vec<String>,
    pub lastStatus: i32,
    pub maxHistory: usize,
}

impl Default for shellSession {
    fn default() -> Self {
        Self::new()
    }
}

impl shellSession {
    /* 创建隔离会话：当前目录取进程当前目录，变量为空（不自动继承宿主环境）。
    需要继承宿主环境时显式调用 inheritProcessEnvironment。 */
    pub fn new() -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            cwd,
            previousCwd: None,
            variables: BTreeMap::new(),
            exported: BTreeSet::new(),
            aliases: BTreeMap::new(),
            history: Vec::new(),
            lastStatus: 0,
            maxHistory: 500,
        }
    }

    /* 使用指定工作目录创建隔离会话。 */
    pub fn withCwd(path: impl Into<PathBuf>) -> Self {
        let mut session = Self::new();
        session.cwd = path.into();
        session
    }

    /* 显式继承当前进程环境变量并全部标记为导出。 */
    pub fn inheritProcessEnvironment(mut self) -> Self {
        for (name, value) in std::env::vars() {
            self.variables.insert(name.clone(), value);
            self.exported.insert(name);
        }
        self
    }

    /* 设置会话变量（持久化）。名字非法时返回 false。 */
    pub fn setVariable(&mut self, name: &str, value: String) -> bool {
        if !isValidVariableName(name) {
            return false;
        }
        self.variables.insert(name.to_string(), value);
        true
    }

    /* 设置并可选赋值导出变量。`value` 为 None 时仅标记导出。 */
    pub fn exportVariable(&mut self, name: &str, value: Option<String>) -> bool {
        if !isValidVariableName(name) {
            return false;
        }
        if let Some(value) = value {
            self.variables.insert(name.to_string(), value);
        }
        self.exported.insert(name.to_string());
        true
    }

    /* 删除变量与导出标记。 */
    pub fn unsetVariable(&mut self, name: &str) {
        self.variables.remove(name);
        self.exported.remove(name);
    }

    /* 读取当前已导出的变量快照（供外部命令环境使用）。 */
    pub fn exportedValues(&self) -> BTreeMap<String, String> {
        let mut values = BTreeMap::new();
        for name in &self.exported {
            if let Some(value) = self.variables.get(name) {
                values.insert(name.clone(), value.clone());
            }
        }
        values
    }

    /* 记录一条交互式输入历史，并裁剪到 maxHistory。 */
    pub fn recordHistory(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        self.history.push(trimmed.to_string());
        while self.history.len() > self.maxHistory && !self.history.is_empty() {
            self.history.remove(0);
        }
    }

    /* 清空历史。 */
    pub fn clearHistory(&mut self) {
        self.history.clear();
    }

    /* 持久化写入变量（不改变导出标记）。 */
    pub fn applyAssignment(&mut self, name: &str, value: String) {
        self.variables.insert(name.to_string(), value);
    }
}
