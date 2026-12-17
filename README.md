# lslaNoe（Rust）

版本化备份仓库项目，从 Java / Spring Boot / Maven 工程转换为 Rust（Cargo）工程。
模块划分、组件职责边界与设计说明按当前 Rust 实现维护；源码注释、模块文档与测试说明均已同步到实际行为。

## 当前职责与实现要点

- **分层结构**：`applicationService` 负责用例编排，`domain` 承载领域对象与持久化接口（`domain/mapper` 只定义领域业务层需要的操作），`Infru` 承载与计算机系统、数据库底层交互的组件（`Infru/system` 为系统底层工具、`Infru/hash` 为 chunk 内容哈希、`Infru/mapper` 为 `domain/mapper` 的具体实现）；分包沿用按职责收敛的 `others/` 结构。
- **路径与数据分离（FHS / XDG）**：
  - `Infru/system/appPaths.rs` 统一解析运行时可写路径；软件本体（可执行文件、源码/安装目录）只读，不承载数据库、日志或临时文件。
  - 普通用户默认遵循 XDG：数据 `$XDG_DATA_HOME/lslaNoe`（默认 `~/.local/share/lslaNoe`，数据库文件 `lslaNoe.db` 及其 WAL/SHM 同目录）；配置 `$XDG_CONFIG_HOME/lslaNoe/config.toml`（默认 `~/.config/lslaNoe`）；状态与日志 `$XDG_STATE_HOME/lslaNoe`（日志 `logs/lslaNoe.log`）；缓存与临时 chunk `$XDG_CACHE_HOME/lslaNoe/temp`（默认 `~/.cache/lslaNoe/temp`）。
  - 系统模式（`LSLA_PROFILE=system`）遵循 FHS：数据 `/var/lib/lslaNoe/lslaNoe.db`、配置 `/etc/lslaNoe/config.toml`、日志 `/var/log/lslaNoe/lslaNoe.log`、临时 chunk `/var/cache/lslaNoe/temp`、运行时 `/run/lslaNoe`。
  - 显式覆盖优先：`LSLA_DATA_DIR`、`LSLA_CONFIG_DIR`、`LSLA_STATE_DIR`、`LSLA_CACHE_DIR`、`LSLA_LOG_DIR`（均为应用级目录，必须绝对路径）；`LSLA_LOG_MODE` / `LSLA_LOG_FILE` / `LSLA_LOG_LEVEL` / `LSLA_LOG_SAMPLE` 保留；按 XDG 规范，相对路径的 XDG 变量被忽略并回退默认值。
  - `API::openDefaultApi()` 提供默认装配：解析 appPaths → 初始化日志 → 通过 `sqliteRuntime` 打开数据目录中的 SQLite → 注入 `paths.tempChunkRoot` 构造服务。
- **Mapper（commandMapper / queryMapper）**：
  - `domain/mapper` 为接口定义：只声明领域业务层需要的持久化操作，不包含具体数据库实现；
  - 具体实现位于 `Infru/mapper`：`sqliteStore` 管理单个 SQLite 数据库文件（元数据与 chunk 内容同库；连接参数含 `foreign_keys = ON`、`journal_mode = WAL`、`synchronous = FULL`、`busy_timeout = 5s`；数据库身份 `application_id = 0x4C534C41`、结构版本 `user_version = 1`）；`sqliteMapper` 实现 `commandMapper` / `queryMapper`，`sqliteChunkManager` 实现 `chunkManager`；schema v1 含 `repos`、`repo_version_refs`、`versions`、`version_files`、`file_chunks`、`folder_nodes`、`version_chunk_refs`（表1）、`chunk_identities`（表2）、`chunks`、`auto_backup`；
  - 负责数据库内的元信息与引用关系：repo 行、version 行、文件/文件夹元信息、表1（chunkHash-versionId）、表2（chunkHash-intnlFileId）、pathStatus、自动备份设置，并提供显式事务原语 `beginTransaction` / `commitTransaction` / `rollbackTransaction`。
  - `queryMapper.getRepoIdForVersion(versionId)` 是纯只读查询，仅供 `commandService` 在按版本取锁前解析 `repoId` 锁键；不参与取锁或还锁。
  - 不持有、不直接读写也不删除任何 chunk 内容（chunk 存储于 SQLite，由 ChunkManager 在同一事务中操作）。
  - 是 `Repo` 与 `Version` 的唯一装配入口，但业务对象不持有 Mapper。
