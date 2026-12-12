# 去除 chunk 备份窗口概念 ; 收窄 Repo 职责

日期：2026-12-12
范围：`common/chunk` 包的窗口族组件、`Repo` 的备份/还原/删版本职责、`Mapper` 的 Version 生命周期接口，以及全项目随之失效的注释。

---

## 1. 意图与背景

上一轮已把 `Version` 的「是否初始化」状态去掉，改由事务保证「库里只有完整的 Version」。本轮是同一条线索的继续：**把「一致性的守护」从业务对象身上彻底卸下来**。

三句话是本轮的根据：

> 「repo内部的chunkBackUpWindow的设计已经过时了 , 现在Repo 就是Repo的整个影射对象 ,
> 该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
> 不需要chunkBackUpWindow来保证 一致性 .」

> 「repo不可在内部管理其他对象的生命周期 , 其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了 ,
> 不需要其内部自行管理和管理其组件的生命周期 .」

> 「Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了 ,
> 其现在只负责 完成Repo初始化创建(创建阶段不进行备份) , 和 维护自身状态(.miantainSelfStatus() . ) ;
> 以及伪删除自身 .」

### 1.1 窗口当初为何存在

`ChunkBackUpWindow` 承担五件事。逐条追问「它与一致性有关吗」，答案并不都是「有」：

| 窗口的职责 | 与一致性有关 | 本轮去留 |
|---|---|---|
| 悲观拒绝锁（同时只容得下一次备份） | 是 | **删** —— 一致性改由门锁机制 + 数据库乐观锁保证 |
| 窗口泄漏的看门狗 | 是（服务于上一条） | **删** —— 上一条既已撤销，看门狗失去对象 |
| chunk 暂存区（不写盘，等提交） | 半个 —— 半个是为了「整批回滚」 | **删** —— chunk 字节切出即落盘；引用交给事务 |
| 身份识别缓存快照 | 否 —— 是投票算法要的稳定输入 | **留** —— 脱离窗口，成为备份的入参 |
| 并发去重裁决（谁写这一块） | 否 —— 是备份算法本身 | **留** —— 脱离窗口，成为备份内的局部集合 |

结论：**窗口的「锁」这一层过时了，「算法输入」这一层还在**。本轮不是删掉窗口的全部内容，而是把它拆开：锁的部分连同两个只为它存在的组件一并删掉；算法输入的部分降格为备份的普通入参。

### 1.2 「Repo 上不该有 removeVersion」

本轮追加的一条：删版本不是 `Repo` 的职责。

`Repo` 影射的是**整个仓库**；「删掉其中某个版本」是**那个版本自己**的事。`Repo` 上挂着 `removeVersion` ，等于让它替别人管理别人的生命周期 —— 与 §1 第二条根据直接冲突。

「删版本」在代码里散成三处，必须一并收拢：

| 位置 | 现状 | 本轮 |
|---|---|---|
| `Repo.removeVersion(versionId)` | 编排在 Repo 上 | **删** |
| `Mapper.removeVersion(repoId, versionId)` | 立即删除 + 返回 chunk 清单 | **删** |
| `Version.removeSelf()` | 伪删除（置标记） | **留** —— 删版本由此归它 |

---

## 2. 目标 / 非目标 / 反目标

### 目标

- **G1** `Repo` 的职责收窄为：**初始化创建**、**维护自身状态**、**伪删除自身**；另加 chunk 仓库维护（`cleanHeadlessChunk`）。
- **G2** 删除 `ChunkBackUpWindow` / `ChunkWindowBusyException` / `ChunkWindowWatchdog` 三个组件。
- **G3** 备份 / 还原 / 删版本三件事**归 `Version` 自己**；`Repo` 不再提供这三个入口。
- **G4** `Version` 实例的装载与卸载，由 `Mapper.get()` 与 `Mapper.save()` 一装一卸。
- **G5** chunk 身份与引用的内存镜像**留在 `Repo`**（它是 Repo 的影射数据）。
- **G6** 全项目注释与接口、对象设计保持一致，无过时描述。

