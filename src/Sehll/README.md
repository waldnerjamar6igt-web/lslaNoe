# Sehll —— lslaNoe 内嵌 Shell 解析与执行引擎

位置：`src/Sehll/`
定位：运行在核心进程内的 Shell 解析、会话状态与执行引擎，服务于内嵌交互终端、脚本化调用与统一安全策略收口。

> 目录名保持项目既有拼写 `Sehll`。

---

## 1. 设计目标与边界

```text
调用方（核心进程内 REPL / 核心嵌入的 Shell 入口）
                  │
                  ▼
            shellEngine
      ┌───────────┼────────────┬─────────────┐
      │           │            │             │
 shellParser  shellExecutor  shellSession  shellCancelToken
      │           │            │
 shellLexer   ┌───┴────────────┴──────────────┐
              │     唯一安全策略出口            │
              │  shellPolicy::authorize        │
              └───┬────────────┬──────────────┘
                  │            │
           shellBuiltins   shellExternal   shellRedirection
                  │            │              │
                  └──────┬─────┴──────────────┘
                         ▼
                API 抽象层（crate::API）
        apiOperations / commandParser / apiPresenter
                         │
                         ▼
        commandService / queryService（核心业务）
```

设计约束：

- **同进程**：会话状态（cwd、变量、导出集合、别名、历史、最近退出状态）由 `shellSession` 在当前进程内维护，不依赖外部常驻进程。
- **统一执行点**：任何可能产生副作用的简单命令，都必须在 `shellExecutor::executeSimple` 中经过 `shellPolicy::authorize` 恰好一次；放行后才允许读/写文件、调用外部进程、调用核心 API 或修改会话状态。
- **不绕过核心**：所有 lslaNoe 业务指令委托 `apiOperations::execute`，门锁、事务与领域规则仍归核心 `commandService` / `queryService` 及自动备份模块。
- **纯解析/纯展开**：词法分析、语法分析与变量展开不访问文件系统、不执行命令替换、不做通配符匹配。
- **可随时响应**：`shellCancelToken` 可在另一线程触发，执行器在列表项、条件链分支与管道阶段之间协作式中断；默认 OS 外部执行器每 5ms 轮询并终止子进程。
- **零外部依赖**：Shell crate 自身仅依赖核心 crate `lslaNoe`，未引入额外第三方库。

---

## 2. 模块结构

```text
Sehll/
├── Cargo.toml                  独立同进程验证/复用 crate（依赖核心 lslaNoe）
├── lib.rs                      独立 crate 根：重导出核心 API 并挂载 mod.rs
├── mod.rs                      模块导出；也可直接作为核心模块挂载
├── shellError.rs               解析/执行/外部错误类型
├── shellCancel.rs              跨线程协作式中断令牌
├── shellAst.rs                 AST、变量名合法性
├── shellLexer.rs               词法分析器（位置、引号、转义、变量、重定向、注释）
├── shellParser.rs              语法分析器（列表/条件链/管道/简单命令/赋值/重定向）
├── shellExpansion.rs           只读变量展开与无引号字段拆分
├── shellSession.rs             进程内会话状态
├── shellPolicy.rs              统一安全策略 trait、请求模型与默认配置
├── shellExternal.rs            外部命令 runner trait、默认 OS runner
├── shellRedirection.rs         重定向准备与输出路由
├── shellBuiltins.rs            内建命令
├── shellExecutor.rs            执行器（唯一策略调用点、管道/条件链/列表）
├── shellEngine.rs              引擎门面与公开 API
├── shellEngineTest.rs          14 项集成测试
└── README.md                   本文档
```

命名遵循项目约定：文件、类型、函数、字段、枚举变体均为小驼峰，不使用下划线。

---

## 3. 执行流程

`shellEngine::executeLine` / `executeScript` 每次调用：

