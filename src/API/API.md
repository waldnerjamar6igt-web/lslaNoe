# lslaNoe API 抽象操作层文档

版本：`0.2.1`
位置：`src/API/`（core crate 内模块 `lslaNoe::API`）
定位：**只做对外操作抽象与适配**，不修改核心 `domain` / `applicationService` 与 `autoBackup` 的业务逻辑，不重新实现业务规则。

---

## 1. 设计定位与边界

```text
CLI 前端项目 / Shell 指令调用方
              │
              ▼
        lslaNoe::API（API 抽象层）
   ┌──────────┼───────────┬────────────┬──────────────┐
   │          │           │            │              │
解析器      统一请求/响应   统一执行入口   统一呈现/错误码   自动备份适配
commandParser  apiRequest   apiService    apiPresenter   autoCommand
              apiResponse   apiOperations apiError
   │
   ├──► applicationService（业务编排：commandService / queryService）
   │       └──► domain（纯业务逻辑：repo / version / file / versionDiffEngine）
   └──► module::autoBackup（autoCli / scheduleService / statusQuery）──► Core 白名单用例
```

核心边界：

- `domain`：纯业务逻辑；
- `applicationService`：用例编排、门锁与事务边界；
- `autoBackup`：独立自动备份模块，负责 `ab_*` 表、计划启停/间隔、定时执行、状态查询与守护进程；API 只委托其用例与格式化，不复制业务规则；
- `API`：面向 CLI 前端与 Shell 指令的抽象层，负责请求/响应、参数解析、错误收敛、文本呈现；
- API 层不新增业务判定，不直接操作锁或事务，不修改核心组件。

---

## 2. 目录结构

```text
src/API/
├── API.md                      本文档
├── mod.rs                      模块导出、核心类型/端口重导出、测试挂载
├── apiError.rs                 稳定错误码与统一错误
├── apiRequest.rs               统一请求枚举
├── apiResponse.rs              统一响应枚举与写结果记录
├── apiOperations.rs            前端可依赖的抽象操作 trait
├── apiService.rs               标准实现（委托 commandService/queryService 与 autoBackup）
├── apiBootstrap.rs             默认运行时装配（appPaths + sqliteRuntime + 自动备份运行时 + openDefaultApi）
├── commandParser.rs            CLI 参数与 Shell 单行指令解析
├── apiPresenter.rs              文本行呈现
└── apiLayerTest.rs             双入口、调度、错误码、呈现、只读校验与自动备份集成测试（#[cfg(test)]）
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
- 如已有装配好的服务，可用 `apiService::fromServices(commandPorts, queryMapper)`，不要求 `queryMapper: Clone`。
- `withAutoBackupRuntime(runtime: AutoBackupRuntime)` 注入自动备份运行时（`store` / `gateway` / `lockPath`）；默认装配 `openDefaultApi()` 已自动打开并注入（与 Core 共用同一数据目录和 `lslaNoe.db`，自动备份使用自有 `ab_*` 表）。自定义装配未注入时，`auto` 命令返回 `illegalState`，`generateRepo` 不附加自动备份摘要。

### 默认运行时装配（CLI 推荐入口）

`openDefaultApi()` 统一解析 XDG / FHS 路径并装配 SQLite、日志、默认门锁与自动备份默认运行时，软件本体与持久化数据分离：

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
| 创建仓库 | `repo generate <targetPath> [--interval <minutes>] [--no-auto]` |
| 备份仓库 | `repo backUp <repoId>` |
| 还原版本 | `repo restore <versionId> <targetPath>` |
| 删除版本 | `repo removeVersion <versionId>` |
| 删除仓库 | `repo remove <repoId>` |
| 维护路径状态 | `repo maintainPathStatus <repoId>` |
| 列仓库 | `repo list` |
| 仓库详情 | `repo detail <repoId>` |
| 版本分页 | `repo versions <repoId> [page] [size]`（默认 `page=1,size=20`） |
| 仓库统计 | `repo stats <repoId>` |
| 仓库检验 | `repo verify <repoId>` |
| 版本详情 | `version detail <versionId>` |
| 版本对比 | `version diff <beforeVersionId> <afterVersionId>` |
| 版本检验 | `version verify <versionId>` |
| 自动备份状态 | `auto status [repoId] [--page N] [--size M]` |
| 启用自动备份 | `auto enable <repoId>` |
| 停用自动备份 | `auto disable <repoId>` |
| 设置单仓库间隔 | `auto set-interval <repoId> <minutes>`（20..43200 分钟） |
| 恢复默认间隔 | `auto reset-interval <repoId>` |
| 设置全局默认间隔 | `auto set-global-interval <minutes>`（20..43200 分钟） |
| 自动备份帮助 | `auto help`（`auto` / `auto --help` / `auto -h` 等价） |

`repo generate` 默认启用自动备份并立即尝试首次基线备份；`--interval` 指定初始单独间隔，`--no-auto` 仍执行基线备份但开关保持停用。整数参数非法、参数个数不符、未知命令/子命令与 `repo generate` / `auto` 参数校验失败（如间隔不在 20..43200 分钟、`auto status` 同时给出 `repoId` 与 `--page/--size`）均返回 `parseError`；页码正数等业务校验由 `queryService` / `statusQuery` 完成并返回 `illegalArgument`。`repo verify` / `version verify` 缺少或多余参数、非整数编号返回 `parseError`，仓库/版本不存在返回 `illegalArgument`（`没有这个仓库 : <id>` / `没有这个版本 : <id>`）；检验报告 `healthy=false` 仍属于成功响应（`Ok`），不是 `apiError`。

---

## 5. 统一请求模型 `apiRequest`

```rust
pub enum apiRequest {
    help,
    generateRepo {
        targetPath: PathBuf,
        intervalSecs: Option<i64>,
        autoEnabled: bool,
    },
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
    verifyVersion { versionId: i64 },
    verifyRepo { repoId: i64 },
    autoCommand { command: AutoCommand },
}
```

- `generateRepo.intervalSecs` 为 `None` 表示跟随全局默认间隔；`autoEnabled` 对应 `--no-auto` 的反值。
- `AutoCommand` 由 `lslaNoe::API` 重导出，解析细节复用 `module::autoBackup::api::autoCli`；`auto help` 在响应中映射为 `apiResponse::help`。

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
    versionVerified(versionVerifyReport),
    repoVerified(repoVerifyReport),
    autoCommandResult(Vec<String>),
}
```