### 非目标

- **不实现**门锁机制与数据库乐观锁 —— 那由你后续设计。本轮只是**为其腾出位置**：把窗口承担的锁职责卸掉（见 §6 的代价清单）。
- **不实现**备份 / 还原 / 删版本的驱动方（本轮不新增组件，只交出可调的动作）。
- **不写**数据库表结构（项目至今无 migration），故表约束的细节只记录、不落地。

### 反目标

- **不保留 `ChunkBackUpWindow` 的改名版** —— 保留名字即保留心智模型，心智模型即旧的锁语义。
- **不让 `version` 包导入项目内的持久化组件类型**（现有的职责边界，见 §5.1）。

---

## 3. 关键决定（含备选与否决理由）

| 决定 | 选择 | 备选与否决理由 |
|---|---|---|
| 备份 / 还原 / 删版本归谁 | **`Version` 自己** | 备选「新增 `Domain/BackupEngine` 驱动」与「归 `Mapper`」：前者会让 `Version` 退化为纯数据对象，而备份的内在过程仍无处安放；后者会破坏 `Mapper` 现有「纯粹的数据通道」的定义。 |
| chunk 内存镜像放哪 | **留在 `Repo`** | 备选「移入 per-repo 的 chunk 上下文组件」：那个形态就是被解散过的 `ChunkManager`，且会变成 `Repo` 之外的另一个「管理他人生命周期」的组件，与 §1 第二条根据相悖。 |
| 窗口怎么处置 | **完全删除窗口概念** | 备选「改造成备份会话」：会话若仍由某方持有并管理生命周期，锁语义就只是换了个名字。 |
| 表1/表2 的引用由谁写 | **`Version` 收一个回调接口** | 备选「`Version` 直接用 `Mapper`」：打破「version 包不导入持久化类型」的边界；备选「`Version` 只产出汇总、引用由调用方写」：则「自带提交的全过程」落在调用方，与「备份归 `Version` 自己」相悖。 |
| 删版本与扫无头 chunk | **`Version` 删自己；`repo.cleanHeadlessChunk` 清 chunk 文件与表2** | 见 §5.4。 |
| 本轮是否新增驱动组件 | **不新增** | 只保证 `Version` 的三个动作自洽可调；`mapper.get()` / `save()` 的配对由将来的调用方负责。 |
| `Version` 的 load / unload | **`Mapper.get()` / `Mapper.save()`** | 由你补充指定。取代现有的 `loadVersion` / `saveVersion` / `unLoadVersion` / `refreshVersion` 四个方法。 |
| `Repo` 上是否保留删版本入口 | **不留** | 见 §1.2。 |

---

## 4. 目标形态

### 4.1 组件全景

```
RepoManageEngine                （Repo 的生命周期：创建 / 提供引用 / 销毁）
    │
    ▼
Mapper ──────────┐             （数据通道；Version 生命周期的管理者）
    │             │
    │             └── get(repoId,versionId) / save(version)
    ▼
Repo                         ★ 影射对象 : 身份 + 目标 + chunk 镜像 + 路径可达状态
    │                          提供只读快照与路径 ; 不参与备份编排
    ▼
Version                       ★ 备份 / 还原 / 删自己 , 自带提交的全过程
    │
    ├── FolderStructure / File / TargetTreeScanner
    ▼
common/chunk
    ├── ChunkCacheSnapshot      身份识别投票的稳定输入 （从窗口中独立出来）
    ├── ChunkRefWriter          引用登记的回调接口 （本轮新增）
    ├── ChunkRefs               两张引用表的数据契约 （Mapper 实现）
    ├── ChunkFiles              chunk 文件仓库的文件系统操作 （无状态静态工具）
    ├── ChunkHashes / ChunkNaming / FileRef
    └── ✗ ChunkBackUpWindow  ✗ ChunkWindowBusyException  ✗ ChunkWindowWatchdog
```

### 4.2 `Repo` 的职责面

**保留**：