1. 清除上一轮中断令牌与退出请求；
2. `shellParser::parse` 生成 `shellScript`；解析失败返回退出码 `2` 与 `shell: <位置>: <原因>`，无任何副作用；
3. `shellExecutor::run` 执行脚本：
   - **列表**（`;` / 换行）：顺序执行；失败不阻止后续命令；遇到 `exit` 或取消立即停止；
   - **条件链**（`&&` / `||`）：按上一条实际退出码决定是否执行下一管道；
   - **管道**（`|`）：阶段间顺序执行，前一阶段 stdout 字节作为下一阶段 stdin；stderr 汇总；最后阶段退出码作为管道状态；前置 `!` 取反；
   - **简单命令**：
     1. 别名展开（仅允许替换为单条简单命令，递归检测与深度上限 32）；
     2. 赋值右侧/命令词/重定向目标展开（纯只读）；
     3. 归类：内建、API 指令（`repo` / `version` / `auto` 经核心 `commandParser` 解析）、外部命令、仅赋值、仅重定向；
     4. **唯一安全策略判定** `shellPolicy::authorize`；
     5. 放行后准备重定向（读输入、预创建/截断输出文件）；
     6. 分发：内建 / `apiOperations::execute` + `apiPresenter` / 外部 runner / 会话赋值；
     7. 输出按文件描述符落点路由，写文件失败追加 stderr 并将退出码置为失败；
4. 返回 `shellRunResult { stdout, stderr, exitCode, exitRequested, cancelled }`。

### 3.1 API 错误码到 Shell 退出码

| API `apiErrorCode` | Shell 退出码 |
|---|---|
| `parseError` / `illegalArgument` / `unsupported` | `2` |
| 其他 API 错误（`illegalState` / `backupPathUnreachable` / `io` / `db` / `other`） | `1` |

`repo verify <repoId>` / `version verify <versionId>` 的 `parseError`（缺少/多余参数或非整数编号）与 `illegalArgument`（`没有这个仓库 : <id>` / `没有这个版本 : <id>`）均映射为 `2`；检验报告 `healthy=false`（输出 `status: damaged` 的结构化报告）属于成功响应，仍由 `apiPresenter` 正常呈现且 Shell 退出码为 `0`。

### 3.2 Shell 自身退出码

| 退出码 | 含义 |
|---|---|
| `0` | 成功 |
| `1` | 一般执行失败（内建失败、重定向/IO 失败、别名展开失败等） |
| `2` | 语法/参数解析错误、内建用法错误 |
| `126` | 安全策略拒绝 |
| `127` | 外部命令执行失败/无法启动 |
| `130` | 协作式中断 |

---

## 4. 支持的 Shell 子集

### 4.1 语法

