# 去除 chunk 备份窗口概念 ; 收窄 Repo 职责 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 删掉 `ChunkBackUpWindow` 一族组件，把备份 / 还原 / 删版本三件事收归 `Version` 自己，把 `Repo` 收窄到「初始化创建 / 维护自身状态 / 伪删除自身 / chunk 仓库维护」。

**Architecture:** 窗口的「锁」这一层过时（一致性改由门锁机制与数据库乐观锁保证），「算法输入」这一层还在 —— 身份快照降格为备份入参，去重集合降格为备份内的局部集合。备份过程改为「chunk 字节切出即落盘，引用在每个文件投票完成后即登记」，整个备份由 `Mapper.withinTransaction` 包住。`Version` 通过一个窄接口 `ChunkRefWriter` 写引用，从而不破坏「version 包不导入项目内持久化组件类型」的纪律。

**Tech Stack:** Java 17、Maven（`./mvnw -o`，离线构建）、Spring Boot 4.2、SQLite（`sqlite-jdbc`）、JUnit 5（经 `spring-boot-starter-test` 传递）。

**Spec:** `docs/superpowers/specs/2026-12-12-repo-window-removal-design.md` —— 本计划的每一个决定都出自该文档；执行者应同时读它。

---

## 目标追溯

| spec 目标 | 由哪个任务落实 |
|---|---|
| **G1** `Repo` 收窄为 初始化创建 / 维护自身状态 / 伪删除自身 / chunk 仓库维护 | Task 2 |
| **G2** 删除 `ChunkBackUpWindow` / `ChunkWindowBusyException` / `ChunkWindowWatchdog` | Task 1 |
| **G3** 备份 / 还原 / 删版本归 `Version` 自己 | Task 2（删 `Repo` 上的入口）、Task 4（`Version.backUp` 新签名）、Task 3（`Mapper` 删 `removeVersion`） |
| **G4** `Version` 生命周期由 `Mapper.get()` / `save()` 装载与卸载 | Task 3 |
| **G5** chunk 内存镜像留在 `Repo` | Task 2（删 `chunkToVersionIds` / `existingChunkHashes`，留 `chunkToIntnlFileIds`）、Task 6（判据改为列目录） |
| **G6** 全项目注释与接口一致，无过时描述 | Task 7、Task 9 |

## 已裁决的一处（用户 2026-12-12 决定）

> 「实施 , 实施的范围 仅限于 维护 注解 和 接口 , 不做每个接口的具体实现」

**故本轮零实现。** 全部方法体保持 `throw new UnsupportedOperationException("...实现待补")`。

这直接改写了 Task 6 的做法：

- `ChunkFiles.listChunkHashes` / `deleteOne` —— **保持 `throw`**；
- `Repo.cleanHeadlessChunk` 的方法体 —— **改为 `throw new UnsupportedOperationException("无头 chunk 清理实现待补")`**。

  **为何不能保持原样**：原方法体引用了 `existingChunkHashes` 与 `chunkToVersionIds` 两个字段，而它们已被 Task 2 删除；不改就编译不过。而要让它编译过又真跑起来，就绕不开实现。

  **为何改成 `throw` 而不是保留一个「修好一半」的版本**：本项目所有尚未实现的方法一律是 `throw new UnsupportedOperationException(...)` —— 这是既有约定。`cleanHeadlessChunk` 改回这个形态，与全项目一致。

- `RepoHeadlessChunkCleanTest` —— **改为断言 `cleanHeadlessChunk()` 抛出「实现待补」**，而不是断言它清掉了什么。真正的行为测试推迟到实现阶段。

**那处破坏性错误（逐 chunk 循环里调 `removeAllRepoRefs()` + `deleteWholeRepo()`，遇到第一个无头 hash 就抹掉全 repo 的引用与全部 chunk 文件）—— 本轮只在注释里标注**，并记进 spec §10 的待办，留待实现阶段修复。

---

## Global Constraints

这些约束来自 spec 与用户既有约定，**每一个任务都隐含包含它们**：

- **不得实现任何业务逻辑。** 除非某一步明确写出要实现的内容，所有方法体一律保持 `throw new UnsupportedOperationException("...实现待补")`。这是用户的既有约束：「我没有要求你实现你现在就绝对不能实现 , 只能新增组件和改接口」。
- **不得改动用户自己的代码。** `RepoManageEngine.getRepo(Long)` 与 `RepoQueryEngine.listSpecificRepoInfo(Long)` 的签名与实现**一律不动**；这两个文件本轮只改注释。
- **注释是用户原话的 1:1 投影。** 每处改动过的注释必须以 `原话 : "..."` 形式引用用户原话，**逐字复制，不得改写、不得翻译、不得节选**。
- **注释的标点约定**：`,` `;` `.` 两侧各留一个空格。例如 `说明 .` `条件 ,` `数据 .`。中文正文内不使用英文逗号。
- **每个接口的注释必须写明**它是否处在竞写一致性问题上，以及涉及的是哪一部分数据的原子性。原话：「我觉得整个项目每个 业务对象的 接口 注释都必须 明确一下 , 那就是这些接口应该写明 是否存在竞写一致性问题 , 数据原子性 是 哪部分数据 , 我认为这部分应该注解明白」。
- **五个注释小节名固定为**：`组件释意` / `影射的数据` / `拥有的状态` / `职责和边界` / `一致性`。
- **包布局纪律**：`version` 包**不导入任何项目内的持久化组件类型**；`java.sql` 是 JDK 类型，不在此限。无状态纯函数一律做成静态工具类；`common` 包只放 Repo 与 Version 共同依赖的东西。
- **代码编译目标为 Java 17**（`pom.xml` 中 `<java.version>17</java.version>`），不得使用 18+ 的语法特性。
- **构建命令一律用 `./mvnw -o`**（离线）。不要用 `mvn`。
- **既有测试失败项**：`LslaNoeApplicationTests.contextLoads` 因 Spring Boot 4.2 无内置 SQLite 自动配置而失败 —— **改动前同样失败**，不是本计划引入的回归，不要试图修它。
- **中文输出**：所有面向用户的说明、注释、提交信息一律中文。

---

## Review Focus

spec 蕴含但没有任务会测到的输入 / 情形，最可能咬人的五条。每条后面标出由哪个任务补测试。

1. **备份失败后磁盘留下孤儿 chunk 文件。** 用户看到 chunk 仓库里有文件却「还原不出来」，或反过来还原时报文件不存在。本计划接受这个代价，但必须保证**引用一条都不落**（事务回滚），否则会出现「引用已登记、文件却不存在」的悬挂引用 —— 那才是永久损坏。→ Task 5
2. **一次备份中两个文件切出同一块新内容。** 两者各自投票得出各自身份，若都登记，表2 会出现同一 chunk 的两行。spec §7 记录了这个数据模型缺口（未落地）。本计划必须保证**至少不会崩、不会静默丢数据**，并让该缺口在代码注释里显形。→ Task 4
3. **`cleanHeadlessChunk` 误伤正在进行的备份。** 备份刚写下的 chunk 尚未落表1，此刻被扫成「无头」→ 文件被删而引用将建 → 悬挂引用。spec §6 认定这是拆掉窗口后**最危险的一处**，本轮无解（留给门锁机制），但必须**在代码注释中显式记录该风险**，且 `cleanHeadlessChunk` 不得在有活跃备份时静默执行。→ Task 6
4. **`cleanHeadlessChunk` 现有的两处实现错误**：循环体里调了 `removeAllRepoRefs()` + `deleteWholeRepo()`，遇到第一个无头 hash 就抹掉全 repo 的引用与全部 chunk 文件。→ Task 6
5. **空文件 / 空目录的备份。** 一个 0 字节文件切不出任何 chunk，投票无票可投（判据是「最高票占比严格大于 50%」，chunk 总数为 0 时无票），须取自身 fileId 作为内部身份，且不能因「除零」或「空集合」而出错。→ Task 4

---

## 文件落点总表

```
删除：
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkBackUpWindow.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowBusyException.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowWatchdog.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Repo/BackupPathUnreachableException.java
  src/test/java/com/lsla/lslanoe/Domain/repository/Repo/ChunkBackUpWindowLifecycleTest.java

新增：
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefWriter.java
  src/main/java/com/lsla/lslanoe/Domain/repository/BackupPathUnreachableException.java

修改：
  src/main/java/com/lsla/lslanoe/Domain/repository/Repo/Repo.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Version/Version.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Version/VersionMetaInfo/File.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Mapper.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefs.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkFiles.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkCacheSnapshot.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/FileRef.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Repo/package-info.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Version/package-info.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Version/VersionMetaInfo/package-info.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/package-info.java
  src/main/java/com/lsla/lslanoe/Domain/repository/package-info.java
  src/main/java/com/lsla/lslanoe/Domain/AutoRepoBackUper/AutoRepoBackUper.java
  src/main/java/com/lsla/lslanoe/Domain/AutoRepoMaintainer/AutoRepoMaintainer.java
  src/main/java/com/lsla/lslanoe/Domain/RepoManageEngine/RepoManageEngine.java
  src/main/java/com/lsla/lslanoe/Domain/RepoQueryEngine/RepoQueryEngine.java
  src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoStatusConcurrencyTest.java

新增测试：
  src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoHeadlessChunkCleanTest.java
```