| 方法 / 字段 | 理由 |
|---|---|
| 构造器 | **初始化创建**。构造时加载本 repo 的 chunk 镜像（表2），使它一诞生就是完整的影射。 |
| `maintainSelfStatus()` / `tryMaintainSelfStatus()` / `isAbnormal()` | **维护自身状态**。不变。 |
| `removeSelf()` | **伪删除自身**。不变（去掉其中「关窗口」那一步）。 |
| `cleanHeadlessChunk()` | chunk 仓库维护：扫整张表1 找无主 chunk，清 chunk 文件与表2 行。归属见下方说明。 |
| `identitySnapshot()` | 供备份方取一份**只读**身份快照去投票。 |
| `refreshChunkMirror()` | 以表为准重建本 repo 的 chunk 镜像。备份提交后由调用方调一次。 |
| `chunkRepoPath()` | 暴露本 repo 的 chunk 仓库路径，供备份 / 还原方使用。 |
| `chunkToIntnlFileIds` | 表2 的内存镜像。 |
| `abnormal` / `statusRevision` / `lastCheckedAt` / `statusLock` | 路径可达状态。 |
| `repoId` / `targetPath` / `repoType` / `generateTime` / `versionIds` / `isRemoved` | 影射数据本身。 |

**删除**：

| 删除项 | 理由 |
|---|---|
| `backUp()` | 备份归 `Version` 自己。 |
| `restoreVersionTo()` | 还原归 `Version` 自己。 |
| `removeVersion()` | 删版本不是 Repo 的职责 —— 见 §1.2。 |
| `openBackUpWindow()` / `saveWindow()` / `closeWindow()` / `currentWindow()` / `currentWindow` 字段 | 窗口概念整体删除。 |
| `chunkToVersionIds` 字段 | 表1 的内存镜像。三条理由：① 现有 `ChunkRefs` 契约没有「列出全部版本引用」的方法，**填不满**；② 它只被 `saveWindow` 写过、**从未被读过**；③ 表1 的权威查询走 `listLiveChunkHashes()`，足矣。 |
| `existingChunkHashes` 字段 | 「本 chunk 仓库中已存在的 chunk 哈希」的内存镜像。**判据改为直接列目录**（§5.5）后，这份镜像既不权威也不必要 —— 它只记着「成功备份过的 chunk」，失败备份留下的文件它看不见。 |

**关于 `cleanHeadlessChunk` 留在 `Repo` 上**：

你的指示是「只有 你说的chunk文件 和 版本chunk引用 由 repo.cleanHeadlessChunk实现即可」。它之所以落在 `Repo` 而非 `Version` 或某个静态工具，是因为一次无头扫描要同时触及三样东西 —— **表1**（chunk 存活的唯一权威）、**表2**（身份标记）、**chunk 文件仓库**（物理文件），而**只有 `Repo` 同时看得见这三条**。

但它不是「对自身的业务动作」，故在 §2 的 G1 里单列为「chunk 仓库维护」，而不是混进那三件事。

### 4.3 `Version` 的职责面

| 方法 | 签名 | 说明 |
|---|---|---|
| **备份** | `BackUpSummary backUp(Path chunkRepoPath, ChunkCacheSnapshot identitySnapshot, ChunkRefWriter refWriter)` | 自带全过程：扫描 → 切分 → 投票 → 落 chunk 文件 → 登记引用。 |
| **还原** | `void restoreTo(Path targetPath, Path chunkRepoPath)` | 不变。 |
| **删自己** | `void removeSelf()` | 仍为伪删除：置标记，由 `Mapper.save()` 扫描后真正清除。 |

`Version` 不再持有任何窗口、chunk 组件、锁。它在一次备份中用到的全部外部资源，都是**入参**。

### 4.4 `Mapper` 的职责面

**Version 生命周期改为两个方法**：

```java
/* 装载 : 该 Version 实例的内存生命自此开始 */
Version get(Long repoId, Long versionId);

/* 保存 : 落库 , 并终结该实例的内存生命 */
void save(Version version);
```