- **ChunkManager**：
  - 接口定义在 `domain/mapper/chunkManager.rs`，具体实现在 `Infru/mapper/sqliteChunkManager.rs`；
  - 独占负责 SQLite 中 chunk 内容的增删改查与相关输出操作：`writeChunk`、`readChunk`、`insertChunk`、`saveForCleanHeadLessChunk`、`removeRepoChunks`、`listHashesFor`、`bytesOfRepo`。
  - 要求实现类型 `Send + Sync`；`writeChunk` 幂等且并发调用安全。
  - 不自行开启、提交或回滚事务；与 Mapper 共享 SQLite 事务，由 `commandService` 统一编排。
- **显式事务编排（commandService）**：
  - `generateRepo`、`backUpRepo`、`removeVersion`、`removeRepo`、`maintainRepoPathStatus` 均在入口显式 `beginTransaction`，全部成功后出口 `commitTransaction`；任一步失败或提交失败则 `rollbackTransaction`。
  - 需要门锁的流程按“取锁 → 开事务 → 编排 → 提交/回滚 → 显式还锁”执行；`generateRepo` 与 `maintainRepoPathStatus` 天生并发安全，不取锁。
  - `removeVersion` 在同一事务内同时完成版本删除与无头 chunk 清理，不再保留独立的 `cleanHeadlessChunk` 公开接口。
  - `restoreVersionTo` 为只读流程，不开启写事务。
  - Mapper 与 ChunkManager 的事务状态共享：回滚同时恢复表1、表2、版本/repo 元数据与 SQLite 中的 chunk 内容。
  - `temp/<versionId>` 暂存文件目前不纳入事务。
- **门锁机制（applicationService/lock）**：
  - 包内收口锁请求 `lockRequest`/`lockKind`、锁端口 `lockManager`、进程内实现 `repoLockManager` 与锁守卫 `lockGuard`；只有 `commandService` 显式调用取锁/还锁，其它组件不直接接触锁。
  - 锁表状态按兼容性归并为 `online`（backUp 与 restore 共享计数）、`removeVersions`（删版本共享计数）与 `removeRepo` 独占标记，不再按 versionId 建表；`commandService` 内部以私有原语 `runLocked` / `runTransaction` / `runLockedTransaction` / `repoIdOfVersion` 收口取锁、事务与还锁流程，公开用例只保留业务编排与结果日志。
  - 以 `repoId` 为锁容器并按操作类型判定兼容性：同 repo 多个 `backUpRepo` 可并行；多个 `removeVersion`（含相同版本）可并行；`backUpRepo` 与任意 `removeVersion` / `removeRepo` 互斥；`restoreVersionTo` 与同 repo 任意 `removeVersion` / `removeRepo` 互斥，但与同 repo `backUpRepo` 可并行；`removeRepo` 与同 repo 上所有持锁操作互斥。
  - `removeVersion` / `restoreVersionTo` 先经 `queryMapper.getRepoIdForVersion` 取锁键，再由 `commandService` 显式 `acquire(request)`，正常路径在事务提交/回滚或还原完成后显式 `release(guard)`；执行异常时由 `lockGuard` 的 `Drop` 兜底释放。
  - `tryAcquire` 保留“让路”语义，供未来自动流程经 `commandService` 使用；`maintainRepoPathStatus` 天生并发安全不经过锁。