写用例响应记录：

| 类型 | 字段 |
|---|---|
| `repoCreatedResult` | `repoId: i64`, `targetPath: Option<PathBuf>`, `pathStatus: pathStatus`, `generateTime: instant`, `autoBackupLines: Vec<String>` |
| `versionBackedUpResult` | `repoId: i64`, `versionId: i64` |
| `versionRestoredResult` | `versionId: i64`, `targetPath: PathBuf` |
| `versionRemovedResult` | `versionId: i64` |
| `repoRemovedResult` | `repoId: i64` |
| `repoPathStatusMaintainedResult` | `repoId: i64`, `change: pathStatusChange` |

查询用例直接复用核心只读模型，并由 `lslaNoe::API` 重导出：

- `repoSummary`, `repoDetail`, `page<versionSummary>`, `versionDetail`, `repoStats`, `versionDiff`;
- `fileSummary`, `folderNodeView`, `versionSummary`;
- `chunkIssueKind`, `chunkIssueVO`, `chunkUsageVO`, `repoVerifyReport`, `versionVerifyReport`;
- `pathStatus`, `pathStatusChange`, `instant`。

---

## 7. 类型化方法 API

除统一 `execute` 外，`apiService` 还提供一一对应的类型化方法：

| 方法 | 返回 |
|---|---|
| `generateRepo(&mut self, targetPath: &Path)` | `apiResult<repoCreatedResult>`（等价于默认启用自动备份、跟随全局间隔） |
| `generateRepoWithOptions(&mut self, targetPath: &Path, intervalSecs: Option<i64>, autoEnabled: bool)` | `apiResult<repoCreatedResult>` |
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
| `verifyVersion(&self, versionId: i64)` | `apiResult<versionVerifyReport>` |
| `verifyRepo(&self, repoId: i64)` | `apiResult<repoVerifyReport>` |
| `runAutoCommand(&mut self, command: AutoCommand)` | `apiResult<Vec<String>>`（需要已装配 `AutoBackupRuntime`，`AutoCommand::Help` 除外） |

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