取代现有的四个方法：

| 原方法 | 归入 |
|---|---|
| `loadVersion(repoId, versionId)` | `get` |
| `saveVersion(version)` | `save` |
| `unLoadVersion(version)` | `save` —— 「写回并收尾」本就是一件事 |
| `refreshVersion(version)` | `save` —— 伪删除标记的扫描在同一次写回里完成 |

`save` 承担三件事：写回元信息、扫描 `isRemoved` 标记并真正清除、终结实例的内存生命。

**另有三个方法一并删去**（`Repo.removeVersion` 去掉后，它们失去调用者）：

| 删除的方法 | 理由 |
|---|---|
| `removeVersion(repoId, versionId)` | 它做的是**立即删除**某个版本的元信息并返回其 chunk 哈希清单 —— 这正是「删除版本」这件事本身，而它已归 `Version.removeSelf()` + `Mapper.save()` 的伪删除机制。留着它，等于持久化层与 `Version` 各自都有一套删版本的路子。 |
| `listChunkHashesOfVersion(repoId, versionId)` | 全项目无调用者（连 `Repo.removeVersion` 都没用它）。 |
| `refreshVersion(version)` | 并入 `save`。 |

`Mapper` 其余方法不变：`generateRepo` / `generateVersion` / `loadRepos` / `saveRepo` / `loadRepoStatus` / `saveRepoStatus` / `removeRepo` / `isRepoRemoved` / `isVersionRemoved` / `loadAutoBackupState` / `saveAutoBackupState` / `listVersionIds` / `withinTransaction`。

---

## 5. 接口设计

### 5.1 `ChunkRefWriter`（本轮新增，`common/chunk`）

```java
@FunctionalInterface
public interface ChunkRefWriter {
    void writeRef(String chunkHash, Long intnlFileId, Long versionId) throws SQLException;
}
```

- **为何不是 `Mapper` 本身**：`version` 包现有纪律是「根本不导入任何持久化相关的类型，数据库的访问路径对本包不存在」。持一个窄接口，纪律得以保持。
- **为何一个方法够用**：一次登记要同时落表1 与表2 两行，而两行的内容都来自同一组数据 —— 一个 chunk 哈希、一个身份、一个版本。调用方用 `Mapper` 实现即可。
- **三个入参的来源**：`File` 自身持有 `versionId` 与投票得出的 `intnlFileId`，故 `File` 能自行填齐这三个入参。
- **`throws SQLException`**：诚实 —— 这个动作确实可能因数据库失败。`java.sql` 是 JDK 类型，不是项目内的持久化组件，故不违反上述纪律。`version` 包据此把纪律的措辞从「不导入任何持久化相关的类型」改为「不导入任何**项目内的**持久化组件类型」。

### 5.2 `File.initBackUp` 的新签名

窗口消失后，各 `File` 在备份期间需要的外部资源全部以参数形式下行：

```java
void initBackUp(Path sourceFilePath,
                Path chunkRepoPath,
                ChunkCacheSnapshot snapshot,
                Set<String> claimedHashes,
                ChunkRefWriter refWriter) throws IOException;
```

| 入参 | 谁造 | 用途 |
|---|---|---|
| `sourceFilePath` | `Version` | 本文件在目标根下的源位置。 |
| `chunkRepoPath` | `Version`（由 `Repo.chunkRepoPath()` 得来） | 新 chunk 字节的落盘处。 |
| `snapshot` | `Version`（由 `Repo.identitySnapshot()` 得来） | 投票依据；不可变，各文件并发只读。 |
| `claimedHashes` | `Version` | 本次备份内的去重集合。**局部** —— 随备份消亡，不入 `Repo` 的镜像。 |
| `refWriter` | `Version` | 表1 / 表2 的登记出口。 |

**去重协议**（每个 chunk 一处）：

```
snapshot.isHit(hash)        → 该块已在仓库中 , 不写字节 , 但哈希仍入本文件的 chunk 顺序表
否则 claimedHashes.add(hash) 成功 → 由本文件写字节到 chunk 仓库
否则                          → 别的文件正切出同一块 , 丢弃字节 , 哈希同样入顺序表
```

