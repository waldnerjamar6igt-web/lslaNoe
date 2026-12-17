# lslaNoe API 抽象操作层文档

版本：`0.12.0`
位置：`src/main/java/com/lsla/lslanoe/API/`（core crate 内模块 `lslaNoe::API`）
定位：**只做对外操作抽象与适配**，不修改核心 `domain` / `applicationService` 的业务逻辑，不重新实现业务规则；除 `lib.rs` 增加 `pub mod API;` 接线外不触碰其他核心文件。

---

## 1. 设计定位与边界

```text
CLI 前端项目 / Shell 指令调用方
              │
              ▼
        lslaNoe::API（API 抽象层）
   ┌──────────┼───────────┬────────────┐
   │          │           │            │
解析器      统一请求/响应   统一执行入口   统一呈现/错误码
commandParser  apiRequest   apiService    apiPresenter
              apiResponse   apiOperations apiError
   │
   ▼
applicationService（业务编排：commandService / queryService）
   │
   ▼
domain（纯业务逻辑：repo / version / file / versionDiffEngine）
```

核心边界：

- `domain`：纯业务逻辑；
- `applicationService`：用例编排、门锁与事务边界；
- `API`：面向 CLI 前端与 Shell 指令的抽象层，负责请求/响应、参数解析、错误收敛、文本呈现；
- API 层不新增业务判定，不直接操作锁或事务，不修改核心组件。

---

## 2. 目录结构

```text
src/main/java/com/lsla/lslanoe/API/
├── API.md                      本文档
├── mod.rs                      模块导出、核心类型/端口重导出、测试挂载
├── apiError.rs                 稳定错误码与统一错误
├── apiRequest.rs               统一请求枚举
├── apiResponse.rs              统一响应枚举与写结果记录
├── apiOperations.rs            前端可依赖的抽象操作 trait
├── apiService.rs               标准实现（委托 commandService/queryService）
├── apiBootstrap.rs             默认运行时装配（appPaths + sqliteRuntime + openDefaultApi）
├── commandParser.rs            CLI 参数与 Shell 单行指令解析
├── apiPresenter.rs              文本行呈现
└── apiLayerTest.rs             双入口、调度、错误码、呈现测试（#[cfg(test)]）
```

命名遵循核心项目约定：文件名、类型名、方法名均为小驼峰，不使用下划线。

---

## 3. 快速接入

API 层作为 core crate 的 `API` 模块存在，外部 CLI 前端只需依赖 `lslaNoe` 本体（或在同 crate 内直接 `use crate::API::...`）：

```rust
use lslaNoe::API::{apiService, apiPresenter};
```

API 层需要由上层装配核心端口（Mapper / ChunkManager）。`apiService` 构造函数签名：

```rust
impl<m: commandMapper, q: queryMapper + Clone, c: chunkManager, l: lockManager>
    apiService<m, q, c, l>
{
    pub fn new(
        mapper: m,
        queryMapper: q,
        chunkManager: c,
        lockManager: l,
        tempChunkRoot: PathBuf,
    ) -> Self;

    pub fn withRepoLock(
        mapper: m,
        queryMapper: q,
        chunkManager: c,
        tempChunkRoot: PathBuf,
    ) -> apiService<m, q, c, repoLockManager>;
}
```

- `tempChunkRoot` 由装配层按 XDG / FHS 解析后传入（普通用户 `$XDG_CACHE_HOME/lslaNoe/temp`，系统模式 `/var/cache/lslaNoe/temp`）；领域层与 commandService 不自行读取系统路径。
- `queryMapper` 需要实现 `Clone`：`commandService` 与 `queryService` 各持一份只读端口副本，两份必须指向同一份底层存储视图（共享状态的轻量克隆）。
- `withRepoLock` 使用核心默认进程内门锁 `repoLockManager`；如需自定义锁实现，使用 `new`。
- 如已有装配好的服务，可用 `apiService::fromServices(commandService, queryService)`，不要求 `queryMapper: Clone`。

### 默认运行时装配（CLI 推荐入口）

`openDefaultApi()` 统一解析 XDG / FHS 路径并装配 SQLite、日志与默认门锁，软件本体与持久化数据分离：

```rust
use lslaNoe::API::{openDefaultApi, apiPresenter};

let mut api = openDefaultApi().expect("初始化默认运行时失败");

// CLI 模式：argv（不含程序名）
let args: Vec<String> = std::env::args().skip(1).collect();
let result = api.executeCliArgs(&args);
for line in apiPresenter::renderResult(&result) {
    println!("{line}");
}

// Shell 指令模式：单行文本
let result = api.executeShellLine("repo list");
for line in apiPresenter::renderResult(&result) {
    println!("{line}");
}
```

路径规则摘要（详见 README 与 `Infru/system/appPaths.rs`）：