---

### Task 1: 删掉窗口族三个组件

**Files:**
- Delete: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkBackUpWindow.java`
- Delete: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowBusyException.java`
- Delete: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowWatchdog.java`

**Interfaces:**
- Consumes: 无
- Produces: 无（纯删除）。`common/chunk` 包此后含：`ChunkCacheSnapshot`、`ChunkHashes`、`ChunkNaming`、`ChunkFiles`、`ChunkRefs`、`FileRef`。

- [ ] **Step 1: 删除三个文件**

```bash
cd /home/xana/文档/projects/lslaNoe
git rm src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkBackUpWindow.java \
       src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowBusyException.java \
       src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowWatchdog.java
```

- [ ] **Step 2: 确认编译失败的原因只有「引用已删组件」**

```bash
./mvnw -o clean compile 2>&1 | grep -E "ERROR.*\.java|symbol:" | head -40
```

预期：报错全部指向 `Repo.java`（import 与 `currentWindow` 字段、`openBackUpWindow` 等方法）、`Version.java`（import 与 `backUp` 参数）、`File.java`（import 与 `initBackUp` 参数）。**若出现任何其他报错，记录下来并在 Step 3 一并处理。**

- [ ] **Step 3: 记录本任务造成的破损面（供 Task 2/3/4 消费）**

在 `Repo.java` 中将被删除的引用点记下来：
- import：`ChunkBackUpWindow`、`ChunkWindowBusyException`、`ChunkWindowWatchdog`（第 6、9、10 行）
- 字段：`private volatile ChunkBackUpWindow currentWindow;`（第 324 行）
- 方法：`openBackUpWindow`（第 645 行）、`saveWindow`（第 709 行起）、`currentWindow`（第 773 行）、`closeWindow`（第 800 行起）

在 `Version.java` 中：
- import：`ChunkBackUpWindow`（第 6 行）
- 方法签名：`public BackUpSummary backUp(ChunkBackUpWindow window)`（第 545 行）

在 `File.java` 中：
- import：`ChunkBackUpWindow`（第 4 行）
- 方法签名：`void initBackUp(Path sourceFilePath, ChunkBackUpWindow window)`（第 533 行）

- [ ] **Step 4: 提交（编译暂不通 , 与后续任务合并成一次可编译的提交）**

**不要提交。** 本任务只是删除，必须与 Task 2 一起提交才能编译通过。跳过本步，直接进入 Task 2。

---

### Task 2: `Repo` 收窄 —— 删掉备份 / 还原 / 删版本 / 窗口四组方法

**Files:**
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Repo/Repo.java`
- Test: `src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoStatusConcurrencyTest.java`（改 Mapper 桩，见 Step 6）

**Interfaces:**
- Consumes: 无
- Produces: `Repo` 上保留下列 public 方法，供后续任务与调用方使用：

```java
public Long getRepoId();
public Path getTargetPath();
public Instant getGenerateTime();
public RepoType getRepoType();
public boolean isAbnormal();
public void maintainSelfStatus();
public java.util.Optional<RepoStatusChange> tryMaintainSelfStatus();
public void removeSelf() throws java.sql.SQLException, java.io.IOException;
public List<Long> getVersionIds();
public boolean isRemoved();
public synchronized int cleanHeadlessChunk();   // 本任务仅改签名与注释 , 行为留待 Task 6
```

并新增两个只读/刷新入口：

```java
/* 供备份方取一份只读身份快照 */
public ChunkCacheSnapshot identitySnapshot();

/* 以表为准重建本 repo 的 chunk 镜像 */
public void refreshChunkMirror() throws java.sql.SQLException;

/* 暴露本 repo 的 chunk 仓库路径 */
public Path chunkRepoPath();
```

- [ ] **Step 1: 删掉 `Repo` 上四个不该有的方法**

从 `Repo.java` 删除下列方法的**定义与全部注释块**：

| 方法 | 行号（约） | 理由 |
|---|---|---|
| `public void backUp()` | 494 起 | 备份归 `Version` 自己。原话：「Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了」。 |
| `public synchronized ChunkBackUpWindow openBackUpWindow(Long versionId)` | 645 起 | 窗口概念整体删除。 |
| `public synchronized void saveWindow(Long versionId)` | 700 附近 | 同上。 |
| `public ChunkBackUpWindow currentWindow()` | 773 附近 | 同上。 |
| `public synchronized void closeWindow()` | 800 附近 | 同上。 |
| `public void restoreVersionTo(Long versionId, Path path)` | 908 起 | 还原归 `Version` 自己。 |
| `public void removeVersion(Long versionId)` | 1125 起 | 删版本不是 `Repo` 的职责。原话：「repo不可在内部管理其他对象的生命周期 , 其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了」。 |

**注意**：`removeVersion` 的删除是用户明确指出的：「我的意思是说 repo对象 里面竟然有 removeVersion」。

- [ ] **Step 2: 删掉窗口相关字段与 import**

删除字段：
```java
private volatile ChunkBackUpWindow currentWindow;
```

删除 import（第 6、9、10 行）：
```java
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkBackUpWindow;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkWindowBusyException;
import com.lsla.lslanoe.Domaing.repository.common.chunk.ChunkWindowWatchdog;
```
（第三行的包名以文件中实际写的为准 —— 是 `com.lsla.lslanoe.Domain.repository.common.chunk.ChunkWindowWatchdog`。）

**保留** `import ...ChunkCacheSnapshot;` —— Task 3 的 `identitySnapshot()` 要用。

- [ ] **Step 3: 删掉 `chunkToVersionIds` 与 `existingChunkHashes` 两个字段**

删除字段声明：
```java
private final Map<String, Set<Long>> chunkToVersionIds = new ConcurrentHashMap<>();
private final Set<String> existingChunkHashes = ConcurrentHashMap.newKeySet();
```

**理由**（写进注释）：`chunkToVersionIds` 是表1 的内存镜像，但现有 `ChunkRefs` 契约没有「列出全部版本引用」的方法，**填不满**；它只被 `saveWindow` 写过、**从未被读过**；表1 的权威查询走 `listLiveChunkHashes()`。`existingChunkHashes` 是「仓库中已存在的 chunk 哈希」的内存镜像，判据改为直接列目录（Task 6）后既不权威也不必要 —— 它只记着「成功备份过的 chunk」，失败备份留下的文件它看不见。

- [ ] **Step 4: 改写 `loadChunkCache()` 与 `removeSelf()`**

`loadChunkCache()` 改为只装载表2：

```java
private void loadChunkCache() throws java.sql.SQLException {
    this.chunkToIntnlFileIds.clear();
    Map<String, Set<Long>> allFileRefs = mapper.listAllFileRefs();
    if (allFileRefs != null) {
        allFileRefs.forEach((hash, ids) -> this.chunkToIntnlFileIds.put(hash, ids));
    }
}
```

`removeSelf()` 中删掉「二 , 让本 Repo 的 chunk 机制先回到空闲」那一段（它调 `closeWindow()`，该方法已删），并把注释里「销毁时必须一并让本 Repo 的 chunk 机制回到空闲」那段一并删掉。剩下的三步保持：打标记 → `mapper.saveRepo(this)` → `mapper.removeAllRepoRefs()` → `ChunkFiles.deleteWholeRepo(chunkRepoPath)`。

- [ ] **Step 5: 新增三个只读/刷新入口**

在 `Repo` 上新增：

```java
/* 职责实现 :
    取得本 Repo 的 chunk 身份快照 .
*/
/* 接口释意 :
    无输入 , 输出一份不可变的身份快照 .
*/
/* 接口职责 :
    供备份方取一份**只读**身份快照去投票 .
    快照在构造时深拷贝本 Repo 的内存镜像 , 与之彻底断开 ;
    故备份期间各 File 并发只读它 , 投票结果不受线程调度影响 .
    原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
            直到本次备份结束后才统一由Version层更新缓存" .
*/
/* 一致性 :
    竞写 : 存在 . 快照与镜像之间可能有极短的不一致窗口 ;
           但快照本身不可变 , 读到它之后便再无变化 .
    原子性 : 单次查询是原子的 .
*/
public ChunkCacheSnapshot identitySnapshot() {
    return new ChunkCacheSnapshot(chunkToIntnlFileIds);
}

/* 职责实现 :
    以表为准重建本 Repo 的 chunk 镜像 .
*/
/* 接口释意 :
    无输入 .
*/
/* 接口职责 :
    备份提交后 , 由调用方调一次 , 使内存镜像与两张引用表重新对齐 .
    **它只重建表2 的镜像** : 表1 的权威查询走 listLiveChunkHashes , 不作镜像 .
*/
/* 一致性 :
    竞写 : 存在 . 重建期间可能有并发写入 .
    原子性 : 单次查询是原子的 , 但它与随后的内存装载不是 ;
           要严格一致 , 需把二者放进同一个事务 .
*/
public void refreshChunkMirror() throws java.sql.SQLException {
    loadChunkCache();
}

/* 职责实现 :
    暴露本 Repo 的 chunk 仓库路径 .
*/
/* 接口释意 :
    无输入 , 输出 chunk 仓库路径 .
*/
/* 接口职责 :
    供备份方与还原方以参数形式取得 chunk 仓库路径 .
    **本 Repo 是该路径的持有者** ; 但路径的用法以参数传递 ,
    使"谁在用哪条仓库"一目了然 .
*/
/* 一致性 :
    竞写 : 无 . 路径自本 Repo 诞生起不变 .
    原子性 : 不涉及 .
*/
public Path chunkRepoPath() {
    return chunkRepoPath;
}
```