**落盘次序**：每个 `File` 先把自己的字节写完，再登记自己的引用。故「先文件，后引用」在**单个文件内**成立；而整批失败时事务回滚，引用一条不落，磁盘上留下的只是可回收的垃圾文件。

**写入用「临时文件 + 原子改名」**（`ChunkFiles.writeOne` 已有此实现），使读者要么看不到该 chunk，要么看到完整的一份。

### 5.3 `ChunkRefs` 的增删

| 方法 | 去留 | 理由 |
|---|---|---|
| `writeVersionRef` / `writeFileRef` | **留** | `ChunkRefWriter` 的实现要用。 |
| `writePendingFileRef` | **删** | 「身份暂为空、先登记后补」是旧的双表写法所需；新流程在**每个文件投票完成之后**才登记引用，身份已知，不需要「暂为空」这个中间态。全项目无调用。 |
| `refreshIdentities` | **删** | 同上 —— 补身份这一步随「暂为空」一起消失。全项目无调用。 |
| `removeVersionRefs` | **留** | `Mapper.save()` 在清除一个被标记的版本时，要清它在表1 的行。 |
| `removeFileRefs(chunkHash)` | **新增** | 清掉**某一个** chunk 在表2 中的行。`cleanHeadlessChunk` 逐个清无主 chunk 时要用 —— 现有的 `removeAllRepoRefs` 是「整个 repo 的引用全清」，用在逐 chunk 的清理循环里会把全 repo 的引用抹掉。 |
| `listLiveChunkHashes` | **留** | `cleanHeadlessChunk` 的权威判据。 |
| `listAllFileRefs` | **留** | `Repo.refreshChunkMirror()` 用它重建表2 的镜像。 |
| `listIntnlFileIds` | **删** | 无调用；快照查询走 `ChunkCacheSnapshot`。 |
| `removeAllRepoRefs` | **留** | 伪删除 repo 时的级联清除。 |

### 5.4 `ChunkFiles` 的增补

```java
/* 列出本 chunk 仓库中实际存在的全部 chunk 哈希 */
public static java.util.Set<String> listChunkHashes(Path chunkRepoPath) throws IOException;

/* 删除 chunk 仓库中的单个 chunk 文件 */
public static boolean deleteOne(Path chunkRepoPath, String chunkHash) throws IOException;
```

**依据**：「cause chunkRepo's each chunk named chunkHash.chunk . it's easy to find and search.which chunk in chunkRepo don't hit the chunkHashList get cleaned」（用户原始需求笔记；该笔记已于 2026-12-12 删除，内容见 git 历史）。

**命名的一处出入**：用户原始需求笔记写的是 `chunkHash.chunk` 带后缀，而项目现约定是**不带后缀**（「我认为应该将切出来的chunk的文件名 直接就是 chunkHash 而不需要后缀了」，`ChunkNaming`）。`listChunkHashes` 按 `ChunkNaming` 反解即可，不必改约定。

**现有的 `deleteWholeRepo` 是「整个 chunk 仓库删光」**，用在 `cleanHeadlessChunk` 的逐 chunk 循环里会抹掉全 repo 的 chunk —— 必须换成逐个删。

### 5.5 三个流程

**备份**：

```
调用方（将来的驱动者）
    │
    ├─ mapper.withinTransaction(() -> {
    │     Long versionId = mapper.generateVersion(repoId);   ← 建行（事务内，不提交即不存在）
    │     Version version = mapper.get(repoId, versionId);   ← 装载（空壳）
    │     ChunkCacheSnapshot snap = repo.identitySnapshot();  ← 取只读身份快照
    │     ChunkRefWriter writer = (hash, id, vid) -> {
    │         mapper.writeFileRef(hash, id);                  ← 表2
    │         mapper.writeVersionRef(hash, vid);              ← 表1
    │     };
    │     Version.BackUpSummary s = version.backUp(
    │             repo.chunkRepoPath(), snap, writer);        ← 备份全过程
    │     mapper.save(version);                              ← 落库 + 终结内存生命
    │ });                                                     ← 提交 : 库里是一个完整的版本
    │
    └─ repo.refreshChunkMirror();                             ← 重建本 repo 的 chunk 镜像
```