- 普通用户默认 XDG：数据库 `~/.local/share/lslaNoe/lslaNoe.db`、日志 `~/.local/state/lslaNoe/logs/lslaNoe.log`、临时 chunk `~/.cache/lslaNoe/temp`；
- 系统模式 `LSLA_PROFILE=system`：数据库 `/var/lib/lslaNoe/lslaNoe.db`、日志 `/var/log/lslaNoe/lslaNoe.log`、临时 chunk `/var/cache/lslaNoe/temp`；
- 显式覆盖：`LSLA_DATA_DIR` / `LSLA_CONFIG_DIR` / `LSLA_STATE_DIR` / `LSLA_CACHE_DIR` / `LSLA_LOG_DIR`（绝对路径）。

示例（自定义端口装配，伪代码）：

```rust
use std::path::PathBuf;
use lslaNoe::API::{apiService, apiPresenter};

let mut api = apiService::withRepoLock(
    commandMapperImpl,
    queryMapperImpl,
    chunkManagerImpl,
    PathBuf::from("/path/to/lslaNoe/temp"),
);
```

---

## 4. 两种操作方式

两种入口最终都解析为同一个 `apiRequest`，再走同一个 `apiService::execute`，因此能力、校验、错误码与语义一致。

### 4.1 CLI 模式

```rust
let args: Vec<String> = std::env::args().skip(1).collect();
let result = api.executeCliArgs(&args);
```

- 参数为 argv 数组，**不含程序名**；
- 无参数、`--help`、`-h`、`help` 返回帮助响应；
- 路径作为单个 argv 传入，由外层 shell 负责路径引号处理。

### 4.2 Shell 指令模式

```rust
let result = api.executeShellLine("repo generate \"/tmp/my data\"");
```

- 单行文本，API 内置分词器；
- 支持单引号 `'...'`、双引号 `"..."`、反斜杠转义；
- 引号未闭合、末尾悬空转义符会返回 `parseError`；
- 空行或只有空白返回帮助响应；
- 含空格的路径推荐使用引号：`repo restore 12 "/tmp/out dir"`。

### 4.3 统一命令文法

| 操作 | Shell / CLI 参数形式 |
|---|---|
| 帮助 | `help`（或 CLI：`--help` / `-h` / 无参数） |
| 创建仓库 | `repo generate <targetPath>` |
| 备份仓库 | `repo backUp <repoId>` |
| 还原版本 | `repo restore <versionId> <targetPath>` |
| 删除版本 | `repo removeVersion <versionId>` |
| 删除仓库 | `repo remove <repoId>` |
| 维护路径状态 | `repo maintainPathStatus <repoId>` |
| 列仓库 | `repo list` |
| 仓库详情 | `repo detail <repoId>` |
| 版本分页 | `repo versions <repoId> [page] [size]`（默认 `page=1,size=20`） |
| 仓库统计 | `repo stats <repoId>` |
| 版本详情 | `version detail <versionId>` |
| 版本对比 | `version diff <beforeVersionId> <afterVersionId>` |

整数参数非法、参数个数不符、未知命令/子命令均返回 `parseError`；页码正数等业务校验仍由 `queryService` 完成并返回 `illegalArgument`。

---

## 5. 统一请求模型 `apiRequest`

```rust
pub enum apiRequest {
    help,
    generateRepo { targetPath: PathBuf },
    backUpRepo { repoId: i64 },
    restoreVersionTo { versionId: i64, targetPath: PathBuf },
    removeVersion { versionId: i64 },
    removeRepo { repoId: i64 },
    maintainRepoPathStatus { repoId: i64 },
    listRepos,
    getRepo { repoId: i64 },
    listVersions { repoId: i64, page: i32, size: i32 },
    getVersion { versionId: i64 },
    getRepoStats { repoId: i64 },
    cmpVersionDiff { versionIdBefore: i64, versionIdAfter: i64 },
}
```

## 6. 统一响应模型 `apiResponse`

```rust
pub enum apiResponse {
    help(Vec<String>),
    repoCreated(repoCreatedResult),
    versionBackedUp(versionBackedUpResult),
    versionRestored(versionRestoredResult),
    versionRemoved(versionRemovedResult),
    repoRemoved(repoRemovedResult),
    repoPathStatusMaintained(repoPathStatusMaintainedResult),
    reposListed(Vec<repoSummary>),
    repoFetched(repoDetail),
    versionsListed(page<versionSummary>),
    versionFetched(versionDetail),
    repoStatsFetched(repoStats),
    versionDiffed(versionDiff),
}
```

写用例响应记录：

| 类型 | 字段 |
|---|---|
| `repoCreatedResult` | `repoId: i64`, `targetPath: Option<PathBuf>`, `pathStatus: pathStatus`, `generateTime: instant` |
| `versionBackedUpResult` | `repoId: i64`, `versionId: i64` |
| `versionRestoredResult` | `versionId: i64`, `targetPath: PathBuf` |
| `versionRemovedResult` | `versionId: i64` |
| `repoRemovedResult` | `repoId: i64` |
| `repoPathStatusMaintainedResult` | `repoId: i64`, `change: pathStatusChange` |

查询用例直接复用核心只读模型，并由 `lslaNoe::API` 重导出：