- 列表分隔：`;`、换行；
- 条件链：`&&`、`||`；
- 管道：`|`；
- 逻辑取反：管道前 `!`（可连续取反）；
- 注释：词首 `#` 至行尾；
- 引号与转义：单引号、双引号、反斜杠转义、行续接 `\` + 换行；
- 变量展开：`$NAME`、`${NAME}`、`$?`（最近状态）、`$$`（进程号）；
- 无引号变量值按空白字段拆分；双引号/转义内保持单字段；空引号保留空字段；
- 赋值：
  - 仅赋值命令 `NAME=value` 持久化写入当前会话变量；
  - 命令前缀 `NAME=value cmd` 仅作为该命令的临时环境（外部命令可见，不写入会话）；
- 别名：`alias name=value` 仅接受可解析为单条简单命令的替换文本，支持参数追加与递归保护；
- 重定向：
  - `< file`（仅 fd 0）
  - `> file`、`>> file`、`2> file`、`2>> file`
  - `2>&1`、`1>&2`、`>&-` / `2>&-`（复制当前目标或丢弃）
  - 重定向按从左到右顺序应用；`2>&1 >file` 与 `>file 2>&1` 语义不同；
  - 输出重定向到文件时，目标在策略放行后预创建/截断，命令输出按当前 fd 落点追加写入。

### 4.2 内建命令

| 命令 | 说明 |
|---|---|
| `:` / `true` / `false` | 空操作、成功、失败 |
| `echo [-n] <text...>` | 输出文本（不解释反斜杠转义） |
| `pwd` | 显示当前会话工作目录 |
| `cd [path\|-]` | 切换会话 cwd；无参数用 `HOME`；`-` 返回上一个 cwd 并打印 |
| `export [NAME[=VALUE]...]` | 无参数查看导出变量；有参数标记/设置导出变量 |
| `unset <NAME...>` | 删除变量与导出标记 |
| `set` | 无参数列出全部会话变量（当前不支持选项） |
| `env` | 无参数列出导出环境快照 |
| `alias [NAME=VALUE...]` | 定义别名；无参数列出全部；`alias NAME` 查看单个 |
| `unalias <NAME...\|-a>` | 删除别名或清空全部别名 |
| `history [-c]` | 查看带编号历史或清空历史 |
| `read [-r] <NAME...>` | 从 stdin 读取一行，按空白赋值；最后一个变量接收剩余字段 |
| `exit [code]` | 请求结束当前会话；缺省使用 `lastStatus`；退出码按 `& 0xff` 归一化 |
| `help` | 显示 Shell 内建说明 + 核心 API 指令帮助 |

API 指令由核心 `commandParser` 解析并委托 `apiOperations::execute`：覆盖 `repo ...`、`version ...`、`auto ...`；其中 `repo generate` 支持 `--interval <minutes>` 与 `--no-auto`，`auto` 支持状态查询、启停、单仓库/全局间隔设置与 `auto help`；只读校验命令 `repo verify <repoId>` 与 `version verify <versionId>` 也在其中，`help` 会拼接 `commandParser::usageLines()` 展示这两条用法。

### 4.3 明确不支持

为避免绕过统一策略与并发修改会话，以下语法在解析期或执行前直接报错/不实现：

- 后台作业 `&`（会破坏进程内会话状态的串行一致性）；
- 命令替换 `` `...` `` 与 `$(...)`（避免隐式派生命令绕过策略）；
- heredoc / here-string `<<`、`<<<`；
- 通配符 glob、算术展开、位置参数 `$1`、子 shell 括号；
- `if` / `for` / `while` / 函数定义等复合控制流；
- 管道不创建子 shell：阶段在同一进程顺序执行，因此 `echo x | read v` 后 `$v` 在当前会话可见（与 POSIX 子 shell 语义不同，这是同进程会话设计的明确取舍）。

---

## 5. 会话状态 `shellSession`

字段全部驻留当前进程：

| 字段 | 说明 |
|---|---|
| `cwd` | 当前工作目录 |
| `previousCwd` | `cd -` 使用的上一个目录 |
| `variables` | 会话变量表 |
| `exported` | 导出变量名集合 |
| `aliases` | 别名表 |
| `history` | 交互输入历史（默认上限 500） |
| `lastStatus` | 最近一次命令/管道退出状态（`$?`） |
| `maxHistory` | 历史条数上限 |

- `shellSession::new()` 创建隔离会话：不自动继承宿主环境变量，避免隐式暴露；
- 需要继承时显式链式调用 `inheritProcessEnvironment()`；
- `executeLine` 自动记录非空历史；`executeScript` 不记录；
- 每次 `executeLine`/`executeScript` 开始都会重置 `exitRequested` 与取消令牌，便于宿主复用引擎继续交互；宿主也可通过 `isExitRequested()` 决定退出 REPL。

---

## 6. 统一安全策略

### 6.1 唯一执行点

`shellExecutor::executeSimple` 在完成纯展开与命令归类后构造 `policyRequest`，仅调用一次 `shellPolicy::authorize`：

```rust
pub struct policyRequest<'a> {
    pub kind: &'a shellCommandKind,
    pub argv: &'a [String],
    pub cwd: &'a Path,
    pub redirections: &'a [resolvedRedirection],
    pub assignmentNames: &'a [String],
}