**`Version.backUp` 内部**：

```
1. 扫描目标树 → FolderStructure + List<File> → fill(...)
2. claimedHashes = ConcurrentHashMap.newKeySet()   ← 本次备份内的去重集合（局部）
3. 并行 : 对每个 File 调 initBackUp(源路径, chunkRepoPath, snapshot, claimedHashes, refWriter)
4. 登记引用（每个 File 各自登记自己的 chunk）:
     refWriter.writeRef(hash, file.intnlFileId, versionId)
5. 返回 BackUpSummary
```

**删版本 + 清无主 chunk**：

```
调用方
    ├─ Version v = mapper.get(repoId, versionId);
    ├─ v.removeSelf();             ← 置标记
    ├─ mapper.save(v);             ← 清元信息 + 清它在表1 的行（同一事务）
    └─ repo.cleanHeadlessChunk();  ← 扫整张表1 , 清掉因此无主的 chunk 文件与表2 行
```

**`cleanHeadlessChunk` 必须在 `mapper.save(v)` 之后执行** —— 否则它读到的是尚未清除的表1，会把该删的 chunk 判成「还有人要」。

**`Mapper.save()` 在扫描到 `isRemoved` 时，必须在同一次写回 / 同一事务内先清掉该版本在表1 中的行**，再谈其余；否则次序同上。

**还原**：

```
调用方 → mapper.get(repoId, versionId) → version.restoreTo(目标路径, repo.chunkRepoPath()) → mapper.save(version)
```

**还原不需要 `cleanHeadlessChunk`** —— 还原不产生新 chunk，也不释放引用。

### 5.6 与旧流程的差异

| | 旧（窗口） | 新 |
|---|---|---|
| chunk 字节何时落盘 | 暂存在窗口，提交时才写 | **切出即写**（单文件内先写字节、后登记引用） |
| 引用何时落表 | 提交时统一落 | **每个文件投票完成后即登记** |
| 备份中途失败 | 窗口丢弃，磁盘分毫未动 | **已落的 chunk 文件留下**，成为无主 chunk；引用因事务回滚而未落，故表1 里查不到 → 由 `cleanHeadlessChunk` 回收 |
| 并发备份 | 悲观拒绝锁挡下后者 | **不再由窗口挡** —— 交给将来的门锁机制与乐观锁（代价见 §6） |

### 5.7 备份失败后的残留与回收

取消暂存区后，备份失败会在磁盘上留下已写入的 chunk 文件。这是**已知且被接受**的代价，换来的是「备份不再需要暂存区」这一更简单的结构。

回收路径：`Repo.cleanHeadlessChunk()` 列出 chunk 仓库目录中的全部 chunk 文件，凡在表1 中查不到引用的，删文件 + 清表2 行。因表1 是 chunk 存活的唯一权威，这个判据是准的。

判据改为**直接列目录**（`ChunkFiles.listChunkHashes`），不再依赖内存镜像 —— 镜像只记着「成功备份过的 chunk」，失败备份留下的文件它看不见。

**顺带修正一处现有实现**：`Repo.cleanHeadlessChunk()` 现有的循环体里调了 `mapper.removeAllRepoRefs()` 与 `ChunkFiles.deleteWholeRepo(chunkRepoPath)` —— 遇到**第一个**无主 hash 就会抹掉整个 repo 的引用与全部 chunk 文件。改为逐 hash 的 `removeFileRefs(hash)` + `deleteOne(path, hash)`。

---

## 6. 本轮卸下的一致性担保（留给门锁机制的清单）

移除窗口的锁，本质是**把一道闸门拆掉**。拆掉之后，下列几处**当前无人把守**，它们必须被将来的门锁机制 / 数据库乐观锁覆盖。这不是本轮的缺陷，是本轮**腾出的位置**。