- `repoSummary`, `repoDetail`, `page<versionSummary>`, `versionDetail`, `repoStats`, `versionDiff`;
- `fileSummary`, `folderNodeView`, `versionSummary`;
- `pathStatus`, `pathStatusChange`, `instant`。

---

## 7. 类型化方法 API

除统一 `execute` 外，`apiService` 还提供一一对应的类型化方法：

| 方法 | 返回 |
|---|---|
| `generateRepo(&mut self, targetPath: &Path)` | `apiResult<repoCreatedResult>` |
| `backUpRepo(&mut self, repoId: i64)` | `apiResult<versionBackedUpResult>` |
| `restoreVersionTo(&mut self, versionId: i64, targetPath: &Path)` | `apiResult<versionRestoredResult>` |
| `removeVersion(&mut self, versionId: i64)` | `apiResult<versionRemovedResult>` |
| `removeRepo(&mut self, repoId: i64)` | `apiResult<repoRemovedResult>` |
| `maintainRepoPathStatus(&mut self, repoId: i64)` | `apiResult<repoPathStatusMaintainedResult>` |
| `listRepos(&self)` | `apiResult<Vec<repoSummary>>` |
| `getRepo(&self, repoId: i64)` | `apiResult<repoDetail>` |
| `listVersions(&self, repoId: i64, page: i32, size: i32)` | `apiResult<page<versionSummary>>` |
| `getVersion(&self, versionId: i64)` | `apiResult<versionDetail>` |
| `getRepoStats(&self, repoId: i64)` | `apiResult<repoStats>` |
| `cmpVersionDiff(&self, versionIdBefore: i64, versionIdAfter: i64)` | `apiResult<versionDiff>` |

统一入口与便捷入口：

```rust
pub fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse>;
pub fn executeCliArgs(&mut self, args: &[String]) -> apiResult<apiResponse>;
pub fn executeShellLine(&mut self, line: &str) -> apiResult<apiResponse>;
```

### 抽象操作契约 `apiOperations`

CLI 前端与 Shell 调度器可仅依赖 trait，而不绑定具体端口类型：

```rust
pub trait apiOperations {
    fn execute(&mut self, request: apiRequest) -> apiResult<apiResponse>;

    fn executeCliArgs(&mut self, args: &[String]) -> apiResult<apiResponse> { ... }
    fn executeShellLine(&mut self, line: &str) -> apiResult<apiResponse> { ... }
}
```

`apiService` 实现该 trait；可直接使用 `&mut dyn apiOperations`。

---

## 8. 错误模型 `apiError`

```rust
pub struct apiError {
    pub code: apiErrorCode,
    pub message: String,
}

pub type apiResult<t> = Result<t, apiError>;
```

错误码映射：

| `apiErrorCode` | `name()` | 来源 |
|---|---|---|
| `illegalState` | `illegalState` | 核心 `error::illegalState` |
| `illegalArgument` | `illegalArgument` | 核心 `error::illegalArgument` |
| `backupPathUnreachable` | `backupPathUnreachable` | 核心 `error::backupPathUnreachable` |
| `io` | `io` | 核心 `error::io` |
| `db` | `db` | 核心 `error::db` |
| `unsupported` | `unsupported` | 核心 `error::unsupported` |
| `other` | `other` | 核心 `error::other` |
| `parseError` | `parseError` | API 层命令解析失败 |

错误实现 `Display`、`std::error::Error`，可通过 `error.code.name()` 做稳定分支，通过 `error.message` 展示。

---

## 9. 文本呈现 `apiPresenter`

`apiPresenter` 是纯静态工具，不写终端，返回 `Vec<String>`，CLI 与 Shell 可逐行打印：

```rust
pub struct apiPresenter;

impl apiPresenter {
    pub fn render(response: &apiResponse) -> Vec<String>;
    pub fn renderResult(result: &apiResult<apiResponse>) -> Vec<String>;
    pub fn renderError(error: &apiError) -> Vec<String>;
}
```

- 写用例输出简洁结果行；
- 查询用例复用 `queryService::queryFormatter`，保持与核心一致的呈现口径；
- 版本对比输出总账、chunk 总账、逐文件/逐目录变化与 notes；
- 失败输出 `错误 [<code>]: <message>`；
- 调用方也可以**不调用** `apiPresenter`，直接读取 `apiResponse` 的结构化字段自行渲染。

---

## 10. 并发与生命周期语义

- `apiService` 的写方法需要 `&mut self`，读方法需要 `&self`；多个线程共享时由调用方用互斥锁保护或按连接/会话隔离实例。
- 写用例的门锁等待、事务提交/回滚、异常释放锁等语义完全由核心 `commandService` 保留，API 层不重复实现也不绕过。
- 读用例无锁、无事务，属于某一刻的视图，与核心 `queryService` 一致。
- API 层不缓存结果、不持有业务状态。

---

## 11. 构建、测试与文档

```bash
# 检查 lib（含 API 模块）
cargo check --lib

# 运行 API 层集成测试（作为 lib 单元测试挂载）
cargo test --lib API::apiLayerTest

# 运行全部核心 + API 测试
cargo test

# 生成 rustdoc 文档
cargo doc --no-deps
```