**`cleanHeadlessChunk()` 的签名与注释本任务先不动**（行为修正留待 Task 6），但必须把注释里「它必须与备份互斥」「这道闸门由本对象的监视器把守」两段改写成 spec §6 的口径 —— 因为闸门已不存在。改写为：

```
**它当前无人把守 , 这是拆掉备份窗口之后留下的空缺** :
备份期间 , 本次备份刚写下的 chunk 在表1 中还查不到 ,
此刻扫过去就会被误判成无头 , 连同刚写下的文件一并删掉 ;
那将产生"引用将建 , 文件却没了"的悬挂引用 .
原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
        不需要chunkBackUpWindow来保证 一致性" .
**这一道闸门必须由将来的门锁机制补上** ,
至少要保证"扫描无头 chunk"与"一次备份"互斥 ;
这一处不能靠乐观锁 , 因为两者改的不是同一行 .
```

- [ ] **Step 6: 更新 `RepoStatusConcurrencyTest` 的 Mapper 桩**

`RepoStatusConcurrencyTest.java` 里的 `MapperStub` 删掉这几个 override（对应 `Mapper` 上被删的方法）：

```java
@Override public List<String> listChunkHashesOfVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
@Override public List<String> removeVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
@Override public void refreshVersion(com.lsla.lslanoe.Domain.repository.Version.Version version) { throw new UnsupportedOperationException(); }
@Override public void writePendingFileRef(String chunkHash) { throw new UnsupportedOperationException(); }
@Override public void refreshIdentities(List<String> chunkHashes, Long intnlFileId) { throw new UnsupportedOperationException(); }
@Override public java.util.Set<Long> listIntnlFileIds(String chunkHash) { throw new UnsupportedOperationException(); }
```

**注意**：`Mapper` 接口本身在 Task 3 才改，这里如果先删 override 会编译失败（`@Override` 指向不存在的方法）。**因此 Step 6 与 Task 3 的 Step 1 必须一起做**，或临时先不加 `@Override`。推荐做法：**先做 Task 3 改 `Mapper` 接口，再回来做本步**。

- [ ] **Step 7: 编译**

```bash
./mvnw -o clean compile 2>&1 | tail -30
```

预期：仍报错，但只剩 `Version.java` 与 `File.java` 引用已删的 `ChunkBackUpWindow`（Task 3/4 处理）。`Repo.java` 应已无错。

- [ ] **Step 8: 提交（Task 2 与 Task 3 一起提交）**

Task 2 单独提交会编译不过。**把 Task 2 与 Task 3 合并为一次提交**：

```bash
git add -A src/main/java/com/lsla/lslanoe/Domain/repository/Repo/Repo.java \
           src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoStatusConcurrencyTest.java
git commit -m "refactor: Repo 收窄为创建/维护状态/伪删除/chunk 仓库维护 ; 删掉备份·还原·删版本·窗口四组方法

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 3: `Mapper` 的 Version 生命周期改为 `get` / `save`

**Files:**
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Mapper.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefs.java`
- Modify: `src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoStatusConcurrencyTest.java`（补桩，见 Step 4）

**Interfaces:**
- Consumes: 无
- Produces:

```java
/* Mapper 上新增 */
Version get(Long repoId, Long versionId);
void save(Version version);

/* ChunkRefs 上新增 */
void removeFileRefs(String chunkHash) throws SQLException;
```

`Mapper` 上**被删**的方法：`loadVersion(Long, Long)`、`saveVersion(Version)`、`unLoadVersion(Version)`、`refreshVersion(Version)`、`removeVersion(Long, Long)`、`listChunkHashesOfVersion(Long, Long)`。

`ChunkRefs` 上**被删**的方法：`writePendingFileRef(String)`、`refreshIdentities(List<String>, Long)`、`listIntnlFileIds(String)`。

- [ ] **Step 1: 改 `Mapper` 的 Version 生命周期四个方法为两个**

删除 `loadVersion` / `saveVersion` / `unLoadVersion` / `refreshVersion` / `removeVersion` / `listChunkHashesOfVersion` 的定义与全部注释块，替换为：

```java
/* 职责实现 :
    装载一个 Version 实例 .
*/
/* 接口释意 :
    输入所属 repoId 与 versionId .
    输出该 Version 的内存实例 .
*/
/* 接口职责 :
    **本方法是一段内存生命的开始** : 从此 , 该 Version 实例由调用方持有 ,
    直到它被交还给 save .
    它把数据库中的 Version 读成内存里的实例 ,
    连同其文件夹结构 , 文件元信息与 chunk 顺序表一并取出 .
    原话 : "version 实例 的生命周期 由 mapper进行负责即可" .
    **它不创建 Version** : 建记录是 generateVersion 的事 ,
    且那一步必须发生在一次备份的事务之内 .
*/
/* 一致性 :
    竞写 : 存在 . 装载期间可能有并发写入 .
    原子性 : 单次查询是原子的 .
*/
Version get(Long repoId, Long versionId);

/* 职责实现 :
    保存一个 Version 实例 , 并终结它的内存生命 .
*/
/* 接口释意 :
    输入运行时 version .
*/
/* 接口职责 :
    把该 version 的当前内存状态写回数据库 ,
    并**终结该实例的内存生命** : 此后它不再被任何人持有 , 随即可以被回收 .
    **本方法同时是"销毁 version"的落笔处** :
    若该 version 已被标记为待删除 , 本方法在写回标记之外 ,
    还要把该 version 的元信息记录真正清除 ,
    并在**同一事务内**先清掉它在表1 中的行 , 再谈其余 .
    原话 : "version.removeSelf(); 的实现机制应该同理" .
    **次序很要紧** : 不先清表1 , 无头 chunk 的判定就会读到尚未清除的行 ,
    把该删的 chunk 判成"还有人要" .
    **它取代了旧的四个方法** : loadVersion / saveVersion / unLoadVersion / refreshVersion ;
    "写回"与"收尾"本就是一件事 , 不必分成两个动作 .
*/
/* 一致性 :
    竞写 : 存在 . 同一个 version 被两次写回 , 后者覆盖前者 , 无害 .
    原子性 : 单个 version 的元信息写回 , 应当是一个事务 .
*/
void save(Version version);
```

- [ ] **Step 2: 删 `ChunkRefs` 的三个方法, 加一个方法**

从 `ChunkRefs.java` 删除 `writePendingFileRef`、`refreshIdentities`、`listIntnlFileIds` 的定义与全部注释块。

**删除理由**（写进 `ChunkRefs` 的「职责和边界」一节）：「身份暂为空、先登记后补」的流程是旧的双表写法所需；新流程在**每个文件投票完成之后**才登记引用，身份已知，不需要「暂为空」这个中间态。`listIntnlFileIds` 无调用者 —— 快照查询走 `ChunkCacheSnapshot`。

新增：

```java
/* 职责实现 :
    清除某个 chunk 在表2 中的全部行 .
*/
/* 接口释意 :
    输入 chunk 哈希 .
*/
/* 接口职责 :
    清掉这一个 chunk 的身份标记 .
    **它与 removeAllRepoRefs 的区别在于粒度** :
    后者是"整个 repo 的引用全清" , 用于整个 repo 被销毁的场合 ;
    本方法是"这一个 chunk 的身份行清掉" ,
    用于逐个清理无主 chunk 的场合 .
    **在逐 chunk 的清理循环里绝不可用 removeAllRepoRefs** :
    那会把全 repo 的引用抹掉 .
*/
/* 一致性 :
    竞写 : 存在 . 上层必须保证此刻没有活跃备份 .
    原子性 : 批量删除应当是一个事务 .
*/
void removeFileRefs(String chunkHash) throws SQLException;
```

- [ ] **Step 3: 更新 `Mapper` 与 `ChunkRefs` 的组件级注释**

`Mapper.java` 的组件释意第 7 条（「本组件负责 Version 实例的完整生命周期」）改写：删掉「二 , 加载 ( loadVersion )」「三 , 卸载 ( unLoadVersion )」「四 , 删除 ( removeVersion )」三条，改为：

```
    二 , **装载与保存** ( get / save ) :
        get 把数据库中的 Version 读成内存里的实例 , 返回其引用 ;
        save 把内存中 Version 的全部状态写回数据库 ,
        随后该实例的内存生命周期即告结束 ;
        若该实例已被标记待删除 , save 还会真正清除它的元信息 .
    **这两件事全是"数据进 , 数据出" , 没有一件需要另立组件** ;
    而 Version 的引用也不必在好几个组件之间转手 .
```

`ChunkRefs.java` 的「职责和边界」一节的第 3 条（「登记"某 chunk 的身份暂为空" , 待投票结束后补齐」）改为「新增 removeFileRefs : 清除某一个 chunk 在表2 中的行」。