| # | 竞写 | 现状 | 后果 |
|---|---|---|---|
| 1 | 两次备份并发 | 窗口曾用悲观拒绝锁挡下后者 | 两个 `Version` 并行切分、并行登记同一批 chunk。后到者写的是同一份内容（幂等），但表2 可能出现同一 chunk 的两条身份行 —— 见 §7。 |
| 2 | 备份 与 `cleanHeadlessChunk` 并发 | 窗口曾用本对象的监视器把二者互斥 | 备份刚写下的 chunk 尚未落表1，此刻被扫成「无头」→ **文件被删而引用将建**，产生悬挂引用。**这一条最危险。** |
| 3 | 删版本 与 备份并发 | 窗口曾把二者隔开 | 备份正在用的 chunk 被删版本释放后扫掉，同上。 |
| 4 | 状态维护 与 状态维护 | `statusLock` 仍在（`maintainSelfStatus` / `tryMaintainSelfStatus`） | 不变，仍由 `Repo` 自己守着。 |

**第 2、3 条的正解**：门锁机制至少要保证「**扫描无头 chunk**」与「**一次备份（含其 chunk 文件写入与引用登记）**」互斥。这一处不能靠乐观锁 —— 两者改的不是同一行。

---

## 7. 需要一并修掉的数据模型缺口（记录，本轮不落地）

**表2 的「一个 chunk 只能有一个身份」目前无法由主键保证。**

`ChunkRefs` 的注释写着「一个 chunk 只能有一个身份，故此处必须用『插入或忽略』式的幂等写法：先到者定身份，后来者不改」，但表2 的复合主键是 `(repo_id, chunk_hash, intnl_file_id)` —— 同一个 chunk 配两个不同身份，是两行不同的记录，主键拦不住。

而新流程里这**一定会发生**：一次备份中，两个文件切出了同一块**新**内容，两者各自投票，会得出两个不同的身份（各自的 fileId）。若两者都登记，表2 就会出现这个 chunk 的两行。§6 的第 1 条（两次备份并发）会让它更容易发生。

两种收法（择一即可，落到建表时）：

- **表2 加唯一约束 `(repo_id, chunk_hash)`** —— 与注释的意图一致，「先到者定身份」由数据库兑现。但表1 的复合主键含 version_id，同一 chunk 被多版本引用是合法的，两者结构不对称。
- **回到用户原始需求笔记原设计的单表** ——「only one table : chunkHash - intnlFileId - versionId , n : n : n」，一行同时表达「谁需要它」与「它归谁」。表1/表2 的拆分是本项目早前的设计选择，与原话有出入。

本轮**不动**，因为项目至今没有 migration，表结构尚未落地；写死在此处记录，等建表时一并定夺。

---

## 8. 文件落点

```
删除：
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkBackUpWindow.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowBusyException.java
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkWindowWatchdog.java
  src/main/java/com/lsla/lslanoe/Domain/repository/Repo/BackupPathUnreachableException.java
      （其唯一抛出者是 Repo.backUp() , 随该方法一同消失 ;
        路径不可达的判定改由 Version.backUp 抛出 , 异常类型迁至 repository 根包 ,
        使 version 包能够引用而不产生包间环 . 见下 .）

新增：
  src/main/java/com/lsla/lslanoe/Domain/repository/common/chunk/ChunkRefWriter.java
  src/main/java/com/lsla/lslanoe/Domain/repository/BackupPathUnreachableException.java
      （自 Repo/ 迁至 repository 根包 ; Repo 不再备份 , 故它不该留在 Repo 的包里 ;
        Version 需要抛出它 , 而 version 包引用 repository 根包不构成环 .）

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

删除测试：
  src/test/java/com/lsla/lslanoe/Domain/repository/Repo/ChunkBackUpWindowLifecycleTest.java
      （五项测试全部针对窗口的锁语义 , 概念删除后无对象可测）

修改测试：
  src/test/java/com/lsla/lslanoe/Domain/repository/Repo/RepoStatusConcurrencyTest.java
      （Mapper 桩须跟上 get/save 与 ChunkRefs 的增删）
```