自动备份模块的错误同样通过 `error -> apiError` 映射；命令行解析失败统一为 `parseError`。`repo verify` / `version verify` 的仓库/版本不存在映射为 `illegalArgument`（`没有这个仓库 : <id>` / `没有这个版本 : <id>`），参数个数或整数编号非法映射为 `parseError`；检验报告 `healthy=false` 表示块损坏，但仍为成功响应（`Ok`），不是 `apiError`。错误实现 `Display`、`std::error::Error`，可通过 `error.code.name()` 做稳定分支，通过 `error.message` 展示。

---

## 9. 文本呈现 `apiPresenter`

`apiPresenter` 是模块级自由函数集合，不写终端，返回 `Vec<String>`，CLI 与 Shell 可逐行打印：

```rust
pub mod apiPresenter {
    pub fn render(response: &apiResponse) -> Vec<String>;
    pub fn renderResult(result: &apiResult<apiResponse>) -> Vec<String>;
    pub fn renderError(error: &apiError) -> Vec<String>;
}
```

- 写用例输出简洁结果行；`repoCreated` 的 `autoBackupLines` 追加在创建结果行之后；
- 查询用例复用 `queryService::queryFormatter`，自动备份命令复用 `autoCli` 的格式化结果，保持与各自模块一致的呈现口径；
- 版本对比输出总账、chunk 总账、逐文件/逐目录变化与 notes；
- `versionVerified` / `repoVerified` 直接调用 Core `formatVersionVerify` / `formatRepoVerify`，输出英文 `{}` 结构化检验报告：仓库维度包含 `repoId` / `status` / 版本总数 / 受损版本数 / `repoChunks` / `damagedChunks` 及受损版本与受损文件区块，版本维度包含 `versionId` / `repoId` / `status` / `versionChunks` / `damagedChunks` 及受损文件区块；所有 chunk 计数按 repo/version/file 去重，不显示 chunk hash、受损等级、孤儿块/未保护风险段，健康时对应区块为空 `{}`；`healthy=false` 同样走正常呈现；
- 失败输出 `错误 [<code>]: <message>`；
- 调用方也可以**不调用** `apiPresenter`，直接读取 `apiResponse` 的结构化字段自行渲染。

---

## 10. 并发与生命周期语义

- `apiService` 的写方法需要 `&mut self`，读方法需要 `&self`；多个线程共享时由调用方用互斥锁保护或按连接/会话隔离实例。
- 写用例的门锁等待、事务提交/回滚、异常释放锁等语义完全由核心 `commandService` 保留，API 层不重复实现也不绕过。
- 读用例无锁、无事务，属于某一刻的视图，与核心 `queryService` 一致。
- `verifyVersion` / `verifyRepo` 同属只读校验用例，与读用例一样不取锁、不开事务、不调用写端口；`verifyVersion` 只检查该版本在 `file_chunks` 引用的去重块，`verifyRepo` 检查全仓去重引用块、孤儿块（库存但未被任何版本 `file_chunks` 引用）与未保护块（被 `file_chunks` 引用但仓库 `version_chunk_refs` 未登记）；`healthy` 仅在存在 `missing` / `hashMismatch` / `unreadable` 的 `issues` 时为 false，孤儿块/未保护块仍保留在报告字段中、不改变 `healthy` 且默认不在结构化文本中展示；空目录版本 0 文件 0 引用合法 `healthy=true`。多次端口调用之间不是同一数据库快照，并发删除可能短暂表现为缺失，不为此加锁。
- API 层不缓存结果；默认装配持有的自动备份运行时仅用于委托自动备份用例，业务规则与事务仍由 Core / autoBackup 组件负责。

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

`apiLayerTest` 覆盖 `repo verify` / `version verify` 的双入口解析、帮助清单、类型化方法与错误码，以及 SQLite 运行时的篡改块检测、只读性与报告呈现。