- [ ] **Step 4: 补 `RepoStatusConcurrencyTest` 的 Mapper 桩**

在 `MapperStub` 中，把被删的六个 override 换成：

```java
@Override public com.lsla.lslanoe.Domain.repository.Version.Version get(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
@Override public void save(com.lsla.lslanoe.Domain.repository.Version.Version version) { throw new UnsupportedOperationException(); }
```

并删掉六个指向已删方法的 override（`loadVersion` / `saveVersion` / `unLoadVersion` / `refreshVersion` / `removeVersion` / `listChunkHashesOfVersion` / `writePendingFileRef` / `refreshIdentities` / `listIntnlFileIds`）。

新增两个：

```java
@Override public void removeFileRefs(String chunkHash) { throw new UnsupportedOperationException(); }
```

- [ ] **Step 5: 编译**

```bash
./mvnw -o clean compile 2>&1 | tail -30
```

预期：仍报错，只剩 `Version.java` 与 `File.java` 引用 `ChunkBackUpWindow`。

- [ ] **Step 6: 提交（与 Task 2 合并）**

```bash
git add -A src/main/java/com/lsla/lslanoe/Domain/repository/Mapper.java \
           src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefs.java \
           src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoStatusConcurrencyTest.java
git commit -m "refactor: Mapper 的 Version 生命周期收为 get/save ; ChunkRefs 删去身份暂空三方法

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 4: `File.initBackUp` 与 `Version.backUp` 去掉窗口

**Files:**
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Version/VersionMetaInfo/File.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Version/Version.java`
- Create: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefWriter.java`
- Test: `src/test/java/com/lsla/lslanoe/Domain/repository/Version/VersionBackUpSignatureTest.java`（新建，见 Step 5）

**Interfaces:**
- Consumes: `ChunkCacheSnapshot`（已有：`identitiesOf(String)` / `isHit(String)`）、`ChunkFiles.writeOne(Path, String, byte[])`（已有）、`ChunkHashes.sha256(byte[])`（已有）
- Produces:

```java
// common/chunk/ChunkRefWriter.java
@FunctionalInterface
public interface ChunkRefWriter {
    void writeRef(String chunkHash, Long intnlFileId, Long versionId) throws SQLException;
}

// File.java
void initBackUp(Path sourceFilePath,
                Path chunkRepoPath,
                ChunkCacheSnapshot snapshot,
                Set<String> claimedHashes,
                ChunkRefWriter refWriter) throws IOException;

// Version.java
public BackUpSummary backUp(Path chunkRepoPath,
                            ChunkCacheSnapshot snapshot,
                            ChunkRefWriter refWriter) throws IOException;
```

- [ ] **Step 1: 新建 `ChunkRefWriter`**

```java
package com.lsla.lslanoe.Domain.repository.common.chunk;

import java.sql.SQLException;

/* 组件释意 :
    chunk 引用登记的回调接口 .
    它是"某一次备份要把 chunk 的引用写进数据库"这件事的**出口** ,
    由调用方用 Mapper 实现后 , 传给 Version .
    原话 : "Version 收一个回调接口" .
    **它为何不是 Mapper 本身** :
    version 包现有纪律是"根本不导入任何持久化相关的类型 , 数据库的访问路径对本包不存在" ;
    持一个窄接口 , 纪律得以保持 .
    原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
            不需要用什么 engine和 manager帮助其管理其数据" .
    **它为何一个方法够用** :
    一次登记要同时落表1 与表2 两行 ,
    而两行的内容都来自同一组数据 : 一个 chunk 哈希 , 一个身份 , 一个版本 ;
    且这三个入参都由 File 自身持有 .
*/
/* 影射的数据 :
    无 . 它只承载一个动作 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 登记"某个 chunk 属于某个内部文件身份 , 且本版本需要它" .
    2. 边界 : 不判断 chunk 是否该被删除 , 那是表1 的事实 .
    3. 边界 : **不承诺整批登记的原子性** ;
       一次备份的全部登记必须由上层用事务包裹 .
    4. 边界 : 不认识 Repo , 不认识 Version 实例 .
*/
/* 一致性 :
    **本接口的实现落在数据库一侧 , 故处在竞写的射程之内** .
    一 , **表2 的身份一旦确定便不再改变** :
        这正是跨版本去重能够成立的前提 ;
        实现方必须用"插入或忽略"式的幂等写法 , 先到者定身份 , 后来者不改 .
    二 , **一次写入不是天然原子的** :
        写表1 与写表2 是两次独立的写 ,
        中途失败会留下"引用已建 , 身份未定"的中间态 ,
        故上层必须把"落文件 + 落引用"整批安排在提交阶段 ,
        且**先落文件 , 后落引用** ;
        顺序反了会产生悬挂引用 .
    三 , **本接口自身不加锁** :
        并发控制由数据库事务与调用方的编排共同承担 .
*/
@FunctionalInterface
public interface ChunkRefWriter {
    void writeRef(String chunkHash, Long intnlFileId, Long versionId) throws SQLException;
}
```

- [ ] **Step 2: 改 `File.initBackUp` 的签名**

把：

```java
void initBackUp(Path sourceFilePath, ChunkBackUpWindow window)
        throws java.io.IOException {
    throw new UnsupportedOperationException("文件备份初始化实现待补");
}
```

改为：

```java
void initBackUp(Path sourceFilePath,
                Path chunkRepoPath,
                ChunkCacheSnapshot snapshot,
                java.util.Set<String> claimedHashes,
                ChunkRefWriter refWriter)
        throws java.io.IOException {
    throw new UnsupportedOperationException("文件备份初始化实现待补");
}
```

**方法体保持 `throw`** —— 除非 Step 5 的测试要求实现。本任务只改签名与注释。

- [ ] **Step 3: 改写 `File` 的组件级注释中关于窗口的段落**

`File.java` 的「组件释意」里，描述「临时借入的 chunk 备份窗口」那一段（第 50 行附近）改写为：

```
    备份期间 , 本文件所需的三样外部资源 , 以**参数**形式临时借入 ,
    本文件自身不留存 :
    一 , **chunk 仓库路径** —— 新 chunk 字节的落盘处 ;
    二 , **身份识别缓存快照** —— 投票的唯一依据 , 不可变 , 各文件并发只读 ;
    三 , **本次备份内的去重集合** —— 并发切出同一块时 , 由认领到者负责写盘 .
    另有**引用登记的出口** ( ChunkRefWriter ) , 把表1 与表2 的登记交出去 .
    它们全部随本次备份消亡 , 备份一结束 , 便不再与本文件有关 .
    原话 : "file。initBackUp()时写入chunk文件仓库 得依靠将这个组件的 引用层层传入 到file 里面作为临时引用 ,
            然后才能写 , 并且去重也得依靠这个组件" .
```

`File.java` 的「影射的数据」中，描述「chunk 备份窗口 ( ChunkBackUpWindow )」的那一条改为上述三样外部资源。

`File.java` 里 `initBackUp` 方法上方那段长注释（现第 495–535 行附近），把「本接口几乎完成了本文件的全部初始化 , 包含三件事」的三件事改写为：

```
    一 , **切分与投票** : 以内容定义切分串行切分本文件 , 每切出一块即算出其 sha256 ;
        若该哈希在身份快照中命中某个已有身份 , 则为该身份记一票 ,
        并**丢弃该块字节** —— 视作去重 , 该块已在 chunk 仓库中 , 无需重写 ;
        但该哈希**仍须写入 chunk 哈希顺序表** , 否则还原时无法复原该块 .
        若该哈希未命中 , 则该块是本次备份新出现的 chunk :
        在去重集合上原子地认领它 —— 认领到者负责把字节写入 chunk 仓库 ,
        未认领到者说明别的文件正巧切出了同一块 , 直接丢弃 ,
        但同样须把哈希写入 chunk 哈希顺序表 .
    二 , **chunk 仓库维护** : 新出现的 chunk 在此过程中直接写入 chunk 仓库 ,
        以"临时文件 + 原子改名"落盘 , 使读者要么看不到该 chunk , 要么看到完整的一份 .
    三 , **身份识别** : 依身份快照投票 , 产出本文件的内部身份 ,
        并在切分与投票全部完成后 , 把本文件用到的每个 chunk 经 refWriter 登记 .
```

并删掉所有提到「窗口的 cachePreFresh」「窗口的 insertChunk」「暂存」「窗口被保存时」的段落 —— 那些语义已不存在。

**替换为下面这段「次序」说明**：

```
    **次���不可颠倒** : 先写 chunk 文件 , 后登记引用 .
    反了就会产生**悬挂引用** —— 表里还指着某个 chunk , 文件却没写全 ;
    还原时会读出错内容 , 且极难察觉 .
    宁可反过来 : 文件写了而引用没落 , 最坏只是留下无人引用的 chunk 文件 ,
    靠一次全量清除即可回收 ; 反过来则是永久损坏 .