**关于「不动你的代码」**：`RepoManageEngine.getRepo(Long)` 与 `RepoQueryEngine.listSpecificRepoInfo(Long)` 的签名与实现**一律不动**。这两个文件本轮只改**注释** —— 它们的注释里引用了 `Repo.backUp()` / `restoreVersionTo` / 「Repo 内部那把锁」，那些引用已随本轮失效，属 G6 的清理范围。

---

## 9. 验证方式

- **编译**：`./mvnw -o clean compile`。
- **测试**：`./mvnw -o clean test`。预期：`RepoStatusConcurrencyTest` 五项仍通过（它只测状态维护，与窗口无关）；`ChunkBackUpWindowLifecycleTest` 随组件一并删除；`LslaNoeApplicationTests.contextLoads` 仍是那项既有的 SQLite 自动配置失败（改动前同样失败）。
- **深度扫描**：全项目 grep 下列词，确认零残留 —— `ChunkBackUpWindow`、`ChunkWindowBusy`、`ChunkWindowWatchdog`、`openBackUpWindow`、`saveWindow`、`closeWindow`、`currentWindow`、`restoreVersionTo`、`removeVersion(`、`loadVersion`、`saveVersion`、`unLoadVersion`、`refreshVersion`、`writePendingFileRef`、`refreshIdentities`、`listIntnlFileIds`。
- **注释一致性**：每个保留下来的组件，其「组件释意 / 影射的数据 / 拥有的状态 / 职责和边界 / 一致性」五段与其实际接口逐条对齐；凡是提到已删除组件的引文，除「原话」引文本身外，一律改写。
- **乱码**：`grep -rn '�' src/ --include='*.java'` 无命中。

---

## 10. 留给你的三个问题

1. **§7 的表2 唯一约束**，建表时按哪种收法？（单表 / 表2 加唯一约束 `(repo_id, chunk_hash)`）
2. **`Repo.cleanHeadlessChunk` 的时机**：本轮它仍是 `Repo` 的一个方法，何时触发？将来是随删版本一并触发，还是由独立的定期扫描触发？这影响它是否该留在 `Repo` 上。
3. **§6 第 2 条的解法方向**：「扫描无头 chunk」与「一次备份」互斥，这道闸门将来由门锁机制承担，还是由 `ChunkRefs` 契约本身承担（例如把扫描改成「只删超过 TTL 且无引用」的延迟回收，从而天然避开正在进行的备份）？
4. **（2026-12-12 实施后新增）`cleanHeadlessChunk` 的那处破坏性错误何时修**？本轮该方法体已改为 `throw new UnsupportedOperationException("无头 chunk 清理实现待补")`，两处破坏性错误（逐 chunk 循环里调 `removeAllRepoRefs()` 与 `deleteWholeRepo()`）只在注释中记录。修它需要同时实现 `ChunkFiles.listChunkHashes` 与 `deleteOne` —— 那是「落实现」的阶段，与本轮「只维护注解与接口」的约定相抵。**故留待实现阶段**。
5. **（2026-12-12 实施后新增）`ChunkFiles.listChunkHashes` 实现时须跳过临时文件**：`ChunkFiles.writeOne` 的临时文件是 `Files.createTempFile(chunkRepoPath, chunkHash + ".", ".tmp")`，就落在 chunk 仓库目录之内。这一条已写进该方法的注释，实现时勿忘。
6. **（2026-12-12 实施后新增）`File.initBackUp` 的去重集合由谁持有**？本轮的签名是 `initBackUp(源路径, chunkRepoPath, snapshot, claimedHashes, refWriter)`，其中 `claimedHashes` 由 `Version` 在本次备份之内建立并传下（局部集合，用完即弃）。若将来改为由 `Repo` 持有，需一并调整 `File` 的签名与 `Version.backUp` 的实现。