- **备份流程（backUpRepo）**：
  - `mapper.generateVersion` 装配版本并声明式装载当前仓库 chunk 集合 `chunkHashsOfRepo`（表1 忽略 versionId 去重）与历史身份表 `identityVerification`（表2）。
  - `Version.initBackUp(tempChunkRoot)` 不接收 `chunkManager`；临时根目录由装配层注入（普通用户 `$XDG_CACHE_HOME/lslaNoe/temp`，系统模式 `/var/cache/lslaNoe/temp`），在其下创建并清理 `<versionId>` 临时目录；多线程调用 `File.initBackUp(..., tempChunkFolderPath)` 完成切分、身份投票，并把仓库当前尚无的 chunk 暂存到该临时目录（`create_new` 使并发重复 chunk 自动跳过）。
  - 随后在同一个 SQLite 事务内并行执行 `mapper.finishGenerateVersion` 与 `chunkManager.insertChunk`；`finishGenerateVersion` 遍历全部 File 的 chunkHashList 去重写表1，并写表2；Version 自身不持有 `versionChunkHash` 字段。
  - 完成后清理临时目录；临时目录本身不纳入事务。
- **无头 chunk 清理（并入 removeVersion，同一事务）**：
  - `commandService.removeVersion` 入口开启事务；`mapper.removeVersion` 删除版本元数据、表1 行并返回所属 `repoId`。
  - 同一事务内 `mapper.getRepoForCleanChunk(repoId)` 装载 `chunkHashsOfRepo`（当前引用）与 `chunkHashOfRepoHistory`（历史身份去重），`chunksWaitingDlt` 初始为空。
  - `Repo.cleanHeadlessChunk` 计算 `chunkHashOfRepoHistory - chunkHashsOfRepo` 并存入 `chunksWaitingDlt`。
  - `mapper.saveForCleanHeadLessChunk` 清除表2命中行；`chunkManager.saveForCleanHeadLessChunk` 删除 SQLite 中对应的 chunk 内容。
  - 清理任一步失败时，版本删除与表2/chunk 变更一起回滚；仍被其他版本引用的 chunk 保留。
  - 未装载事实集合的 Repo 执行清理会返回 `illegalState`，避免空集合误判全库。
- **删除语义**：
  - `removeVersion` 删除版本元数据与表1，并在同一事务中自动清理因此变成无头的 chunk 与表2 身份行；仍被其他版本引用的 chunk 不行删。
  - `removeRepo` 在同一个事务内分两步：`mapper.removeRepo` 删除库内数据与引用，`chunkManager.removeRepoChunks` 删除该仓库全部 chunk 内容。
- **日志系统（层级作用域日志）**：`Infru/system/logging.rs` 提供幂等初始化的全局层级日志器，入口在应用启动、`commandService` 装配与 `queryService` 装配时自动调用。
  - 生产环境（console 模式）：所有级别以 JSON Lines 单流输出到 stdout，由 systemd 的 journald 统一收集；不再按级别拆分 stdout/stderr，以避免同一 trace 的顺序被两个流打乱。
  - 文件模式遵循 XDG / FHS：普通用户默认 `$XDG_STATE_HOME/lslaNoe/logs/lslaNoe.log`，系统模式 `/var/log/lslaNoe/lslaNoe.log`；固定 10 MB 轮转并保留 5 份（`.1` ~ `.5`），无需额外配置。
  - 测试环境（自动识别测试可执行文件或设置 `LSLA_LOG_TEST`）：输出到系统临时目录下按进程隔离的目录，不写项目根目录。
  - 支持环境变量覆盖：`LSLA_LOG_MODE`（`console` / `file`）、`LSLA_LOG_DIR`（绝对路径）、`LSLA_LOG_FILE`、`LSLA_LOG_LEVEL`（默认 `info`）、`LSLA_LOG_SAMPLE`（仅 debug/trace 的采样分母，默认 `1` 表示全量）。
  - 单行 JSON 结构：固定字段 `ts`（RFC3339 UTC）、`level`、`thread`、`traceId`、`spanId`、`parentSpanId`、`depth`、`useCase`、`flowPath`、`event`、`message`、`durationMs`、`fields`、`truncated`；`flowPath` 用 `用例 > 流程` 表达层级，`fields` 为结构化键值，敏感字段掩码、超长字段与消息截断。
  - 层级模型：一次用例调用为一个 trace；`commandService` 的 `generateRepo`、`backUpRepo`、`restoreVersionTo`、`removeVersion`、`removeRepo`、`maintainRepoPathStatus` 与 `queryService` 的 `listRepos`、`getRepo`、`listVersions`、`getVersion`、`getRepoStats`、`cmpVersionDiff` 为根 span；事务、门锁、装载、领域处理、落库、比对等内部调用为子 span；工作线程通过捕获上下文继承同一 traceId 与 parentSpanId。
  - 级别纪律：用例开始/成功 `INFO`，子流程完成 `INFO`、开始/失败 `DEBUG`；用例失败只在根出口以 `ERROR` 记录一次，并携带 `failedSpan` 与 `error`，子流程不重复记录错误；panic 由根出口补记 ERROR 后继续展开；高频文件/chunk 细节为 `DEBUG`/`TRACE`。
  - 范围：`autoBackup` 相关模块不在本轮日志接入范围内。