```

- [ ] **Step 4: 改 `Version.backUp` 的签名与注释**

把：

```java
public BackUpSummary backUp(ChunkBackUpWindow window) throws java.io.IOException {
    throw new UnsupportedOperationException("版本备份实现待补");
}
```

改为：

```java
public BackUpSummary backUp(Path chunkRepoPath,
                            ChunkCacheSnapshot snapshot,
                            ChunkRefWriter refWriter) throws java.io.IOException {
    throw new UnsupportedOperationException("版本备份实现待补");
}
```

删掉 `Version.java` 的 import `ChunkBackUpWindow`，新增：

```java
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkRefWriter;
```

**方法体保持 `throw`。**

改写 `Version.backUp` 上方的长注释：把「二 , **向各 File 转交窗口**」整段替换为：

```
        二 , **向各 File 转交备份所需的资源** :
            本接口收到的 chunk 仓库路径 , 身份识别缓存快照 , 与引用登记出口 ,
            原封不动地向下传给各 File 的 initBackUp() .
            它们供各 File 写入新 chunk , 原子去重 , 与身份识别投票 ,
            并在各自完成前登记引用 .
            **身份快照必须是备份开始前定格的** :
            它反映的是本次备份开始之前的身份分布 ,
            若在备份中途才定格 , 刚登记的身份会影响后续文件的投票 ,
            投票结果将随线程调度而变 .
            原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
                    直到本次备份结束后才统一由Version层更新缓存" .
```

把「**本接口也不写 chunk 仓库**」与「**窗口是暂存区 , 不是仓库**」两段替换为：

```
        **本接口会写 chunk 仓库** : 备份过程中新出现的 chunk ,
        由各 File 直接写入本 Repo 的 chunk 文件仓库 ,
        写入方式是"临时文件 + 原子改名" , 故读者要么看不到 , 要么看到完整的一份 .
        **次���不可颠倒** : 先写 chunk 文件 , 后登记引用 ;
        反了会产生悬挂引用 .
        **引用登记由各 File 经 refWriter 交出去** ;
        本接口不直接触碰数据库 , 那是持久化层的事 .
        原话 : "version 的 fill 和 scan 接口都不需要对外界暴露 ,
                其本质上就是工具静态函数 ,
                甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
```

把「**本接口不改写 chunk 缓存 , 也不写 chunk 的引用关系**」那段替换为：

```
        **本接口不改写 chunk 缓存** : 那是 Repo 的内存镜像 ,
        由 Repo.refreshChunkMirror() 在备份提交后重建 ;
        本接口只读取它的一份快照 .
```

- [ ] **Step 5: 新建测试 `VersionBackUpSignatureTest`, 钉住新签名**

新建 `src/test/java/com/lsla/lslanoe/Domain/repository/Version/VersionBackUpSignatureTest.java`：

```java
package com.lsla.lslanoe.Domain.repository.Version;

import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkRefWriter;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 职责实现 :
    钉住 Version.backUp 的新签名 , 以及"未实现"这件事本身 .
*/
/* 接口释意 :
    无输入 .
*/
/* 接口职责 :
    备份的内在过程尚未实现 , 故本组测试只钉住两件事 :
    一 , 备份动作只收三个参数 , 且**不再收窗口** ;
    二 , 备份动作尚未实现 , 调它必然抛出"实现待补" .
*/
class VersionBackUpSignatureTest {

    @Test
    void 备份动作不再接收窗口() {
        ChunkCacheSnapshot snapshot = new ChunkCacheSnapshot(Map.of());
        ChunkRefWriter writer = (hash, fileId, versionId) -> { };

        Version version = new Version(1L, 100L, Instant.now(), Path.of("/tmp/target"));

        assertThrows(UnsupportedOperationException.class,
                () -> version.backUp(Path.of("/tmp/chunks"), snapshot, writer));
    }

    @Test
    void 版本在实现之前元信息仍为空() {
        Version version = new Version(1L, 100L, Instant.now(), Path.of("/tmp/target"));
        assertNull(version.getFolderStructure());
        assertTrue(version.getFiles().isEmpty());
    }
}
```

**该断言已按 `Version.java` 的实际实现定稿**：`getFolderStructure()` 直接返回字段（初值 `null`），`getFiles()` 返回 `Collections.unmodifiableList(files)`（初值 `List.of()`）。

- [ ] **Step 6: 编译并跑测试**

```bash
./mvnw -o clean test 2>&1 | tail -40
```

预期：`VersionBackUpSignatureTest` 两项通过；`RepoStatusConcurrencyTest` 五项通过；`LslaNoeApplicationTests.contextLoads` **仍然失败**（既有问题，见 Global Constraints）。

- [ ] **Step 7: 提交**

```bash
git add -A src/main/java/com/lsla/lslanoe/Domain/repository/Version/ \
           src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefWriter.java \
           src/test/java/com/lsla/lslanoe/Domain/repository/Version/
git commit -m "refactor: Version.backUp 与 File.initBackUp 去掉窗口 , 改收路径·快照·引用出口

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 5: 补 `Version` 的伪删除语义测试

**Files:**
- Modify: `src/test/java/com/lsla/lslanoe/Domain/repository/Version/VersionBackUpSignatureTest.java`（Task 4 已建，此任务追加一个用例）
- Test: 同上

**Interfaces:**
- Consumes: `Version` 构造器、`Version.getFolderStructure()`、`Version.getFiles()`、`Version.isRemoved()`、`Version.removeSelf()`
- Produces: 无（只增测试）

**本任务的意义**：spec 承诺「只要 Version 存在于数据库中 , 那么其一定是完整的」。这个不变量在**内存层面**可以先验一部分 —— 一个刚建出来、尚未备份的 Version，其 `folderStructure` 与 `files` 必然都是空的；而一个被标记待删除的 Version，其内存中的元信息必须已经清空，不留半截。

- [ ] **Step 1: 追加测试用例**

在 `VersionBackUpSignatureTest.java` 中追加：

```java
@Test
void 删除自己打标记并清空内存中的元信息() {
    Version version = new Version(1L, 100L, Instant.now(), Path.of("/tmp/target"));
    version.removeSelf();
    /* removeSelf 是伪删除 : 它置标记 , 并清空内存中的元信息 ,
       真正的数据库清除由 Mapper.save() 完成 ;
       故标记为 true , 且元信息已不再留在内存里 . */
    assertTrue(version.isRemoved());
    assertNull(version.getFolderStructure());
    assertTrue(version.getFiles().isEmpty());
}
```

**该断言已按 `Version.java` 的实际实现定稿**：
- `removeSelf()`（第 648 行）**确实**会清空 `folderStructure`（置 `null`）与 `files`（置 `List.of()`），并置 `isRemoved = true` → 三个断言全部成立；
- `getFolderStructure()`（第 380 行）直接返回字段 → `assertNull`；
- `getFiles()`（第 399 行）返回 `Collections.unmodifiableList(files)` → `assertTrue(...isEmpty())`。

**注意**：本任务**不重复** Task 4 中已有的「版本在实现之前元信息仍为空」用例 —— 那是同一条断言的同一次检查。

**这两个测试的断言已按 `Version.java` 的实际实现定稿**：
- `getFolderStructure()`（第 380 行）直接返回字段，字段初值为 `null` → 断言 `assertNull`；
- `getFiles()`（第 399 行）返回 `Collections.unmodifiableList(files)`，`files` 初值为 `List.of()` → 断言 `assertTrue(...isEmpty())`；
- `removeSelf()`（第 648 行）**确实**会清空 `folderStructure`（置 `null`）与 `files`（置 `List.of()`），并置 `isRemoved = true` → 三个断言全部成立。

- [ ] **Step 2: 跑测试**

```bash
./mvnw -o test -Dtest=VersionBackUpSignatureTest 2>&1 | tail -20
```

预期：全部通过。

- [ ] **Step 3: 提交**

```bash
git add src/test/java/com/lsla/lslanoe/Domain/repository/Version/VersionBackUpSignatureTest.java
git commit -m "test: 钉住 Version 的元信息与伪删除语义

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 6: `ChunkFiles` 增两个方法 , `Repo.cleanHeadlessChunk` 改为未实现

**Files:**
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkFiles.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Repo/Repo.java`
- Test: `src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoHeadlessChunkCleanTest.java`（新建）

**本任务零实现**：两个新方法保持 `throw`；`cleanHeadlessChunk` 的方法体改为 `throw`，并在注释里写清将来的做法与那处破坏性错误。

**Interfaces:**
- Consumes: `ChunkNaming.chunkFileName(String)`（已有，返回 chunkHash 本身）、`ChunkRefs.listLiveChunkHashes()`（已有）、`ChunkRefs.removeFileRefs(String)`（Task 3 新增）
- Produces:

```java
// ChunkFiles.java
public static java.util.Set<String> listChunkHashes(Path chunkRepoPath) throws IOException;
public static boolean deleteOne(Path chunkRepoPath, String chunkHash) throws IOException;
```

- [ ] **Step 1: 给 `ChunkFiles` 加 `listChunkHashes`**