pub enum shellCommandKind {
    builtin { name: String },
    api { request: apiRequest },
    external { program: String },
    assignment { names: Vec<String> },
    redirectionOnly,
}
```

- 策略判定在重定向准备、文件读写、外部进程启动、API 调用与会话修改之前；
- 策略被拒绝返回 `126`，stderr 输出 `shell: 策略拒绝 : <reason>`；
- API 指令在策略判定前先经核心 `commandParser` 做纯语法解析；解析失败返回 `2` 且无任何副作用、不调用策略；
- 策略实现只能做只读判定，不得递归触发 Shell 执行。

### 6.2 默认策略 `shellPolicyConfig`

```rust
let policy = shellPolicyConfig::default();
// 允许：内建命令、API 指令、变量赋值
// 禁止：外部进程、所有重定向
```

可配置项：

```rust
shellPolicyConfig {
    allowBuiltins,
    allowApiCommands,
    allowExternalCommands,
    allowRedirections,
    allowVariableAssignments,
    allowedExternalPrograms,   // Option<BTreeSet<String>> 白名单
    deniedExternalPrograms,    // 拒绝优先于白名单
    allowedBuiltins,           // Option<BTreeSet<String>>
    deniedBuiltins,
}
```

便捷构造：

- `shellPolicyConfig::default()`：安全内嵌默认（无外部进程/无文件重定向）；
- `shellPolicyConfig::trusted()`：全部放行（可信交互场景）；
- `.withExternalPrograms([...])`：开启外部命令并限定白名单；
- `.withRedirections(true)`：允许重定向；
- `.withDeniedBuiltins([...])` / `.withDeniedExternalPrograms([...])`：追加拒绝名单。

`shellPolicyConfig::allowApiCommands` 统一允许或拒绝所有 API 指令（含 `repo verify` / `version verify`）；置为 `false` 时返回 `126` 且不会调用 API。

也可自行实现 `shellPolicy`，基于 `cwd`、重定向目标、argv 与 API 请求做更细粒度路径/参数/用户权限判定。

---

## 7. 外部命令执行器

```rust
pub trait externalCommandRunner: Send + Sync {
    fn run(
        &self,
        invocation: &externalInvocation<'_>,
    ) -> Result<externalResult, shellError>;
}
```

- 默认实现 `osCommandRunner::run`（模块级自由函数，以函数指针实现 `externalCommandRunner`）：`Command` 显式设置 cwd 与导出环境（`env_clear` + 传入快照）、字节级 stdin/stdout/stderr、Unix 信号退出码映射为 `128 + signal`；
- 等待期间每 5ms 检查取消令牌，取消时 kill 子进程并返回退出码 `130`；
- 测试或宿主可注入自定义 runner（沙箱、容器、权限降级、远程执行等），统一策略仍由 Shell 层判定。

---

## 8. 接入方式

### 8.1 作为独立同进程库（当前可直接构建/测试）

`Sehll/Cargo.toml` 通过路径依赖核心 `lslaNoe`，`lib.rs` 重导出核心 `API` 后挂载 `mod.rs`。调用方或核心二进制可把 `lslaNoeShell` 作为普通库依赖链接，仍与核心运行在同一进程内：

```toml
[dependencies]
lslaNoeShell = { path = "src/Sehll" }
```

### 8.2 作为核心 crate 模块挂载

`mod.rs` 及其子模块全部使用 `crate::API::...`，与核心现有 `API` 模块路径一致。若要把源码直接编入核心 crate，只需在核心 `lib.rs` 增加一行：

```rust
pub mod Sehll;
```

（按本次约束，未在 `Sehll/` 之外写任何文件；该行由宿主在允许时接入。）

### 8.3 典型用法

```rust
use lslaNoe::API::{apiOperations, apiPresenter};
use lslaNoeShell::{shellEngine, shellPolicyConfig};