- **测试支撑（全部使用 SQLite）**：`testSupport.rs` 通过 `sqliteStore::open` 为每个测试创建独立临时数据库与独立临时 chunk 根目录，`newSqlitePair` 让 `sqliteMapper` 与 `sqliteChunkManager` 共享同一个 `Arc<sqliteStore>`，因此回滚会同时恢复表1/表2、版本/repo 元数据与 SQLite 中的 chunk 内容；测试数据库通过 `sqlite_sequence` 将版本自增起点置于进程内唯一区间，避免并行测试版本号冲突；所有测试统一装配真实 `repoLockManager`（`noLock` 已移除）；回归用例覆盖备份失败以及 `removeVersion` 清理失败后表1、表2、chunk 与版本元数据的完整复原。`Infru/system/appPathsTest.rs` 覆盖 XDG 默认/自定义、FHS 系统模式、显式覆盖与非法路径；`sqlitePersistenceTest.rs` 额外验证 appPaths 装配下数据库位于数据目录、临时 chunk 位于缓存目录且不落项目目录。
- **压力与并发模拟测试**：`stressSupport.rs` 使用真实 SQLite 持久化实现封装出线程安全 `stressMapper` / `stressChunkManager`，并提供单写事务门、调用暂停与事件观测点；`stressCommandServiceTest.rs` 以多线程共享真实门锁与 SQLite 存储，覆盖同仓多备份并行、同仓多删版本并行、备份阻塞删版本/删仓库、还原阻断同库任意删版本/删仓库但允许备份、备份/清理失败回滚并释放锁、panic 守卫自动释放锁、多轮备份-删版本循环收敛以及全场景混合压力一致性。
- **queryMapper 纯查询测试**：`queryMapperTest.rs` 直接覆盖 `queryMapper` 全部九个只读方法（身份档/元信息档、同仓校验、对比快照、自动备份、repoId 解析、引用转发、只读无副作用与返回值脱钩）；`queryServicePureQueryTest.rs` 用真实 SQLite `sqliteMapper` 驱动 `queryService` 的仓库、分页、版本详情、统计、版本对比及命令变更后的纯查询视图一致性。

## 目录结构（按职责收敛的分包）