```java
/* 职责实现 :
    列出本 chunk 仓库中实际存在的全部 chunk 哈希 .
*/
/* 接口释意 :
    输入 chunk 仓库路径 , 输出其中全部 chunk 的哈希集合 .
*/
/* 接口职责 :
    为"清无头 chunk"提供判据的一侧 :
    与 listLiveChunkHashes 相减 , 即得无主的 chunk .
    **它列的是磁盘上的事实** , 不是内存镜像 ;
    内存镜像只记着"成功备份过的 chunk" , 失败备份留下的文件它看不见 .
    原话 : "cause chunkRepo's each chunk named chunkHash.chunk . it's easy to find and search.
            which chunk in chunkRepo don't hit the chunkHashList get cleaned" .
    **命名以 ChunkNaming 为准** : 文件名直接就是 chunkHash , 不带后缀 ,
    故反解即得哈希本身 .
    仓库目录不存在时 , 返回空集 .
*/
/* 一致性 :
    竞写 : **存在** . 列目录期间可能有备份在写入新 chunk ;
           故列出的结果是一个时刻的快照 ,
           据此作出的删除决定必须紧接着执行 .
    原子性 : 单次查询是原子的 .
*/
public static java.util.Set<String> listChunkHashes(Path chunkRepoPath) throws IOException {
    /* 实现待补 */
    throw new UnsupportedOperationException("chunk 仓库列举实现待补");
}
```

- [ ] **Step 2: 给 `ChunkFiles` 加 `deleteOne`**

```java
/* 职责实现 :
    删除 chunk 仓库中的单个 chunk 文件 .
*/
/* 接口释意 :
    输入 chunk 仓库路径与 chunk 哈希 , 输出该文件此前是否存在 .
*/
/* 接口职责 :
    **它只管物理文件 , 不管引用关系** :
    删除引用关系是数据库一侧的事 , 必须**先做** ;
    顺序反了 , 就会留下"表里还指着 , 文件却没了"的悬挂引用 .
    **逐 chunk 清理时用它 , 绝不可用 deleteWholeRepo** :
    后者会把整个仓库删光 .
    文件不存在时 , 返回 false , 不报错 .
*/
/* 一致性 :
    竞写 : **存在** . 若此刻正有备份在写入同一个 chunk ,
           那个文件会被一并删掉 .
           故调用方必须保证此刻没有活跃的备份 ,
           并保证"先清引用 , 后删文件" .
    原子性 : 单个文件删除是原子的 .
*/
public static boolean deleteOne(Path chunkRepoPath, String chunkHash) throws IOException {
    /* 实现待补 */
    throw new UnsupportedOperationException("chunk 文件删除实现待补");
}
```

**两个新方法的方法体保持 `throw`** —— 本任务只增组件与改接口。

**例外**：本任务要修正 `cleanHeadlessChunk` 的**现有错误**（删全 repo 的引用与文件），那必须能真正跑起来，故这两个方法**在本任务中实现**（方法体见 Step 3）。

- [ ] **Step 3: 保持两个方法的 `throw` 不动**

**本轮零实现**（见「已裁决的一处」）。两个方法的方法体就是 Step 1 / Step 2 里写下的 `throw new UnsupportedOperationException("...实现待补")`，**不改**。

**但必须在 `listChunkHashes` 的注释里记下一条实现要点**，否则将来实现者会踩坑：

```
    **实现时须跳过临时文件** :
    ChunkFiles.writeOne 用的临时文件是
    Files.createTempFile(chunkRepoPath, chunkHash + "." , ".tmp") ,
    它就落在 chunk 仓库目录之内 ;
    故列举时必须跳过以 ".tmp" 结尾的名字 ,
    否则会把临时文件当成一个 chunk .
```

**同时在 `deleteOne` 的注释里记下一条次序要点**：

```
    **在逐 chunk 清理的循环里绝不可用 deleteWholeRepo** :
    后者会把整个 chunk 仓库删光 ,
    而那一次清理要清的只是其中无主的那几块 .
```

- [ ] **Step 4: 把 `Repo.cleanHeadlessChunk` 的方法体改成 `throw`**

**本轮零实现**（见「已裁决的一处」）。原方法体引用了已被 Task 2 删除的 `existingChunkHashes` 与 `chunkToVersionIds`，必须改。改为：

```java
public synchronized int cleanHeadlessChunk() {
    throw new UnsupportedOperationException("无头 chunk 清理实现待补");
}
```

**并在方法注释里写明将来的做法与那处破坏性错误** —— 这段注释是本轮唯一的交付物，务必写全：

```
    **本接口的实现待补** . 实现时须依下列次序 , 且**不可颠倒** :
    一 , 取存活基准 : 表1 ( chunk_ref_version ) 去重 .
        它是 chunk 存活的**唯一权威** ;
    二 , 取磁盘事实 : 本 chunk 仓库中实际存在的全部 chunk .
        **不可用内存镜像** : 镜像只记着"成功备份过的 chunk" ,
        失败备份留下的文件它看不见 ;
    三 , 逐个清无主 chunk :
        **先清表2 的行** ( removeFileRefs ) , **再删磁盘上的文件** ( deleteOne ) .
        反了就是"文件没了 , 表里还指着"的悬挂引用 .

    **本接口先前的一版实现有两处破坏性错误 , 此处记之备查** :
    一 , 它在逐 chunk 的循环里调 removeAllRepoRefs() ,
        那是"整个 repo 的引用全清" , 会在遇到第一个无头 hash 时
        抹掉**全 repo** 的引用 ;
    二 , 它在同一处调 ChunkFiles.deleteWholeRepo(chunkRepoPath) ,
        那是"整个 chunk 仓库删光" , 会在遇到第一个无头 hash 时
        抹掉**全 repo** 的 chunk 文件 .
    两处都必须换成逐 chunk 的粒度 :
    removeFileRefs(hash) 与 deleteOne(chunkRepoPath , hash) .

    **本接口当前无人把守 , 这是拆掉备份窗口之后留下的空缺** :
    备份期间 , 本次备份刚写下的 chunk 在表1 中还查不到 ,
    此刻扫过去就会被误判成无头 , 连同刚写下的文件一并删掉 ;
    那将产生"引用将建 , 文件却没了"的悬挂引用 .
    原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
            不需要chunkBackUpWindow来保证 一致性" .
    **这一道闸门必须由将来的门锁机制补上** ,
    至少要保证"扫描无头 chunk"与"一次备份"互斥 ;
    这一处不能靠乐观锁 , 因为两者改的不是同一行 .
```

**与原实现的行为差异**（本轮不体现，因方法体已是 `throw`）：
1. 不再有「窗口开着就返回 0」那道闸门 —— 窗口已删，该闸门不存在了；
2. 判据从内存镜像改为磁盘事实；
3. 清理粒度从「整个 repo」改为「逐个 chunk」。

- [ ] **Step 5: 新建测试 `RepoHeadlessChunkCleanTest`**

新建 `src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoHeadlessChunkCleanTest.java`。

**本轮零实现，故测试只钉住一件事：清理动作尚未实现，调用它必然抛出「实现待补」。**

| 测试名 | 断言 |
|---|---|
| `无头chunk清理尚未实现` | 调 `repo.cleanHeadlessChunk()` 必抛 `UnsupportedOperationException` 。 |

**将来实现后要补的三条**（本轮不写，因为方法体是 `throw`，测不了）：
- `清无头chunk只删该chunk的引用与文件` —— 表1 中有 A、B 两个活 chunk , 磁盘上有 A、B、C 三个文件 ; 清理后 : C 的文件消失 , A 与 B 的文件仍在 ; 表2 的行只清了 C 的 。**这条直接钉住 Review Focus 第 4 条**（旧实现会抹掉全 repo）。
- `表1里的活chunk不被误删` —— 断言 `mapper.removeAllRepoRefs()` **从未被调用**（桩里记一个标志位 , 调了就让测试失败）。
- `仓库目录不存在时清零返回` —— 目录不存在 , `cleanHeadlessChunk()` 返回 0 , 不抛异常。

桩必须实现 `Mapper` 的全部方法。`listLiveChunkHashes()` 返回空集；`listAllFileRefs()` 返回 `Map.of()`（`Repo` 构造时会调它）。

`Repo` 的构造需要 `repoId` / `targetPath` / `chunkRepoPath` / `generateTime` / `versionIds` / `abnormal` / `statusRevision` / `lastCheckedAt` / `mapper` 九个参数 —— 照 `RepoStatusConcurrencyTest` 里造 Repo 的方式写（用 `@TempDir` 提供 chunk 仓库目录）。

- [ ] **Step 6: 跑测试**

```bash
./mvnw -o test -Dtest=RepoHeadlessChunkCleanTest 2>&1 | tail -30
```

预期：一项通过（`无头chunk清理尚未实现`）。

- [ ] **Step 7: 提交**

```bash
git add -A src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkFiles.java \
           src/main/java/com/lsla/lslanoe/Domain/repository/Repo/Repo.java \
           src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoHeadlessChunkCleanTest.java
git commit -m "refactor: 无头 chunk 清理转为未实现 ; 补 ChunkFiles 的列举与单删接口

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 7: `BackupPathUnreachableException` 迁到 `repository` 根包

**Files:**
- Delete: `src/main/java/com/lsla/lslanoe/Domain/repository/Repo/BackupPathUnreachableException.java`
- Create: `src/main/java/com/lsla/lslanoe/Domain/repository/BackupPathUnreachableException.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Repo/package-info.java`

**Interfaces:**
- Consumes: 无
- Produces: `com.lsla.lslanoe.Domain.repository.BackupPathUnreachableException`（构造器 `BackupPathUnreachableException(Long repoId, String message)` 不变）

**迁移理由**：`Repo` 不再备份了，这个异常的唯一抛出者随之消失；而 `Version.backUp` 需要抛出它。放在 `Repo/` 包里会让 `version` 包依赖 `Repo` 包 —— 与 `common/chunk` 存在的理由（两者共同依赖、不成环）冲突。放在 `repository` 根包则 `version` 包引用它不成环。

- [ ] **Step 1: 移动文件并改包名**

```bash
cd /home/xana/文档/projects/lslaNoe
git mv src/main/java/com/lsla/lslanoe/Domain/repository/Repo/BackupPathUnreachableException.java \
       src/main/java/com/lsla/lslanoe/Domain/repository/BackupPathUnreachableException.java