// api 可为 apiService<...>（实现 apiOperations）
let policy = shellPolicyConfig::default()
    .withRedirections(true)
    .withExternalPrograms(["git", "ls"]);

let mut shell = shellEngine::withPolicy(api, policy);
let cancelHandle = shell.cancelHandle(); // 可交给信号/超时线程调用 cancel()

loop {
    let line = readLine(); // 宿主输入来源
    let result = shell.executeLine(&line);

    print!("{}", result.stdoutText());
    eprint!("{}", result.stderrText());

    if result.exitRequested {
        break;
    }
}

// 若已有 API 响应需要统一呈现，仍可复用 apiPresenter::renderResult
```

`shellEngine` 还提供：

- `withDefaultPolicy(api)` / `withPolicy(api, policy)` / `withPolicyAndRunner(api, policy, runner)` / `new(api, Arc<dyn shellPolicy>, Arc<dyn externalCommandRunner>)` / `withSession(...)`；
- `session()` / `sessionMut()`、`api()` / `apiMut()`、`cancelHandle()`、`prompt()`、`isExitRequested()`、`resetExitRequested()`；
- `executeLine(&str)`、`executeScript(&str)`；
- `shellRunResult` 提供 `stdout`/`stderr` 字节、`exitCode`、`exitRequested`、`cancelled` 以及 `stdoutText()` / `stderrText()` / `succeeded()`。

---

## 9. 响应性与取消

- 单次调用同步返回结果；解析与展开无阻塞；
- `shellCancelToken` 是 `Arc<AtomicBool>` 轻量句柄，可在任意线程调用 `cancel()`；
- 执行器在列表项、条件链分支、管道阶段开始处检查取消；一旦取消，停止后续执行并返回退出码 `130`、`cancelled = true`；
- 默认 OS 外部执行器在子进程等待循环中轮询取消并 kill；
- 核心 API 调用本身是同步的，Shell 层不强行抢占其内部执行；若核心 API 可能长时间阻塞，建议宿主在调用侧配合核心自身取消/超时能力；
- 不支持后台 `&` 作业：会话状态与核心逻辑必须同进程串行维护，避免并发修改 cwd/变量/别名与 API 端口。

---

## 10. 构建与测试

```bash
cd src/Sehll
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt -- --check
```

当前测试：`14 passed, 0 failed`，覆盖：

- 词法/语法、引号/转义、重定向解析与不支持语法拒绝；
- API 委托、API 错误映射与解析错误不触发副作用；
- API-backed `repo verify` / `version verify` 的路由、策略、呈现与退出码（`parseError` → `2`，`healthy=false` 报告仍退出 `0`，策略拒绝 `126`）；
- 自动备份 `auto ...` 命令与 `repo generate --interval/--no-auto` 经 API 派发；
- 变量/赋值/无引号字段拆分、`$?`、`$$`、临时环境与持久化赋值；
- `;`、`&&`、`||`、`!`、管道与同进程 `read` 状态共享；
- 重定向策略拒绝、文件写入/追加、输入重定向、`2>`、`2>&1`、顺序敏感复制、仅重定向命令、错误路径；
- 外部命令策略拒绝/白名单、环境快照、cwd、stdin 管道、退出码与失败；
- 内建命令全量路径、cd/pwd、历史、别名（含递归与复合命令拒绝）、`read`、`exit`；
- 统一策略入口调用次数与拒绝时不产生副作用；
- 协作式中断与下一次执行重置；
- 默认 OS 外部执行器真实子进程执行与退出码映射。

---

## 11. 后续可扩展方向

- 自定义 `shellPolicy` 的路径白名单/只读根/用户角色策略示例；
- 外部 runner 流式输出与增量呈现（当前管道/捕获按阶段字节缓冲）；
- 更丰富参数展开（`${VAR:-default}`、`${#VAR}` 等）；
- 可选的命令历史持久化接口（由宿主提供存储，不在引擎内隐式落盘）；
- 若未来引入后台作业，需先在核心层提供会话状态串行化与事务化快照机制。