- `src/main/java/com/lsla/lslanoe/` —— 主代码
  - `lslaNoeApplication.rs`、`lib.rs`、`main.rs`
  - `error.rs` —— 全工程统一错误模型
  - `Infru/` —— 基础设施层（与计算机系统和数据库底层交互的组件）
    - `system/`：`appPaths.rs`、`logging.rs`、`pathUtil.rs`、`posix.rs`、`time.rs` —— 系统底层组件（appPaths 负责 XDG / FHS 路径解析）
    - `hash/`：`chunkHashes.rs` —— SHA-256 内容哈希工具
    - `mapper/`：`sqliteSchema.rs`、`sqliteCodec.rs`、`sqliteStore.rs`、`sqliteChunkManager.rs`、`sqliteMapper.rs`、`sqliteRuntime.rs` —— `domain/mapper` 接口的 SQLite 具体实现与按 appPaths 的运行时装配
  - `applicationService/`
    - `commandService/`：`commandService.rs`
    - `lock/`：`lockManager.rs`、`lockRequest.rs`、`repoLockManager.rs`、`lockGuard.rs`
    - `queryService/`：`queryService.rs`、`queryFormatter.rs`、`fileVO.rs`、`folderNodeVO.rs`、`versionVO.rs`
    - `others/` —— 支撑编排组件
      - `autoMaintenance/`：`autoRepoBackUper.rs`、`autoRepoMaintainer.rs`
      - `repoManageEngine/`：`repoManageEngine.rs`
  - `domain/`
    - `mapper/`：`commandMapper.rs`、`queryMapper.rs`、`chunkManager.rs` —— 只定义持久化接口，具体实现见 `Infru/mapper`
    - `repository/`
      - `repo/`：`backupPathUnreachableException.rs`、`pathStatus.rs`、`pathStatusChange.rs`、`repo.rs`、`repoFactory.rs`
      - `version/`：`version.rs`、`versionFactory.rs`
      - `others/` —— 支撑仓库模型组件
        - `metainfo/`：`chunkBoundaryDetector.rs`、`file.rs`、`fileIdGenerator.rs`、`folderStructure.rs`、`rollingHashBoundaryDetector.rs`、`targetTreeScanner.rs`、`voteCounter.rs`
    - `versionDiffEngine/`：`versionDiffEngine.rs`
      - `others/` —— 差异结果模型与变更类型
        - `chunkDelta.rs`、`contentChange.rs`、`diffSummary.rs`、`fileDiff.rs`、`folderDiff.rs`、`metadataChange.rs`、`versionDiff.rs`
- `src/test/java/com/lsla/lslanoe/` —— 测试代码，对应调整后的主代码分包
  - `lslaNoeApplicationTests.rs`
  - `applicationService/commandService/`：`concurrentBackUpTest.rs`、`headlessChunkCleanTest.rs`、`operationLayerTest.rs`、`serialUseCaseFlowTest.rs`、`stressCommandServiceTest.rs`、`stressSupport.rs`
  - `applicationService/queryService/`：`queryServiceTest.rs`、`queryServicePureQueryTest.rs`
  - `domain/mapper/`：`queryMapperTest.rs`
  - `domain/repository/`：`pathStatusMaintainTest.rs`、`versionBackUpSignatureTest.rs`、`versionLoadScopeTest.rs`、`testSupport.rs`
  - `domain/repository/others/metainfo/`：`fileIdentityRecognitionTest.rs`、`fileIdentityVoteTest.rs`
  - `domain/versionDiffEngine/`：`versionDiffComplexScenarioTest.rs`、`versionDiffEngineTest.rs`
- `Cargo.toml` —— lib / bin 与全部测试目标（`[[test]]`）的路径声明
- `testOutPut/version-diff-report.txt` —— 复杂场景对比报告输出

## 命名与注释约定

- **整个项目一律采用小驼峰命名法（lowerCamelCase，如 `repoVersion`），不使用下划线。**
- 适用于：包 / 模块、类（struct / enum / trait / 类型别名）、枚举值、常量、函数、方法、字段、参数与局部变量，以及源文件名。
- 注解与文档随当前实现同步维护，统一使用现行 lowerCamelCase 名称与真实流程描述。
- 每个包目录的 `mod.rs` 保存包级说明；类文件通过 `#[path = "类名.rs"]` 挂入 lowerCamelCase 模块并重新导出。

## 构建与测试

```sh
cargo build
cargo test
cargo fmt
```

依赖：`sha2`（chunk 内容哈希）、`chrono`（时刻与本地时间格式化）、`libc`（POSIX 权限 / 属主属组查询）、`filetime`（还原文件与目录的修改时间）、`log`（统一日志接口，层级输出由 `Infru/system/logging.rs` 实现）、`rusqlite`（bundled SQLite，元数据与 chunk 内容持久化）。