```

然后改文件首行：

```java
package com.lsla.lslanoe.Domain.repository;
```

**文件内的注释**里提到「repo.backUp()已经在执行途中发现路径不可达」的引文 —— 那是用户原话，**保留原话本身**，但在引文之外补一句说明该异常现在由 `Version.backUp` 抛出：

```
    **抛出者已由 Repo.backUp 变为 Version.backUp** :
    Repo 不再负责备份 , 备份归 Version 自己 ;
    而 version 包引用 repository 根包不构成包间的环 ,
    故本异常自 Repo/ 迁至 repository 根包 .
```

- [ ] **Step 2: 更新 `Repo/package-info.java`**

「包内的组件」一节里，删掉第三条：

```
        三 , **BackupPathUnreachableException** —— 备份目标路径不可达异常 .
```

并把序号改为：

```
        一 , **Repo** —— ...
        二 , **Enum/RepoStatusChange** —— 路径可达状态的变化情况 . ...
        三 , **util/** —— Repo 专属的静态工具 .
```

同时改掉「**它现在直接持有备份窗口 , 直接持有 chunk 内存镜像 , 直接持有自己的状态**」这一句 —— 备份窗口已删。改为：

```
            **它直接持有 chunk 内存镜像 , 直接持有自己的状态** ,
            原先那些"管理者"组件都已解散 ;
            备份窗口的概念也随本轮一并删除 .
```

- [ ] **Step 3: 检查引用**

```bash
grep -rn "BackupPathUnreachableException" src/ --include='*.java'
```

预期：只有新位置与 `Repo/package-info.java`（若仍提及则改掉）。

- [ ] **Step 4: 编译**

```bash
./mvnw -o clean compile 2>&1 | tail -20
```

预期：无错。

- [ ] **Step 5: 提交**

```bash
git add -A src/main/java/com/lsla/lslanoe/Domain/repository/
git commit -m "refactor: BackupPathUnreachableException 迁至 repository 根包

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 8: 删掉窗口族的测试文件

**Files:**
- Delete: `src/test/java/com/lsla/lslanoe/Domain/repository/Repo/ChunkBackUpWindowLifecycleTest.java`

**Interfaces:**
- Consumes: 无
- Produces: 无

- [ ] **Step 1: 确认该测试文件全部针对已删的窗口 API**

```bash
grep -n "openBackUpWindow\|currentWindow\|closeWindow\|saveWindow\|cleanHeadlessChunk" \
  src/test/java/com/lsla/lslanoe/Domain/repository/Repo/ChunkBackUpWindowLifecycleTest.java
```

预期：六项测试全部命中 `openBackUpWindow` / `currentWindow` / `closeWindow` / `saveWindow` —— 这些 API 已随 Task 1 删除。**其中 `cleanHeadlessChunk` 一项已被 Task 6 的新测试取代。**

- [ ] **Step 2: 删除该文件**

```bash
git rm src/test/java/com/lsla/lslanoe/Domain/repository/Repo/ChunkBackUpWindowLifecycleTest.java
```

- [ ] **Step 3: 跑全部测试**

```bash
./mvnw -o clean test 2>&1 | tail -30
```

预期：`RepoStatusConcurrencyTest`（5 项）、`VersionBackUpSignatureTest`（Task 4/5 的用例）、`RepoHeadlessChunkCleanTest`（3 项）全部通过；`LslaNoeApplicationTests.contextLoads` 仍失败（既有问题）。

- [ ] **Step 4: 提交**

```bash
git commit -m "test: 删掉窗口族测试 , 其对象已随组件删除

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 9: 全项目注释与包说明的深度清理

**Files:**
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/package-info.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Repo/package-info.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Version/package-info.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/Version/VersionMetaInfo/package-info.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/package-info.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkCacheSnapshot.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/FileRef.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkFiles.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefs.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/AutoRepoBackUper/AutoRepoBackUper.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/AutoRepoMaintainer/AutoRepoMaintainer.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/RepoManageEngine/RepoManageEngine.java`
- Modify: `src/main/java/com/lsla/lslanoe/Domain/RepoQueryEngine/RepoQueryEngine.java`

**Interfaces:**
- Consumes: Task 1–8 的全部产出
- Produces: 无（只改注释）

- [ ] **Step 1: 跑深度扫描 , 列出所有残留**

```bash
cd /home/xana/文档/projects/lslaNoe
grep -rn "ChunkBackUpWindow\|ChunkWindowBusy\|ChunkWindowWatchdog\|openBackUpWindow\|saveWindow\|closeWindow\|currentWindow\|restoreVersionTo\|removeVersion(\|loadVersion\|saveVersion\|unLoadVersion\|refreshVersion\|writePendingFileRef\|refreshIdentities\|listIntnlFileIds" \
  src/ --include='*.java'
```

**逐条处理**：若命中处在 `原话 : "..."` 引文内 —— **保留**（用户原话不得改写）。若命中处在正文叙述中 —— **改写**。

- [ ] **Step 2: 改 `common/chunk/package-info.java`**

「包内的组件」一节从九条改为六条：

```
        一 , **ChunkCacheSnapshot** —— 某一时刻身份识别缓存的不可变拷贝 .
            它是身份识别投票的唯一依据 ;
            它原本随备份窗口一同发出 , 现独立成为备份的入参 .
        二 , **ChunkRefWriter** —— 引用登记的回调接口 .
            Version 借它把表1 与表2 的登记交出去 ,
            而不必自己导入持久化组件类型 .
        三 , **ChunkRefs** —— 两张引用表的数据契约 .
            表1 ( chunkHash-versionId ) 是 chunk 存活的唯一权威 ;
            表2 ( chunkHash-intnlFileId ) 是身份归属的权威 .
            它的实现落在 Mapper 一侧 .
        四 , **ChunkFiles** —— chunk 文件仓库的文件系统操作 .
            它是**无状态的静态工具类** :
            只提供"往仓库里放一块" , "从仓库里取一块" ,
            "列出仓库里有哪几块" , "删掉一块" , "把整个仓库删掉" ,
            路径由调用方以参数给出 .
            原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
        五 , **ChunkHashes** —— chunk 内容哈希的计算 .
            同样是**无状态的静态工具类** .
        六 , **ChunkNaming** —— chunk 文件命名约定的唯一持有者 .
            文件名直接就是 chunkHash , 不加任何后缀 .
        七 , **FileRef** —— 单个文件对 chunk 的引用结果 .
            它是 Version 与 chunk 机制之间搬运数据的传递物 .
```

并在本包的「边界」一节补一句：

```
    **本包不再有"备份窗口"** :
    窗口原本承担的是悲观拒绝锁与暂存区 ,
    二者都已随一致性方案的调整而撤销 ;
    它的"算法输入"部分则独立出来 , 成为快照与去重集合 .
    原话 : "repo内部的chunkBackUpWindow的设计已经过时了 ,
            该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
            不需要chunkBackUpWindow来保证 一致性" .
```

- [ ] **Step 3: 改 `repository/package-info.java`**

「包内的三大块」一节里，关于 `common/chunk/` 的说明：

```
    **此外还有一块 , 为二者共同依赖** :
        **common/chunk/** —— chunk 机制的公共件 .
        它之所以单独成一块 , 是因为 Repo 与 Version 都要用它 :
        Repo 取它的身份快照 , Version 借它登记引用 , File 借它落盘 ,
        三者都绕不开它 ;
        放在任一业务包内 , 另一方都得跨包依赖 , 于是形成环 .
        原话 : "如果有这两者都需要用到的工具类 , 那就整体放在 repository 包里面你自己分出来的包里面" .
```

「本包的两条贯穿性纪律」的第一条（业务对象只持影射数据）补一句：

```
            **Repo 不再为 Version 编排任何业务动作** :
            备份 , 还原 , 删版本三件事全部归 Version 自己 ;
            Repo 只负责自身的创建 , 状态维护 , 伪删除 , 与 chunk 仓库维护 .
            原话 : "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了 ,
                    其现在只负责 完成Repo初始化创建(创建阶段不进行备份) ,
                    和 维护自身状态(.miantainSelfStatus() . ) ; 以及伪删除自身" .
```

- [ ] **Step 4: 改 `Version/package-info.java` 与 `VersionMetaInfo/package-info.java`**

`Version/package-info.java` 的第一条（Version 组件释意）里，「它执行备份 , 删除 , 还原的实际动作」保留 —— 现在它**真的**独揽这三件事了。补一句：

```
            **它现在自带备份 , 还原 , 删除自身的全过程** ,
            各动作所需的外部资源一律以参数形式传入 ;
            它自身不持有任何锁 , 也不持有任何其他组件 .
            原话 : "首先repo 现在的职责 就是 进行 删除特定版本 , 还原特定版本 ,
                    以及新产生备份都直接 交给 Version 自己处理" .
```

`VersionMetaInfo/package-info.java` 的第二条（File）里，「同时是**备份动作的执行单元**」一句保留，补一句：

```
            **它备份所需的资源以参数形式临时借入 , 自身不留存** :
            chunk 仓库路径 , 身份识别缓存快照 , 本次备份内的去重集合 ,
            以及引用登记的出口 ;
            备份一结束 , 它们便不再与本文件有关 .
```

- [ ] **Step 5: 改 `AutoRepoBackUper` 的注释**

该文件整篇注释都在讲「开窗闸门」与「悲观拒绝锁」，须改写。

「职责和边界」第 2 条：

```
    2. 边界 : **只触发 , 不编排备份** .
       备份的内在过程由 Version 完成 ,
       本组件只是走到备份动作那一层 .
```

第 5 条：

```
    5. 边界 : **它自己也是备份的一个来源** ,
       故它与用户手动触发的备份 , 会撞在一起 ;
       那件事由将来的门锁机制裁决 .
```

「一致性」一节整段改写为：

```
/* 一致性 :
    **本组件是竞写的一个来源 , 而解决它的闸门尚待建立** .
    一 , **它与用户手动触发的备份 , 会撞在一起** :
        二者都会走同一条备份路径 , 谁先谁后由门锁机制裁决 ;
        备份窗口的悲观拒绝锁已随其组件一同删除 .
        原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
                不需要chunkBackUpWindow来保证 一致性" .
    二 , **它与自己的上一轮 , 也会撞在一起** :
        若一次备份耗时超过了一个间隔 , 下一轮又到点 ,
        同样会撞上 ; 这需要门锁机制给出"让路"或"拒绝"的答案 .
    三 , **"推进下次备份时刻"与用户改间隔 , 会写同一行** :
        后者覆盖前者 ;
        覆盖掉"下次备份时刻"最坏只是多备份一次或晚备份一次 , 无害 .
    四 , **它不持有任何共享状态** , 故自身无竞写 ;
        它造成的竞写 , 正是它必须经由那道门锁机制的原因 .
*/
```

- [ ] **Step 6: 改 `AutoRepoMaintainer` 的注释**

该文件不涉及窗口，但「一致性」一节提到「落在同一把状态锁上」—— 状态锁仍在，**不需要改**。逐条核对一遍即可。

- [ ] **Step 7: 改 `RepoManageEngine` 的注释**

「职责和边界」第 2 条：

```
    2. 本组件**不转发**备份与还原动作 . 使用者从本组件取得 Repo 的引用之后 ,
       直接调用该 Repo 的 backUp / restoreVersionTo 即可 , 无需经由本组件 .