日志说明：`cargo test` 默认写入系统临时目录下按进程隔离的日志目录（不写项目根目录）；生产运行默认以 JSON Lines 单流输出 stdout 交给 journald，文件模式遵循 XDG / FHS（`$XDG_STATE_HOME/lslaNoe/logs/lslaNoe.log` 或 `/var/log/lslaNoe/lslaNoe.log`），固定 10 MB 轮转保留 5 份。可用 `LSLA_LOG_MODE`、`LSLA_LOG_DIR`（必须绝对路径）、`LSLA_LOG_FILE`、`LSLA_LOG_LEVEL`、`LSLA_LOG_SAMPLE` 调整，测试强制文件模式可设 `LSLA_LOG_TEST=1`。

## Ubuntu 安装包

发行包只面向 Ubuntu 系发行版；`packaging/buildDeb.sh` 会检查 `/etc/os-release` 的 `ID=ubuntu`，非 Ubuntu 环境直接拒绝构建。

```sh
./packaging/buildDeb.sh
sudo apt install ./target/package/lsla-noe_0.12.0_amd64.deb
```

- 安装内容：
  - `/usr/bin/lslaNoe`：CLI 可执行文件（已接入 `API::openDefaultApi()`，支持 `--help` 与全部 API 命令）；
  - `/usr/libexec/lslaNoe/start`：systemd 启动脚本，写入 `/run/lslaNoe/lslaNoe.pid` 后 `exec lslaNoe daemon`；
  - `/usr/libexec/lslaNoe/stop`：systemd 终结脚本，优先使用 systemd 传入的 `MAINPID`，否则读取 PID 文件，发送 `SIGTERM`，超时后 `SIGKILL` 并清理 PID 文件；
  - `/usr/lib/systemd/system/lslaNoe.service`：守护服务单元，`Type=simple`、`Restart=always`，通过 `ExecStartPost` 等待 PID 文件就绪，由 `start` / `stop` 脚本管理生命周期；
  - `/usr/lib/tmpfiles.d/lslaNoe.conf`：系统目录创建与权限规则；
  - `/usr/share/doc/lsla-noe/`：README 与 copyright。
- `postinst` 会自动执行 `systemctl daemon-reload` 并 `systemctl enable --now lslaNoe.service`；升级时自动重启服务；`prerm` 在卸载或升级前停止/禁用服务。若安装环境没有运行 systemd（如容器或 chroot），安装脚本会跳过自动启动，可在宿主环境手动执行 `sudo systemctl enable --now lslaNoe.service`。
- 安装后创建系统用户 `lslaNoe` 与 FHS 目录：`/var/lib/lslaNoe`、`/var/log/lslaNoe`、`/var/cache/lslaNoe`、`/etc/lslaNoe`、`/run/lslaNoe`。
- 守护模式：`lslaNoe daemon`（内部模式）初始化日志、路径与 SQLite 后保持进程存活，收到 `SIGTERM` / `SIGINT` 时正常退出；当前循环暂不执行定期任务，后续自动备份与自动维护可接入该循环。
- 常用管理命令：`systemctl status lslaNoe.service`、`systemctl start|stop|restart lslaNoe.service`、`systemctl enable --now lslaNoe.service`、`journalctl -u lslaNoe.service -f`。
- 普通用户直接运行 `lslaNoe` 使用 XDG 路径；系统模式通过 `LSLA_PROFILE=system` 或 systemd 单元使用 FHS 路径。
- 兼容性：在 Ubuntu 26.04 上构建并验证，二进制 GLIBC 符号上限为 2.34，deb 声明依赖 `libc6 (>= 2.34)`、`libgcc-s1`、`adduser`，按 glibc 要求面向 Ubuntu 22.04 及以上 amd64；SQLite 使用 bundled 静态内置。
- 许可证：当前 `LICENSE` 与 deb `copyright` 为保留所有权利占位，正式发布前请替换为实际许可证。