```

改为：

```
    2. 本组件**不转发**备份与还原动作 .
       使用者从本组件取得 Repo 的引用之后 ,
       备份与还原由 Version 自己完成 , 无需经由本组件 .
```

「一致性」第二条（删除与备份撞上）里，「真正把两者隔开的 , 是 Repo 内部那把锁」改为：

```
        真正把两者隔开的 , 将是门锁机制 ;
        本组件只负责"把实例从表里摘掉" , 动作本身由 Repo 裁决 .
```

**本文件的方法签名与实现一律不动**（用户约束）。

- [ ] **Step 8: 改 `RepoQueryEngine` 的注释**

该文件只讲查询，无窗口引用。逐条核对后**不做改动** —— 但要在提交里说明「本文件经核对无需改动」。

**本文件的方法签名与实现一律不动**（用户约束）。

- [ ] **Step 9: 改 `ChunkCacheSnapshot` 与 `FileRef` 的注释**

`ChunkCacheSnapshot` 的「组件释意」第一段：

```
    chunk 缓存快照 .
    它是内存中的 chunk 身份缓存 在某一时刻的内容的一份**不可变拷贝** ,
    通常由 Repo 在备份开始前取出 , 作为备份的入参向下传递 .
```

「一致性」第三条里的「它定格于窗口打开那一刻」改为「它定格于备份开始前的那一刻」。

`FileRef` 的「组件释意」里「Version 产出它 , Repo 消费它」改为「Version 产出它 , 备份方消费它」。

- [ ] **Step 10: 改 `ChunkFiles` 与 `ChunkRefs` 的组件级注释**

`ChunkFiles` 的「职责和边界」第 3 条「删除整个 chunk 仓库」后补一条「删除仓库中的单个 chunk」；第 5 条「不判断 chunk 是否该被删除」保留。

`ChunkFiles.writeChunks` 的注释里「**本方法是暂存区落地的那一步**」整段改写为：

```
        **本方法把一批 chunk 写入 chunk 仓库** :
        备份期间新切出的 chunk 由各 File 直接写入 ,
        不再经由任何暂存区 ;
        一次备份作废 , 磁盘上会留下已写入的 chunk 文件 ,
        它们因事务回滚而没有引用 , 靠一次无头 chunk 扫描回收 .
```

`ChunkRefs` 的「一致性」第三条里，「故上层必须把"落文件 + 落引用"整批安排在提交阶段 , 且**先落文件 , 后落引用**」保留 —— 那是新流程仍然遵守的。

- [ ] **Step 11: 编译并跑测试**

```bash
./mvnw -o clean test 2>&1 | tail -30
```

预期与 Task 8 相同。

- [ ] **Step 12: 重新跑深度扫描 , 确认零残留**

```bash
grep -rn "ChunkBackUpWindow\|ChunkWindowBusy\|ChunkWindowWatchdog\|openBackUpWindow\|saveWindow\|closeWindow\|currentWindow\|restoreVersionTo\|removeVersion(\|loadVersion\|saveVersion\|unLoadVersion\|refreshVersion\|writePendingFileRef\|refreshIdentities\|listIntnlFileIds" \
  src/ --include='*.java' | grep -v '原话'
```

预期：**无输出**。（`grep -v '原话'` 排除用户原话引文 —— 那些必须保留。）

- [ ] **Step 13: 乱码检查**

```bash
grep -rn '�' src/ --include='*.java'
```

预期：无输出。

- [ ] **Step 14: 提交**

```bash
git add -A src/main/java/
git commit -m "docs: 清除窗口概念在注释中的全部残留 ; 对齐包说明与新职责边界

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

---

### Task 10: 最终验证与提交设计文档

**Files:**
- Add: `docs/superpowers/specs/2026-12-12-repo-window-removal-design.md`（当前未跟踪）

**Interfaces:**
- Consumes: Task 1–9 的全部产出
- Produces: 无

- [ ] **Step 1: 跑完整的构建与测试**

```bash
cd /home/xana/文档/projects/lslaNoe
./mvnw -o clean test 2>&1 | tail -40
```

**逐项核对预期**：
- `RepoStatusConcurrencyTest`：5 项通过
- `VersionBackUpSignatureTest`：全部通过
- `RepoHeadlessChunkCleanTest`：3 项通过
- `LslaNoeApplicationTests.contextLoads`：**失败**（既有问题 —— Spring Boot 4.2 无内置 SQLite 自动配置；改动前同样失败）

**若 `contextLoads` 的失败信息与「无法确定合适的 driver class」无关，说明本计划引入了新回归，必须查清。**

- [ ] **Step 2: 核对编译产物中没有窗口族的残留**

```bash
find target/classes -name "*Window*" 2>/dev/null
```

预期：无输出。

- [ ] **Step 3: 提交设计文档**

```bash
git add docs/superpowers/specs/2026-12-12-repo-window-removal-design.md
git commit -m "docs: 补入窗口去除与 Repo 收窄的设计文档

Co-Authored-By: Claude Opus 5 <noreply@anthropic.com>"
```

- [ ] **Step 4: 汇报**

向用户汇报：
- 改了哪些文件、删了哪些组件；
- 测试结果（含 `contextLoads` 这项既有失败）；
- spec §10 的三个待定问题仍未决 —— 尤其是「表2 的唯一约束」与「扫描与备份互斥由谁承担」，这两项需用户后续拍板。

---

## 附:任务依赖关系

```
Task 1 (删三个组件)  ──┐
                       ├──► Task 2 (Repo 收窄) ──┐
                       │                          ├──► Task 3 (Mapper get/save) ──► Task 4 (File/Version 签名) ──► Task 5 (防护测试)
                       │                          │                                                        │
                       │                          │                                                        ▼
                       │                          │                                              Task 6 (ChunkFiles + cleanHeadlessChunk)
                       │                          │                                                        │
                       │                          ▼                                                        ▼
                       └──────────────────► Task 7 (异常迁包) ──────────────────────────► Task 8 (删窗口测试)
                                                                                          │
                                                                                          ▼
                                                                                  Task 9 (注释深度清理) ──► Task 10 (最终验证)
```

**Task 2 与 Task 3 必须一起提交**（Task 2 的 Step 6 依赖 Task 3 的接口变更），其余任务可独立提交。
