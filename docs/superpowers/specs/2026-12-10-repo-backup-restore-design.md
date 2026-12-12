# Repo 备份与 Version 还原 —— 局部单元功能设计

日期：2026-12-10
范围：只做 `Repo.backUp` 与 `Repo.restoreVersionTo` 这一个局部单元功能。自动备份调度（autoBackUper）、路径状态巡检（autoRepoMaintainer）、查询展示、日志不在本次范围内。

---

## 1. 意图与背景

用户要的是"备份软件"的第二域（备份与状态维护）中的**备份产生**与**版本还原**两块能力。当前 `src/` 下只有 `Repo` / `Version` / `RepoManageEngine` 三个空壳类，方法签名与职责注释已写好，但全部未实现。

本设计要回答两个问题：

1. `Repo` 对外提供的接口，够不够支撑"备份 + 还原"？
2. 还需要哪些子组件？

**结论：不够。** 需要新增 8 个组件（§5），并扩展 `Repo` / `Version` 的持有数据（§4）。

### 1.1 事实基础

本设计基于以下已核实的文件内容，不做推测：

- `src/main/java/com/lsla/lslanoe/Domain/Repo/Repo.java`
- `src/main/java/com/lsla/lslanoe/Domain/Repo/Version.java`
- `src/main/java/com/lsla/lslanoe/Domain/Repo/Enum/RepoStatusChange.java`
- `src/main/java/com/lsla/lslanoe/Domain/RepoManageEngine/RepoManageEngine.java`
- 用户原始需求笔记（chunk 方案的唯一出处；该笔记已于 2026-12-12 删除，内容见 git 历史）
- `docs/RequirmentAnalys/产品需求文档.md`（PRD）
- `docs/RefineDesign/用户沟通上下文.md`（用户原话，组件边界）

### 1.2 需求来源分层

chunk / hash / 去重 / 投票这套机制**只存在于用户原始需求笔记**，PRD 全文没有出现 chunk、hash、去重、分块任何字样。本设计按用户的最新原话（该笔记，已于 2026-12-12 删除，内容见 git 历史）实现 chunk 方案，PRD 用于约束还原的输出形态与冲突处理。

这是一个已知缺口：PRD 未为 chunk 存储模型留下口径。见 §8 待确认事项 A。

---

## 2. 目标 / 非目标 / 反目标

### 目标

- G1. `Repo.backUp(Version)` 能把目标路径完整切块、写入本 Repo 的 chunk 仓库、产出可还原的版本清单。
- G2. `Repo.restoreVersionTo(versionId, path)` 能把指定版本完整还原到指定位置。
- G3. 同一 Repo 内跨 version 共享 chunk，去重生效（用户原话："one repo's all version use one same chunkRepo"）。
- G4. 每个 Repo 的 chunk 仓库彼此隔离，**不做全局 chunk 去重**（用户本轮明确："全局 chunk 去重依赖于 repo 自己做好 chunk 去重"）。
- G5. `Version` 的还原只能经由其所有者 `Repo` 间接调用（用户本轮明确）。
- G6. 组件职责边界清晰，状态不跨组件重复。

### 非目标

- 不实现 autoBackUper 的定时调度。
- 不实现 autoRepoMaintainer 的巡检。
- 不实现查询展示、分页、描述维护、日志。
- 不实现文件占用检测与延迟重试。
- 不实现 Repo 的移除（`removeSelf`）与版本删除（`removeVersion`）—— 骨架里已有方法，但它们依赖 chunk 仓库清理与缓存清理，属于相邻单元；本次只保证接口不被破坏、且备份/还原路径上的数据结构支持后续接入。
  - **双表设计正是为该单元预留的**：`ChunkCacheInDB.removeVersion(versionId)` 的级联规则（§5.4.3）已在本单元定义并实现，`Repo.removeVersion` 只需调用它并触发 `ChunkRepo.removeHeadlessChunks`。

### 反目标

- 不引入全局 chunk 池、不做跨 repo 内容寻址去重。
- 不引入任务队列、不做并发备份调度（PRD 6.4："一个 Repo 同一时刻至多有一次备份在执行"，由调用方保证）。
- 不引入 chunk 压缩、加密。

---

## 3. 约束

### 3.1 用户本轮明确的两条约束

> "Repo负责chunk去重 , 每个Repo管理其自己的chunk仓库 , 不做全局chunk去重 , 全局chunk去重依赖于repo 自己 做好chunk去重 . Version.restore只能通过 其所有者Repo间接调用 , 不允许任何跨过其所有者Repo的 直接调用 ."

### 3.2 用户本轮选定的三项

| 决定 | 选择 |
|---|---|
| 磁盘布局 | `备份库/<repoId>/chunks/` 与 `备份库/<repoId>/<versionId>/` **并列** |
| 还原输出形态 | 按 PRD：**包一层原目录名**（目录型 Repo）；文件型 Repo 直接输出该文件 |
| 切分参数 | **内容定义切分 ( CDC ) + SHA-256**（切点由内容特征决定，非定长；详见 §5.1） |
| 还原冲突策略 | **本单元只做 REPLACE**（PRD R7 的 SKIP / RENAME 记入待办） |
| 符号链接 | **直接跳过**（不跟随、不入清单、不还原） |
| chunk 子组件包 | **`Domain.Repo.chunkManager`**（Repo 的 chunk 机制管理层） |

### 3.3 骨架代码既有的硬约束

- `Version` 与 `Repo` 同包 `com.lsla.lslanoe.Domain.Repo`（用户原话："Version和Repo应该是位于同一个包内"）。
- `RepoManageEngine` 在 `com.lsla.lslanoe.Domain.RepoManageEngine` 包，**无法**访问 `Domain.Repo` 的 package-private 成员。
- `Repo.backUp()` 的签名已定，**无参数** —— Version 由 `Repo` 自行产生并管理其生命周期。
- `Version.restoreTo(...)` 与 `Version.initBackUp(...)` 的签名已定，由 `Repo` 调用。**还原以 `ChunkManager` 组件引用为参数，备份以 `ChunkBackUpWindow` 为参数**（二者均非 chunk 仓库路径）—— 路径归 chunk 管理器独占，上层拿到路径就等于拿到绕过组件直接操作文件的能力。

### 3.4 环境约束

- 离线构建（`./mvnw -o`）。本地 m2 缓存中**只有 `sqlite-jdbc 3.45.1.0` 有真实 jar**（h2 / postgresql 仅有 metadata）。已实测该驱动可用。
- Spring Boot 4.2.0 **无内置 SQLite 自动配置**，需手写 `DataSource` bean。
- 当前项目**编译不过**：`RepoManageEngine.java:85` 的 `public unLoadAllRepo()` 缺返回类型。
- 当前测试**跑不起来**：`application.properties` 无 datasource 配置，`spring-boot-starter-jdbc` 自动装配失败（`Failed to determine a suitable driver class`）。

---

## 4. 现有接口的缺口评估

### 4.1 `Repo` 现有方法 → 够不够

| 方法 | 够不够 | 说明 |
|---|---|---|
| `backUp()` | **签名够，实现缺依赖** | 内部要串起 chunk 文件系统 → 缓存组件 → 投票 → 两级缓存，这些都还不存在 |
| `restoreVersionTo(Long, Path)` | **签名够** | 与"还原必须经由 Repo"一致；内部 versionEngine.loadVersion → version.restoreTo → versionEngine.unLoadVersion |
| `maintainSelfStatus()` | 够（本次不动） | 需返回 `RepoStatusChange` 三态，枚举目前是空的 |
| `removeSelf()` / `removeVersion(Long)` | 签名够，实现留待下一单元 | 依赖 chunk 仓库清理，本单元的数据结构为其预留 |
| `LazyLoadVersion(Long)` / `unLoadVersion()` | 够（本次要实现） | 是 restoreVersionTo 的内部机制 |

**`Repo` 的持有数据不足 —— 缺 4 个字段：**

| 缺失字段 | 为什么必须有 |
|---|---|
| `repoId` | `Repository` 分配；chunk 仓库路径与 DB 缓存表的 scope 都依赖它 |
| `targetPath` | 备份目标本体路径（组件注释里明写要持有，但字段缺失） |
| `chunkRepoPath` | 组件注释明写"在文件系统中其对应的chunk仓库的所有者"，却没有存放 chunk 仓库路径的字段 —— **现由该 repo 的 `ChunkManager` 独占该路径，`Repo` 连构造参数都不再收它** |
| `repoType`（目录型 / 文件型） | PRD R3："一个 Repo 指向本机的一个文件或一个文件夹"；PRD UC-15 的两种输出形态、扫描逻辑分支都依赖它 |

### 4.2 `Version` 现有方法 → 够不够

| 方法 | 够不够 | 说明 |
|---|---|---|
| `restoreTo(Path, ChunkManager)` | **签名够，且参数正确** | 传组件引用而非路径：Version 自身不持有 Repo 引用，无循环依赖；调用方（RepoManageEngine 等）无法绕过 Repo |
| `removeSelf()` | 够（本次不动实现） | |

**`Version` 的持有数据完全为空 —— 缺 5 项：**

| 缺失数据 | 为什么必须有 |
|---|---|
| `repoId` | 版本归属；DB 缓存表的 `versionId` 隐含它 |
| `versionId` | `Repository` 分配 |
| `generateTime` | PRD 要求 version 清单展示 generateTime |
| 目录树（folderVersionStructionInfo） | 还原时要重建目录结构与目录 meta data；**lazyLoad 前只存在于 DB，加载后进内存** |
| 文件版本信息列表（fileVersionInfos） | 每个文件的 meta data + chunk 顺序表；**lazyLoad 前只存在于 DB，加载后进内存** |

> **元信息的存放口径**（用户本轮明确）：
> > "因为Version持有 repo的历史版本的还原数据 ,包括 文件目录结构 和 每个文件 metaData 和 每个文件的chunkHash顺序表 , 因为Version本身就是lazyLoad的设计 , 版本的还原依靠将 Version 实例化加载到内存中 , metaData 应该是 在 不加载的时候 只是在 DB里面 , 加载的时候 同时在DB和 内存里面 , 还原依靠的是内存中的Version的 metaData , 文件结构 和 chunkHash顺序表"
>
> 即：**DB 是元信息的权威副本；Version 实例在未加载时为空壳（只有 id 与路径引用），lazyLoad 后才持有元信息；还原只使用内存中的元信息，不在还原过程中回查 DB。**

### 4.2.1 Version 的 lazyLoad 生命周期

```
Repository.loadVersion(repoId, versionId)
    → 从 DB 读出目录树 + 文件版本信息（含 chunk 顺序表）
    → 构造 Version 实例（此时内存中持有全部元信息）

Repo.restoreVersionTo(versionId, targetPath)
    ├─ LazyLoadVersion(versionId)   ← 加载到内存
    ├─ version.restoreTo(...)        ← 只用内存中的元信息还原
    └─ unLoadVersion()              ← 持久化卸载销毁
```

**"未加载时只在 DB" 的落地**：`Version` 实例必须能被构造为"只有 id、没有任何元信息"的状态；此时调用 `restoreTo` 应直接失败（未加载），而不是静默还原出空目录。这与 `VersionEngine.loadVersion` / `unLoadVersion` 的配对是同一件事。

### 4.3 chunk 仓库路径的归属：曾经是缺口，现已定位到 chunk 管理器

骨架注释："在文件系统中其对应的chunk仓库的所有者"、"在该接口内部实现 将 chunker的切分去重入Repo管理的chunk仓库 , 产生chunkOrderList ，并且写入Version"。

最初的骨架 `Repo` 只有一个字段 `isAbnormal`，没有字段存放 chunk 仓库路径，这个"所有者"身份无法落地。此后路径一度由三方持有（`ChunkRepository` / `Repo` / `Version`），2026-12-11 依用户原话收敛为**只由 chunk 管理器独占**：

> "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有"

现已用反射探针实测确认：`Repo` / `Version` / `File` 持有的 `Path` 字段中均无 chunk 仓库路径，只有该 repo 的 `ChunkManager` 持有它。

---

## 5. 需要新增的子组件

以下 8 个组件的**职责边界**从用户原始需求笔记的原话反推得出；**字段与接口签名**是本设计的提议，待用户确认。

### 5.1 切分机制（已下沉为 `File` 的静态方法）与 `ChunkBoundaryDetector`（边界检测契约）

> 原独立的 `Chunker` 已并入 `File` 并删除，依据："切分和投票的机制可以做成File的静态函数方法"。本节保留其设计要点，接口见 `File.cutIntoChunks` / `File.forEachChunk`。

- **原话依据**："CutIntoChunks(filePath,targetPath) return chunks & List<chunkHash> chunkOdrList . chunks : files . each eachFile named as chunkHash.chunk ." / "one repo's all version use one same chunkRepo , it's a design i made , is solve the chunk repetitive issue"
- **切分方式**：**内容定义切分 ( CDC )**。切点由文件内容自身的特征决定，而非按固定字节偏移。
  - **为何必须用 CDC**：定长切分下，在文件开头插入几个字节会让其后所有块的边界整体错位，同一份内容在不同备份中切出完全不同的块，去重随即失效。CDC 只在"内容特征相似处"下刀，因此插入少量字节后其余部分仍切成同样的块。
  - **两种哈希不可混淆**：**边界检测哈希**（Gear / Rabin 滚动哈希）回答"在哪里切"；**chunk 身份哈希**（SHA-256）回答"这块叫什么"，后者决定 chunk 的文件名与去重。二者是两回事。
- **`File` 的切分职责**：读文件、切块、逐块算 SHA-256，产出 chunk 哈希顺序表与块内容。
- **切分的边界**：不写 chunk 仓库（那是 `ChunkManager` 经由窗口）；不投票；不涉及版本、文件身份、缓存；不自行实现滚动哈希；**不把全部块内容同时驻留内存**。
- **切分参数**：最小块大小、最大块大小、目标块大小。切分参数是**区间**而非单一值——这是 CDC 与定长切分的根本差别。
- **`File` 的切分接口**：
  - `cutIntoChunks(Path, ChunkBoundaryDetector, ChunkConsumer)`，仅适用于文件整体可驻留内存的场合。
  - `forEachChunk(Path, ChunkBoundaryDetector, int min, int max, int target, ChunkConsumer)`：流式切分，每切出一块即刻回调交付，内存占用与单块同阶、与文件总长无关。**大文件走此路径。**
- **`ChunkBoundaryDetector` 职责**：判定字节流中何处应切下一块。
- **`ChunkBoundaryDetector` 边界**：纯计算，不触碰文件系统与数据库；不负责计算 chunk 的内容哈希；不规定使用哪一种滚动哈希算法。
- **`ChunkBoundaryDetector` 接口**：`reset()`（处理新文件前复位）、`nextBoundary(byte[] buffer, int from, int to) → int`（返回切点下标，未找到返回 -1）。实现须跨调用维护滚动窗口，并保证切点不落在距上一切点过近处、也不因迟迟无切点而使单块无限增长。
- **默认参数**：最小块 64KB / 目标块 256KB / 最大块 1MB。
- **内存约束**：CDC 块长远小于定长切分，块数可达数十倍。1GB 文件按 64KB 计约 1.6 万块，若全部驻留即占 1GB 内存。故流式交付是 CDC 下的必要条件，而非可选优化。

### 5.2 `ChunkManager`（chunk 管理器）

> 用户最新原话（2026-12-11）：
> > "算了,我认为chunkEngine还是叫做chunkManager比较好 , 将其设计成一个 每个repo都有的一个组件对象 ,  是一个 非常底层的 , 和当前 Repo Version的 深度定制化 备份和还原机制 深度耦合在一起的 一个 技术实现 部件 . 其根本上持有整个chunk文件仓库 , 版本chunk引用表 versionId-chunkHash , file历史身份快速识别缓存 chunkHash-intnlFileId , 他对这些数据拥有绝对的掌控权限 , 对这些数据的全部更改都必须通过调用chunkManager实现 ,不可越过 . 其职责是 在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制 , 提供的接口就是 .openBackUpWindow(versionId) . 这个接口的职责实现 就是 给一个已经稳定的基于当前 repo的最新version备份完成后的 chunkBackUpWindow 作返回值 , 这个window 实现的 就是 让 file在initBackUp内部实现的时候调用 .insertChunk(chunkHash,chunkPath) , 并且在 每个file完成各自的initBackUp之前允许其在内部调用 .cachePreFresh(List<chunkHash>,intnlFileId) , 并且还提供 chunkBackUpWindow在被创建给出去的时候 的最新身份识别缓存的快照副本 , 提供一个hitCache(chunkHash)接口 , 返回 List<intnlFileId> . 这个chunkBackUpWindow 是多线程写入安全的 , 当然设计目的就是允许回滚 , 给出window后 chunkManager不自己保留 chunkBackUpWindow的引用 , 但是 chunkBackUpWindow会带有一个标记 , 这个标记 chunkManager 会自己留下来一份 , 表示在没有发生这次备份调用之前的 repo仓库 状态 , chunkBackUpWindow的 .insertChunk 和 cachePreFresh 在所有file完成initBackUp之后 整个窗口就是一个完整的原子了 , 这时候 就可以调用 chunkManager.write(chunkBackUpWindow) ; 进行写入本次原子操作 , 并且如果发现 版本标记对不上 , 那么说明这期间有其他备份发生 , 那么就认为备份失效 , 此时 chunkBackUpWindow 的一切都不会真实生效"

**它是每个 Repo 各有一个的组件** —— 不是全体 Repo 共用的。这是它与 `VersionEngine`（全体 repo 共用、靠 repoId 参数隔离）的根本分歧。

**它从根本上持有三样东西**：

| 持有物 | 性质 |
|---|---|
| **整个 chunk 文件仓库** | 本 repo 的 chunk 文件目录（`备份库/<repoId>/chunks/`），**路径的唯一持有处** |
| **版本 chunk 引用表**（chunkHash - versionId） | 表1 `chunk_ref_version` —— chunk 存活的唯一权威判据 |
| **file 历史身份快速识别缓存**（chunkHash - intnlFileId） | 表2 `chunk_ref_file` —— 身份归属的权威，亦是内存镜像的来源 |

**它对这些数据拥有绝对的掌控权限** —— 对这些数据的全部更改都必须经由调用它实现，不可越过。原话："他对这些数据拥有绝对的掌控权限 , 对这些数据的全部更改都必须通过调用chunkManager实现 ,不可越过"。

**它把 chunk 机制的两侧合为一处**：

| 侧 | 职责 |
|---|---|
| **引用关系侧** | 两张表的内存镜像；两张表的实际读写；加载 / 刷新缓存并同步数据库；清除版本引用 |
| **文件系统侧** | 本 repo 的 chunk 仓库路径；chunk 文件的新增与删除；读回 chunk 字节 |

**它持有的数据**：

- `repoId` —— 本组件只服务于一个 Repo；两张表以含 `repo_id` 的复合主键分区，查询天然限定在本 repo 作用域内；
- `DataSource` —— 缓存的同步经由它；
- `chunkRepoPath` —— **本 repo 的 chunk 仓库路径，唯一的持有处**；
- `ChunkCacheInDB` —— 两张引用表的实际读写组件；
- 两张表的内存镜像（`chunkHash → Set<intnlFileId>` / `chunkHash → Set<versionId>`）；
- 已存在 chunk 哈希的并发集合（`ConcurrentHashMap.newKeySet()`）；
- 当前打开的 chunk 备份窗口（`ChunkBackUpWindow`）—— 本组件对窗口生命周期的看管全靠它。

**接口**：

- `loadCacheFromDB()` —— 从数据库读出两张表全量，重建内存镜像。**在 Repo 实例化的同时执行**。原话："并且在软件Repo完成实例化的同时从数据库加载缓存到内存"；
- `openBackUpWindow(versionId)` —— **开窗**。产出一个基于"当前 repo 的最新 version 备份完成后"稳定状态的窗口；
- `saveWindow(versionId)` —— **保存**。原子地把窗口中暂存的一切落到仓库，随即将窗口销毁；
- `closeWindow()` —— **关闭**。备份出错时销毁窗口，仓库分毫不动；幂等；
- `removeCacheFresh(versionId)` —— 清除表1 中命中该 versionId 的行。原话："参数被传入 .removeCacheFresh() 里面 , 这个接口就 进行 维护 chunkHash - versionId"；
- `cleanHeadlessChunk()` —— 扫出无头 chunk，清掉表2 中它们的行，并删掉磁盘上对应的文件。原话："其接口应该有 .cleanHeadlessChunk(); 不需要传入参数 , 也不返回参数"；
- `listLiveChunkHashes()` / `listAllChunkHashes()` / `listIntnlFileIds(chunkHash)`；
- `read(chunkHash)` —— 读回 chunk 字节，供还原使用。

**边界**：

- **不做 chunk 的切分，不做身份投票**（那是 `File` 的静态机制）；
- **不认识 Version，不认识 File，不认识身份** —— 它只接受"一批文件用到了哪些 chunk ，各自归属哪个身份"这样的数据；
- **不分配 id**；
- **更新缓存的接口只由 `Repo` 调用** —— 缓存的改写必须与数据库的改写严格同步，二者若分属不同调用者，就会出现"库已改而缓存未改"或反之的窗口。原话："其更新缓存的接口 只应该被 repo调用"；
- **备份进行期间，引用关系侧内容必须保持不变** —— 一个文件刚登记的身份会影响另一个文件的投票，投票结果将随线程调度而变；
- **窗口才是备份期间的写入口** —— 备份期间对 chunk 的写入一律经由窗口，本组件的写接口不直接对备份过程开放。

#### 5.2.1 `ChunkBackUpWindow`（chunk 备份窗口）

**它是 `ChunkManager` 在一次备份操作期间发出去的一件** —— 是各 `File` 在 `initBackUp` 内部与 chunk 机制打交道时唯一能碰的东西。

**窗口是"暂存区" , 不是仓库本身**：

| 段 | 谁做 | 做什么 | 仓库状态 |
|---|---|---|---|
| **开窗** | `Repo` → `chunkManager.openBackUpWindow(versionId)` | 产出窗口：定格身份缓存快照；**占用本 repo 的 chunk 机制**（已有窗口则拒绝） | 分毫未动 |
| **填写** | 各 `File.initBackUp(sourcePath, window)` | `window.insertChunk` 登记新 chunk；`window.claimNewChunk` 原子去重；`window.cachePreFresh` 预登记身份；`window.hitCache` 查快照投票 | 分毫未动（暂存区） |
| **保存** | `Repo` → `chunkManager.saveWindow(versionId)` | 原子落地 → **窗口销毁** | 一次性变更 |
| **关闭** | `Repo` → `chunkManager.closeWindow()` | 销毁窗口，一切丢弃（备份出错时） | 分毫未动 |

**若不提交，窗口作废，仓库分毫未动** —— 这就是"允许回滚"的含义。原话："当然设计目的就是允许回滚"。

**窗口是多线程写入安全的** —— 备份期间多个 `File` 并发切分，彼此经由同一个窗口写入，故窗口内部的一切集合都必须是并发安全的（`ConcurrentHashMap` / `ConcurrentHashMap.newKeySet()`）。原话："这个chunkBackUpWindow 是多线程写入安全的"。

**窗口携带打开时的身份识别缓存快照** —— 各 `File` 依此投票。快照在窗口打开时定格，此后不随窗口内的预刷新而变，故投票结果不受线程调度影响。原话："并且还提供 chunkBackUpWindow在被创建给出去的时候 的最新身份识别缓存的快照副本 , 提供一个hitCache(chunkHash)接口 , 返回 List<intnlFileId>"。

**窗口由 `ChunkManager` 持有并监控其整个生命周期** —— 原话："我觉得不如直接 让 chunkManager内部持有和监控 chunkBackUpWindow的整个生命周期 , 其对外提供 closeWindow()接口 ,如果 备份出错 , 那么外部可以调用直接销毁window , 也提供saveWindow(Long versionId) ; 这里的参数传入本质是一种约定 , 我希望最打开window的version实例来保存 , 而不是被随便一个version保存 . 因为 window已经被chunkManager持有了" 。`ChunkManager` 记住此刻自己持有一个窗口，于是同时只容得下一个，窗口也只能由开出它的那次备份保存。

**窗口不持有 `ChunkManager` 的引用** —— 它只是把自己准备好的东西交出去，由 `ChunkManager.saveWindow(versionId)` 单向取材。

**窗口的接口**：

- `insertChunk(chunkHash, chunkPath)` —— 登记一个新 chunk（**只登记，不写盘**）；
- `claimNewChunk(chunkHash)` —— **原子认领**：并发切出同一块时，只有认领到的那一个负责写盘。原话："在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制"；
- `cachePreFresh(chunkHashes, intnlFileId)` —— **预**刷新身份登记：只放进窗口，尚未落到表2，也不改变窗口内的快照。原话："在 每个file完成各自的initBackUp之前允许其在内部调用 .cachePreFresh(List<chunkHash>,intnlFileId)"；
- `hitCache(chunkHash)` —— 查快照，返回命中它的身份列表。原话："提供一个hitCache(chunkHash)接口 , 返回 List<intnlFileId>"；
- `isHit(chunkHash)` —— 该块是否已在仓库中；
- `versionId()` —— 窗口所归属的版本 id，也是"这个窗口该由谁来保存"的凭据；
- `newIntnlFileIds()` / `newVersionRefs()` / `insertedChunks()` / `involvedChunkHashes()` —— 供 `ChunkManager` 提交时取材。

#### 5.2.2 `ChunkWindowBusyException`（备份正在占用缓存）

- **组件定位**：窗口已开着、而另一次备份又来开窗时抛出，以拒绝后者。
- **原话**："外界如果 在 chunkManager已经加载了一个window的情况下 想要调用 openWindow() 会被直接拒绝 并且抛出异常 . 提示 备份正在占用缓存"。
- **持有数据**：所属 repoId + 占用者的 version id + 已打开的窗口（只读凭据）。
- **边界**：只作通知；不排队、不重试、不自行维护。接收方应在当前备份结束后重新发起备份。

**悲观拒绝锁 vs 乐观锁**：悲观锁在**开窗那一刻**就把后来的备份挡在门外；乐观锁则让两次备份都跑完，到提交时才发现过期，整批作废。用户选了前者 —— 原话："本质上就是把上面的乐观锁设计变成了 悲观拒绝锁设计"。**这个锁防的是"多个来源触发备份机制"**：备份入口是 `Repo.backUp()`，而 `Repo` 可被多处触发；两次备份同时改动同一个 chunk 仓库，引用关系将彼此踩踏。原话："上面的window是直接开给 新增version备份用的 , 为的就是防止多个来源触发备份机制"。

#### 5.2.3 合并之前的两难

合并前，缓存侧（`ChunkCacheInRAM`）与文件系统侧（`ChunkFileSys`）的判据互不重叠：前者知"谁还需要"，后者知"文件在不在"。原话因此指出："其边界就是 清理无头chunk单靠其一个无法完成"。合并后二者成为同一组件内的两侧。

合并后，"某块 chunk 是否需要写入"与"某块 chunk 是否已经存在"这两个判据在同一处得到解答，"清理无头 chunk"也不再需要跨组件分工。

### 5.3 `ChunkCacheSnapshot`（缓存快照）

- **组件定位**：`ChunkManager` 在某一时刻的内容的一份**不可变拷贝**（record），通常由它在开启窗口时交给该窗口，随窗口一同发出。
- **持有数据**：`Map<String, Set<Long>> chunkHash → intnlFileId 集合`（深拷贝并转为不可变）。
- **职责**：为备份过程中的身份识别投票提供**唯一且稳定**的依据。
- **边界**：只读；不判断存活性；不做投票统计（那是 `File` 的职责）；不触碰数据库与文件系统。
- **接口**：`identitiesOf(chunkHash) → Set<Long>` / `isHit(chunkHash) → boolean`。
- **为何必须是不可变快照**：投票是并发发生的。若各 `File` 直接读一份可变的缓存，一个文件刚登记的身份会影响另一个文件的投票，投票结果将随线程调度而变。快照在备份开始前一次性取得，备份期间不再变化。
- **为何由 `ChunkManager` 在开窗时定格并随窗口发出**：`Version` 不持有缓存组件（它只被临时借入），自己去取就等于持有；而"何时取快照"是备份编排的时机问题，属 `Repo`。快照在**开窗时**取得，早于任何一次文件备份开始 —— 否则拿到的将是"半本次备份"的身份分布。

### 5.4 `ChunkCacheInDB`（数据库缓存表组件）

- **原话依据**："DB "cache in DB" : only one table : chunkHash - intnlFileId - versionId , n : n : n . no same Line" / "cacheInDB.writeIn(all newly generated chunkHash - intnlFileId - versionId)" / "cacheInDB.removeVersion(versionId)" / "cache.refresh()" / "cache.getChunkHashList(); chunkRepo.removeHeadlessChunk(chunkHashList)"
- **组件定位**（用户本轮明确）：**是 Repo 的子组件，只能被 Repo 调用，不允许其他组件调用。**
- **职责**：持久化 chunk 的两条引用关系；提供本 Repo 存活 chunkHash 全集；按版本删除引用并级联清理。
- **边界**：只管这两张表；不分配 id，不碰文件系统，不直接被 RepoManageEngine / autoBackUper / Repository 调用。
- **持有数据**：数据库连接（注入的 `DataSource`）；**本组件所属的 `repoId`**（构造时注入，所有查询天然限定在本 repo 作用域内）；表结构本身。
- **接口**（`repoId` 由构造注入，不出现在方法签名里）：
  - `writeInVersionChunk(chunkHash, versionId)` —— 表1 新增引用
  - `writeInFileChunk(chunkHash, intnlFileId)` —— 表2 新增引用
  - `removeVersion(versionId)` —— **按有序规则**做级联清理（见 §5.4.3）
  - `listLiveChunkHashes() → Set<String>` —— 本 repo 存活 chunk 全集（表1 去重）
  - `listIntnlFileIds(chunkHash) → Set<Long>` —— 表2 查询

#### 5.4.1 两张表的设计

用户本轮明确："对于 每个Repo , 需要一张 chunkHash-versionId 和 chunkHash-intnlFileId 表"。

```
表1  chunk_ref_version        （谁需要这个 chunk）
      repo_id       ─┐
      chunk_hash     ├─ 复合主键 (repo_id, chunk_hash, version_id)
      version_id    ─┘

表2  chunk_ref_file           （这个 chunk 属于哪个内部文件身份）
      repo_id       ─┐
      chunk_hash     ├─ 复合主键 (repo_id, chunk_hash, intnl_file_id)
      intnl_file_id ─┘
```

> **主键说明**：用户原话"应当把 repoId 作为 主键"。单独的 `repo_id` 不能作主键（一个 repo 会有多行），因此实现为**含 `repo_id` 的复合主键**。这正是原话意图：表按 repo 分区，跨 repo 的 chunk 引用永不混在一起。
>
> **与原话 "only one table" 的关系**：原话描述的是"缓存表"这一族（"cache in DB"），本设计把它落成两张表 —— 因为它承载的是两条**语义不同**的关系：`chunk ↔ version`（存活性）与 `chunk ↔ intnlFile`（身份归属）。混在一张三元组表里会丢失前者的独立性，而前正是"无引用 chunk"判据的来源。原话 "n : n : n" 描述的正是这两条 n:n 关系。

#### 5.4.2 备份时的维护（每次备份）

```
1. 表1: (repo_id, chunk_hash, version_id) ← 本次版本引用的每个 chunk
2. 表2: (repo_id, chunk_hash, intnl_file_id) ← 投票定出的身份
3. RAM 缓存: chunkHash → intnlFileId 集合（表2 的内存镜像）
```

#### 5.4.3 删除 Version 时的有序维护（关键）

用户本轮明确："每次备份 和 删除 Version , 都必须先维护 chunkHash-versionId 表 , 删除Version的时候顺便删除 这张表里面 命中 versionId的那部分 , 如果有的chunkHash因此而消失了 , 那么顺手删除 chunkHash-intnlFileId里面的 那个chunkHash"。

```
删除 version V：
  ① 表1: 删掉所有 version_id = V 的行
  ② 收集被删行的 chunk_hash 集合 S
  ③ 对每个 h ∈ S：查表1（限本 repo）是否还存在 h 的行
        不存在  → h 已成为无引用 chunk
                    → 表2: 删掉 h 的所有行
                    → RAM 缓存: 移除 h
        仍存在  → h 被其他 version 共享（去重生效），不动表2
```

> **"消失"的准确含义**：不是"这个 chunk 只被 V 引用"，而是"**在本 repo 范围内，表1 里已不存在任何引用 h 的行**"。这是 `removeHeadlessChunk` 的判据 —— 表1 是存活的唯一权威来源。
>
> **为什么级联删表2 是安全的**：表1 已宣告"没有任何版本需要 h"，那么"h 属于哪个内部文件身份"这件事已无意义（对应的物理 chunk 文件也将被清理）。该 chunk 若在将来被需要，届时按新身份重新投票即可。
>
> **物理文件的删除时机**：表层面的清理（表1 / 表2 / RAM）在删除 version 时**即时**完成；磁盘上 `备份库/<repoId>/chunks/<hash>` 的物理删除由 `ChunkManager.cleanHeadlessChunk()` 执行 —— 它读表1 的存活集合，与 chunk 目录求差集，删除差集。chunk 仓库目录内每一个文件都是一个 chunk（文件名即 chunkHash），故可直接求差集，无须按后缀甄别。物理清理是幂等的批量操作，与原话 "#### Auto remove headless chunk" 的独立章节对应。
>
> **表层面的清理与物理清理现同属一个组件**：合并之前分属 `ChunkCacheInRAM`（知"谁还需要"）与 `ChunkFileSys`（知"文件在不在"），原话指出二者必须配合："其边界就是 清理无头chunk单靠其一个无法完成"。合并之后，二者是同一组件内的两侧，可一并完成。

> **与 `Repository` 的分工**：`Repository` 管 repo / version 的元信息与 id 分配；`ChunkCacheInDB` 管这两张 chunk 引用表。两者操作不同的表，职责不重叠，共同使用同一个 `DataSource`。

### 5.5 `File`（单个文件的内存投影）

- **原话依据**："combine the fileMetaDatas and chunkOdrLists together as FileVersionInfos . FileVersionInfo have other infos : 1. sfcFileId : auto create 2. intnlFileId : NULL keep just now . 3. versionId : = folder versionId" / "fileVersionInfos alse restore thie file's relative path of the folder , so can we put the file in the right place ."
- **定位**：Repo 的特定 Version 下，众多文件中的**单个**文件在内存中的实例投影。是 `Version` 的子组件，被 `Version` 调用以实现整体的版本还原。
- **持有数据**（按性质分三类）：
  1. **原文件属性** —— `metaData: FileMetaData`（见 §5.6a）
  2. **备份产生的还原依据** —— `relativePath`、`chunkHashList: List<String>`、`chunkRefs`
     - **`chunkRefs`** —— 该文件所引用的 chunk 的**引用信息**（哈希）。刻意不持有 chunk 的字节内容：单靠 `File` 无法独自维护 chunk，因为 chunk 存放在 Repo 的 chunk 仓库中，由 chunk 仓库负责落盘与清理。
  3. **本软件赋予的身份** —— `sfcFileId`、`intnlFileId`、`versionId`
- **拥有的状态**：`isInitFinished` —— 初始化是否完成。初始化完成意味着内部身份已确定，此后本对象不再接受身份变更。
  - `setIntnlFileId(Long)` 与 `asFileIntnlFile()` 都会使初始化完成；**初始化完成后再次调用这两个接口被视作无效** —— 不改变数据，也不抛异常。
  - 不提供"是否已有内部身份"的判定接口 —— 本对象不管"自己是不是 intnlFile"，那不是它的职责。
- **边界**：不触碰 chunk 仓库、不读写 chunk 字节；不触碰文件系统（属性由采集方读入、由 Version 恢复）；不读写数据库；不认识 `Repo`；不做扫描、切分、投票、id 分配。

### 5.6a 原文件属性（不单独成类）

- **原话依据**："fileMetaDatas : a list . every Node 'fileMetaData' contains the meta data of each file in target folder ."
- **决策**：不单独成类，**直接平铺在 `File` 与 `FolderStructure` 的字段上**（用户本轮明确）。
- **字段**：`size`、`lastModifiedTime`、`permissions`（POSIX 权限位）、`owner`、`group`。
- **不采集的字段**：创建时间（Linux ext4 不记录，读出不可靠）、最后访问时间（读取文件本身即改变它）、隐藏标记（Linux 上可由文件名推得）。
- **降级处理**：权限位与属主在不支持 POSIX 的系统上不可用，此时 `permissions` 为空集、`owner`/`group` 为 null。
- **接口**：
  - `asFileIntnlFile()`（原话 "let intnlFileId = sfcFileId"）、`setIntnlFileId(Long)`、`isInitFinished()`
  - **`outPutFileToPath(Path path, ChunkManager chunkManager)`** —— 把自身内容输出到指定路径。**不依赖 Version 的文件夹结构**，只管输出到可达路径下。
  - **`outPutFileToFolder(Path folderPath, ChunkManager chunkManager)`** —— 把自身内容输出到指定目录结构下的它自己的位置。**前置条件**：该版本的文件夹结构必须已被输出且能被找到，否则报错。因为落位完全依赖 `relativePath`，整体结构不存在则无处安放。
  - 两个接口都需要 `ChunkManager`：输出的内容全靠 chunk 还原，`File` 依 chunk 哈希顺序表向该组件索求字节并拼接。`File` 自身不持有 chunk 仓库路径，也不知它在哪。

> **`sfcFileId` 的分配口径**：per-Repo 计数器，取"本 repo 已用 `intnlFileId` 的最大值 + 1"。该最大值从 version 元信息表统计得出（空文件也在表内，其 chunk 顺序表为空），因此**跨进程重启不复用已用过的 id**。

### 5.6 `FolderStructure`（文件夹结构的内存投影）

- **原话依据**："let folderStruction infos as folderVersionStructionInfos" / "function reStoreFolderStruction(folderVersionStructionInfo,targetFilePath) reBuild folderStruction below targetFilePath . Using version folder struction info , restore every folder's meta data and the whole folder's struction ."
- **定位**：与 `File` 同理，是 `Version` 的子组件，被 `Version` 调用以实现整体的版本还原。
- **持有数据**：`relativePath`、`metaData: FileMetaData`（该目录自身的原文件属性）、`children: List<FolderStructure>`（直属子文件夹的**实例投影**）。
  - 保持逐层的子节点**对象**而非拍平成一维路径列表 —— 因为原话要求"every Node is a symbol of each folder , **node have the folder's meta data**"，每个节点必须持有自己的 metaData。
- **接口**：
  - **`outPutFolderStructureTo(Path path)`** —— 逐层建立各个文件夹。只建结构，不恢复属性（属性恢复见下一条）。
  - **`outPutFolderMetaData(Path path)`** —— 在全部文件写入完毕之后，由深至浅恢复各目录属性。只读目录会妨碍其下文件写入，故属性必须延后恢复。
- **边界**：输出动作限于目录本身，不写文件、不触碰 chunk；不读写数据库；不认识 `Repo`；不含文件（文件由 `Version` 与 `File` 承载，还原时按相对路径对齐）。

### 5.7 内部文件身份投票器（已下沉为 `File.voteOutIntnlFileId`）

> 原独立的 `IntnlFileIdVoter` 已并入 `File` 并删除，依据："切分和投票的机制可以做成File的静态函数方法"。本节保留其判定规则。

- **原话依据**："function VoteOutIntnlFileId(cacheInRAM , chunkOdrList) return intnlFileId : cacheInRAM just like a hashTable , meaning evry chunkHash is used by which intnlFile . a chunkHash maybe used by many intnlFiles . and let versionFile's chunk's chunkHash to hit cache , to count which intnlFile ocr most frquently . get the intnlFileId / if the intnlFileId ocred most frquently count / versionFile's chunk count > 50 % , we thk this version file is evolved form that intnlFile . else auto create a intnlFile(can't be with ids already in cache) ."
- **职责**：拿本次文件的 chunk 顺序表去命中**缓存快照**，统计各 intnlFileId 命中数；命中最多者占比 **> 50%** 则沿用该身份，否则取自身的 `fileId` 作为新身份。
- **边界**：不写缓存（写由缓存组件在全部文件结束后统一进行）；不碰文件系统；不做切分。
- **持有数据**：无状态（依赖传入的命中身份列表）。计票用的 `VoteCounter` 是本次投票的局部对象，由调用线程独占。
- **接口**：`File.voteOutIntnlFileId(chunkHashes, fileId, hitIdentities) → Long intnlFileId` —— 第三参数是各块 chunk 各自命中的身份列表（由 `window.hitCache(chunkHash)` 逐块取得后汇总）。

> **阈值取"严格大于"**：原话 "if the intnlFileId ocred most frquently count / versionFile's chunk count > 50 %"。注意是 `>` 不是 `>=`。
>
> **空 chunk 顺序表**（空文件，chunk 数为 0）：分母为 0，不进入投票分支，直接取新分配的 `sfcFileId` 作为 `intnlFileId`（等价于原话 `asFileIntnlFile()` 的首次备份情形）。
>
> **命中计数口径**：对本次文件的每个 chunkHash，取其在 RAM 缓存中对应的**全部** intnlFileId，对每个候选身份各计 1 次（一个 chunk 可被多个身份引用）。

### 5.8 `Repository`（数据库抽象层）

- **原话依据**（用户沟通上下文，repository 段）：
  > "repository组件 是操作关系型数据库的抽象层 , 职责是 在repo和version创建时候 , 先提供接口在数据库中创建对象(实际上就是分配Id和相应的存储结构) , 在软件启动时 从数据库中获取repo , 在 需要还原时 从数据库中 获得version(主要是文件结构和文件meta data) , 提供repo和version的刷新一致性接口 用以维持当前运行时repo 和version 的数据和状态 与 数据库中的状态一致 , 对于 autoBackUper 提供储存 每个repo的自动备份间隔时间 和 刷新一致性 . 设计上 关系型数据库 只管 可以被字段化的部分 , 备份产生的 数据文件 并不在其职责范围内 , 数据库只是持有其路径引用 ."
  > "所以Version的创建过程 应该先调用Version version = repository.generateVersion(Long RepoId) . 将repoId传入 , 然后其传出已经分配Id但是还为初始化的Version对象 , 然后 repo.backUp(version) ; 将version传入 , 由Repo的backUp方法内部将其初始化和填充数据 . 然后 repository.save(version)"
- **职责**：分配 repoId / versionId；持久化 version 元信息（目录树、文件 meta data、chunk 顺序表）；启动时加载 repo；按需加载 version；提供 repo / version 的刷新一致性；提供本 repo 的 versionId 集合。
- **边界**：**不操作 chunk 缓存表**（那是 `ChunkManager` 的职责）；两者操作不同的表，共用同一个 `DataSource`。
- **边界**：只管可被字段化的部分；数据文件不在其职责范围，DB 只持有路径引用。
- **接口**（按原话的顺序与语义）：
  - `generateRepo(Path targetPath) → Repo`
  - `generateVersion(Long repoId) → Version`
  - `loadRepos() → List<Repo>`
  - `loadVersion(Long repoId, Long versionId) → Version`
  - `saveVersion(Version version)`
  - `refreshRepo(Repo repo)` / `refreshVersion(Version version)`
  - `loadAutoBackupState(Long repoId)` / `saveAutoBackupState(...)` —— 属 autoBackUper 范围，本单元只需接口存在，不实现。
  - `listVersionIds(Long repoId) → List<Long>` —— 本 repo 的全部 versionId（供 `Repo` 判断某 version 是否存在）。

> **`ChunkCacheInDB` 不再需要它**：双表设计下 `repo_id` 是复合主键的一部分，`ChunkCacheInDB` 构造时注入自己的 `repoId`，所有查询天然限定在本 repo 作用域内。

### 5.9 组件归属关系

```
RepoManageEngine                （只管 Repo 的生命周期：创建 / 提供引用 / 销毁）
    │  创建与销毁时调用
    ▼
Repository ──────────┐          （DB 抽象层：被 RepoManageEngine 与 Repo 共同依赖的下级组件）
    │ 分配 id / 存元信息 │      RepoManageEngine 用它创建与加载 repo ;
    ▼                   ▼      Repo 用它产生 version , 维护 version , 维护自身
Repo ──────────────► chunkManager 包               （chunk 机制管理层）
  │                    │
  │                    ├─ ChunkManager             ★★ 每个 repo 各有一个
  │                    │    │                     ★ 引用关系侧 + 文件系统侧 合为一处
  │                    │    │                     ★ 持有该 repo 的整个 chunk 文件仓库
  │                    │    │                     ★ 持有版本 chunk 引用表与身份识别缓存
  │                    │    │                     ★ 对这些数据拥有绝对掌控权 , 不可被越过
  │                    │    │                     ★ 唯一入口 : chunk 文件的新增与删除 + 缓存同步
  │                    │    ├─ ChunkBackUpWindow  ★★ 一次备份发出去的一件 : 暂存区
  │                    │    │    │               ★ 并发去重裁决 + 身份快照的持有者
  │                    │    ├─ ChunkWindowBusyException ★ "备份正在占用缓存"：悲观拒绝锁的拒绝面
  │                    │    ├─ ChunkWindowWatchdog  ★ 窗口看门狗：闲置过久则主动销毁
  │                    │    ├─ ChunkCacheInDB     两张引用表
  │                    │    │    ├─ chunk_ref_version (repo_id, chunk_hash, version_id)
  │                    │    │    └─ chunk_ref_file    (repo_id, chunk_hash, intnl_file_id)
  │                    │    └─ ChunkNaming        chunk 文件命名约定（文件名即 chunkHash）
  │                    │
  │                    ├─ ChunkCacheSnapshot     record：某一时刻缓存的不可变拷贝
  │                    │                          身份识别投票的唯一依据（由窗口持有）
  │                    │
  │                    └─ FileRef                chunk 引用关系的传递对象
  │
  │   （切分与投票不在此 —— 它们是 File 的静态方法）
  │   （ChunkBoundaryDetector 切点判定契约在 version 包，算法可替换）
  │
  ├─► VersionEngine                     （全 repo 共用：以 repoId 参数隔离）
  │     └─► Version                     （懒加载；其子对象）
  │           ├─ FolderStructure       （文件夹结构投影）
  │           └─ File                  （单个文件的投影，含 chunk 引用）
  │
  ★ chunk 仓库路径只存在于该 repo 的 ChunkManager 内部
    Repo / Version / File 均不持有该路径，需要时经由组件引用或窗口行事
```

**`chunkManager` 包的定位**：

- 包内全部是 **Repo 的 chunk 机制管理层**，不是通用工具。通用工具的特点是"谁都能用"；这里的特点是"只有 Repo 用"。
- 完整包路径：`com.lsla.lslanoe.Domain.Repo.chunkManager`（嵌套在 `Domain.Repo` 之下，读作"Repo 的 chunk 机制管理层"）。
- 之所以分成"缓存"与"文件系统"两个组件：二者的**判据互不重叠** —— 缓存组件知"谁还需要这个 chunk"，文件系统组件知"这个 chunk 文件在不在磁盘上"。"清理无头 chunk"这件事需要两者同时到场，单靠其一无法完成。

**可见性上的诚实说明**：跨包引用要求 `public`，因此"只应该被 Repo 调用"在子包这一侧**无法由编译器强制**，只能靠约定。为此采取两项收敛措施：

1. **public 面压到最小**：`ChunkManager` 只暴露职责内的方法；内部件（`ChunkCacheInDB` / `ChunkNaming`）不越界。
2. **不持有引用**：除 `Repo` 外，任何组件都不长期持有 chunkManager 包的组件 —— `Repository` 不持有、`RepoManageEngine` 不持有、`Version` 不持有（它只在参数中临时转交）。

**`Version` 依赖 chunkManager 包**：但它依赖的是**窗口**与**组件引用**，而非 chunk 仓库路径。`Version.initBackUp(window)` 把窗口交给各 `File`，由它们经窗口登记新 chunk、原子去重、查身份快照；`Version.restoreTo(targetPath, chunkManager)` 把组件交给各 `File`，由它们向组件索求 chunk 字节。版本因此无法知道 chunk 仓库在磁盘上的位置 —— 它连路径都拿不到。

**chunk 管理器是 per-Repo 的 , 去重天然是 per-Repo 的**：这是 §3.1 约束 ① "不做全局 chunk 去重" 的直接推论 —— 每个 repo 各有自己的管理器与自己的 chunk 仓库 , repo A 的 chunkHash 根本不会被 repo B 看见 , 投票无从跨 repo 串味 .
两张引用表亦以含 `repo_id` 的复合主键分区 , 使查询天然限定在本 repo 的作用域内 .
**这是它与 `VersionEngine` 的分野** —— 后者共用而以 repoId 参数隔离 , 前者则干脆各持一份 .

---

## 6. 备份流程（G1）

### 6.1 调用链

**外部的调用方式**（用户本轮明确）：从 `RepoManageEngine` 取得 `Repo` 引用 → 直接调用 `repo.backUp()` / `repo.restoreVersionTo(versionId, path)`。**备份与还原不经过 `RepoManageEngine` 转发** —— 该引擎只负责 Repo 的生命周期。

**`Version` 的整个生命周期由 `Repo` 负责，外部不接触 Version**（用户本轮明确）：`backUp()` 无参数，Version 由 Repo 自行产生。

```
repo.backUp()
    ├─ 0. 前置校验：isAbnormal 为 true → 拒绝；targetPath 不可达 → 抛运行时异常
    ├─ 1. versionId = versionEngine.generateVersion(repoId)
    │        只在数据库中创建 Version 记录 , 预分配 versionId ,
    │        该记录处于未初始化状态 . **不加载 , 不持有实例**
    ├─ 2. version = versionEngine.loadVersion(repoId, versionId)
    ├─ 3. window = chunkManager.openBackUpWindow(versionId)  → ChunkBackUpWindow
    │        **开窗** . 窗口携带此刻的身份识别缓存快照副本 .
    │        **若已开着窗口 , 开窗被直接拒绝** , 抛 ChunkWindowBusyException , 提示"备份正在占用缓存" .
    │        **此刻仓库分毫未动** —— 窗口是暂存区 .
    ├─ 4. version.initBackUp(window)   → BackUpSummary
    │     │
    │     ├─ 4.1 Version 自行完成备份
    │     │        │
    │     │        ├─ a. **扫描** 目标树 → FolderStructure + List<File>
    │     │        │        Version.scanTargetTree(targetRootPath, versionId, repoId) — static 纯函数
    │     │        │        每个 File 已持有 relativePath 与 fileId ，但**尚未初始化**：
    │     │        │        无 chunk 哈希顺序表 ，无内部身份
    │     │        │        相对路径以目标根本身为基准 ，不含目录名
    │     │        │        目标为单个文件时无文件夹结构 （folderStructure 为 null）
    │     │        │        （符号链接直接跳过：不跟随、不入清单）
    │     │        │
    │     │        ├─ b. **转交窗口** 给各 File
    │     │        │        window → 登记新 chunk + 原子去重 + 身份快照查询
    │     │        │
    │     │        ├─ c. **多线程**调用各 File.initBackUp(sourcePath, window)
    │     │        │     ← 文件间并行，文件内串行
    │     │        │     │
    │     │        │     └─ File.initBackUp(sourcePath, window)
    │     │        │          ├─ CDC 串行切分，每切出一块：
    │     │        │          │     ├─ sha256 → chunkHash
    │     │        │          │     ├─ 查**窗口内的身份快照**（只读，上一次备份的身份分布）
    │     │        │          │     │    ├─ 命中已有身份 → 该身份记一票
    │     │        │          │     │    │                  → **丢弃块字节**（去重），但 chunkHash 仍入顺序表
    │     │        │          │     │    └─ 未命中 → window.claimNewChunk(chunkHash) 原子认领
    │     │        │          │     │                  → 认领到 → window.insertChunk(chunkHash, path)（暂存 , 提交时才落盘）
    │     │        │          │     │                  → 未认领 → 丢弃块字节（别的文件正切出同一块）
    │     │        │          │     │                  → 无论认领与否，chunkHash 均入顺序表
    │     │        │          │     └─ chunkHash 入 chunkHashOrderList
    │     │        │          ├─ 投票判定：最高票 / chunk 总数 > 50% → 沿用该身份
    │     │        │          │      否则 → 内部身份 = 本文件的 fileId
    │     │        │          ├─ window.cachePreFresh(chunkHashes, intnlFileId) 预登记身份
    │     │        │          └─ 置为初始化完成
    │     │        │
    │     │        └─ **汇总产出** BackUpSummary
    │     │             （各文件的 chunkHashList + intnlFileId / 去重后的 chunk 集 / versionId）
    │     │
    │     └─ 4.2 （无 : 备份期间不写数据库 , 也不写 chunk 仓库 . 一切暂存于窗口）
    │
    ├─ 4.3 chunkManager.saveWindow(versionId)
    │        **原子保存** . versionId 与窗口归属不符 → 拒绝 ;
    │        相符 → 一次性落地 :
    │          · 窗口中的新 chunk 写入本 repo 的 chunk 仓库
    │          · 窗口中的新身份落入表2 , 并刷新内存镜像
    │          · 窗口所涉全部 chunk 与本版本建立引用 , 落入表1 , 并刷新内存镜像
    │        落成后 , **窗口即被销毁** , 本 repo 的 chunk 机制重回空闲 .
    │        （备份出错时走 chunkManager.closeWindow() : 窗口销毁 , 仓库分毫不动 .）
    │
    ├─ 5. versionEngine.unLoadVersion(repoId) —— **持久化本版本备份产生的一切数据**
    │                                    (文件夹结构/文件基本信息/历史身份/chunk顺序表) , 然后卸载
    │
    └─ （返回）
```

### 6.2 关键细节

- **step 1 的异常**：用户原话"repo.backUp()已经在执行途中发现路径不可达 直接抛出运行时异常 , 然后 异常处理器接收异常"。本单元实现抛出，异常处理器不在本单元范围。
- **VersionEngine 不提供备份与还原接口**：备份与还原是 `Version` 自身的行为，由 `Repo` 取得 `Version` 实例后直接调用其 `initBackUp()` 与 `restoreTo()`。`VersionEngine` 只管生命周期：创建、加载、卸载、删除。
- **Version 的生命周期归 VersionEngine 管**：Version 的创建、懒加载、卸载三类动作都由 `VersionEngine` 负责，`Repo` 不直接持有 `Version`，一律经由它取得。理由是 Version 的生命周期较长且阶段较多（未初始化 / 已初始化），散落在 `Repo` 中不易看清。
- **只读加载已被取消**（见 §6.2 末）：还原与查看走同一个 `loadVersion`。一个版本完成备份后其元信息便不再变化，无需另一个状态来"防止误写"。
- **Repo 的职责收窄**：备份的内在过程全部下沉到 `Version.backUp()`，`Repo` 只负责"调用 Version 完成备份"以及维护本 Repo 仓库自身的状态。
- **`ChunkManager` 的权限划分**：它持有两张引用表的**写入与删除**权限 , 负责把内存镜像与数据库同步 ; 同时它是 chunk 文件的**唯一写入口** , 并独占本 repo 的 chunk 仓库路径 .
- **`ChunkManager` 的三个关键接口**：
  - `openBackUpWindow(versionId)` —— 开窗 . 交出此刻的身份识别缓存快照副本 . **已开着窗口时直接拒绝** , 抛 ChunkWindowBusyException .
  - `saveWindow(versionId)` —— 原子保存 . 把窗口中的新 chunk 、 新身份与新版本引用一次性落地 , 随即将窗口销毁 . versionId 与窗口归属不符则拒绝 .
  - `closeWindow()` —— 关闭窗口 . 备份出错时销毁窗口 , 仓库分毫不动 . 幂等 .
  - `removeCacheFresh(versionId)` —— 清除表1 中命中该 versionId 的行 .
  - `cleanHeadlessChunk()` —— 扫描表2 中的全部 chunk 哈希 , 凡在表1 中已不存在的即为无头 chunk , 清除其表2 的行 , 并删掉磁盘上对应的文件 .
- **`ChunkManager` 的文件侧接口**：`read(chunkHash)`（读回 chunk 字节）· `listLiveChunkHashes()` / `listAllChunkHashes()` / `listIntnlFileIds(chunkHash)` .
- **删除版本的完整流程**：`Repo.removeVersion` → `VersionEngine.removeVersion` （删元信息记录 , 取回该版本曾占用的 chunk 哈希） → `chunkManager.removeCacheFresh(versionId)` （清表1） → `chunkManager.cleanHeadlessChunk()` （清无头 chunk : 引用关系与磁盘文件一并清理）。
  - **后两步在合并前曾须两个组件配合** —— 缓存组件扫出"谁已无版本需要"，文件系统组件删掉磁盘上的文件。原话："其边界就是 清理无头chunk单靠其一个无法完成" 。合并之后二者同属一个组件 , 一并完成 .
- **step 4.1 与 4.3 的分工（写入时机）**：各 `File.initBackUp()` 期间**只往窗口里暂存 , 不写 chunk 仓库 , 不写数据库**。这是并发备份能够正确投票的前提 —— 若各文件在 `initBackUp()` 内各自刷新缓存，则一个文件刚登记的身份会立刻影响另一个文件的投票，投票结果将随线程调度而变。故一切写入被推迟到全部文件完成后 , 由 `Repo` 发起一次原子提交 .
- **快照必须在备份开始前取得**：快照反映的是上一次备份结束时的身份分布。若在备份中途取得，拿到的是"半本次备份"的身份分布，投票基准便不再是上一次备份的结束态。故快照在**开窗时**定格 , 并随窗口一同发出 .
- **chunk 仓库的并发安全**：新 chunk 由 **`ChunkBackUpWindow` 内的并发集合**原子认领，故各文件并行写入互不干扰：同一个新 chunk 被多个文件遇到时，只有认领到它的那个文件负责写盘，其余文件丢弃该块字节（去重）。
- **去重判据为什么不在缓存侧**：缓存侧的内存镜像是上一次备份结束后留下的**身份分布**，它在整个本次备份期间**不变**。拿它判断"这块是不是新出现的"，本次备份中刚写盘的 chunk 对其他文件就不可见，同一份内容会被重复写盘，写盘先后取决于线程调度。故判据必须是另一份**可并发写**的集合 —— 本轮把它归入**窗口** , 因为"新增 chunk 必须调用它"与"去重也得依靠它"本是同一件事 . 判据随本次备份存活 , 而非跨备份存活 .
- **并发缓存的性质**：内部是 `ConcurrentHashMap.newKeySet()`，平均存取常数时间，满足"几乎就像是哈希表一样"的快查要求；`window.claimNewChunk` 是原子的，多个文件并发争抢同一块时只有一方认领成功。
- **`File` 不持有任何 chunk 部件**：`File` 只持有本文件的基本信息、真实匹配的身份（`intnlFileId`）。切分器、chunk 仓库、缓存快照，全部是在 `initBackUp()` 执行期间经由**参数临时借入**的，`initBackUp()` 结束便不再与本文件有关。`File` 的构造器不接收任何 chunk 部件。
- **chunk 管理器是 chunk 仓库路径的唯一持有者**：`Repo` / `Version` / `File` 均不持有该路径，它落在该 repo 的 `ChunkManager` 内部。`Repo` 连构造参数都不再收它 —— 路径在管理器构造时便已归管理器。上层拿到的是**组件引用**或**窗口**而非路径 —— 拿到 `Path` 就等于拿到绕过组件直接操作文件的能力；拿到组件引用则只能用它提供的方法。
- **只读加载已被取消**：`VersionEngine.loadReadOnlyVersion` 与 `Version.markReadOnly` 均已移除，`VersionState` 只剩 `UNINITIALIZED` / `INITIALIZED`。一个版本完成备份后其元信息不再变化，还原只是读取它，无需另一个状态来"防止误写"。
- **`initBackUp(window)` 一个参数**：目标根路径随版本一同落库（`Version.targetPath`），版本自己持有；窗口由 `Repo` 开出后传入 —— 因为 `Repo` 是唯一有权驱动缓存刷新的一方，而"何时开窗"（亦即何时定格快照）是备份编排的时机问题。原话："version.initBackUp() 这个接口 应该 传入 chunkFileSys 和 缓存快照" —— 现由**窗口**同时携带二者。
- **缓存快照是不可变的**：投票是并发发生的。若各 `File` 直接读一份可变的缓存，一个文件刚登记的身份会影响另一个文件的投票，投票结果将随线程调度而变。快照在备份开始前一次性取得，备份期间不再变化，故并发只读天然安全。
- **创建 / 加载 / 卸载是三件分开的事**：`generateVersion(repoId)` 只在数据库中建记录并预分配 versionId，**不加载**，返回 versionId；`loadVersion(repoId, versionId)` 显式加载并返回 Version 引用；`unLoadVersion(repoId)` **把内存中 Version 的变更持久化到数据库**后销毁持有。
  - **未初始化的版本不能被还原** —— 它没有文件夹结构、没有文件、没有 chunk 顺序表。
  - 备份流程：`generateVersion` → `loadVersion` → `openBackUpWindow` → `Version.initBackUp(window)` → `chunkManager.saveWindow(versionId)` → `unLoadVersion`；出错则 `chunkManager.closeWindow()`。
  - **数据库写入只发生在两处**：建记录，与卸载持久化。`initBackUp` 自身**不写数据库**。
- **切分与投票归 `File` 的静态方法**：`File.cutIntoChunks(...)` / `File.forEachChunk(...)` / `File.voteOutIntnlFileId(...)`。原独立的 `Chunker` 与 `IntnlFileIdVoter` 已并入 `File` 并删除。依据："切分和投票的机制可以做成File的静态函数方法"、"chunkRepository本质上只是管理缓存的刷新，维护chunk文件仓库，并且在软件Repo完成实例化的同时从数据库加载缓存到内存，并且在Version 备份，删除的时候 刷新缓存的组件，其职责紧密依附于其持有的数据，而不管 chunk的切分 和 投票"。
- **`ChunkManager` 只做九件事**：加载缓存、开窗、提交窗口、提供缓存快照、清除版本引用、判定并清理无头 chunk、新增/删除 chunk、读回 chunk、裁决并发写入。它不切分、不投票。
- **它是每个 repo 各有一个的**，故其接口里不出现 `repoId` —— repoId 在构造时注入 , 组件天然只服务于一个 Repo . 这与 `VersionEngine`（共用 , 接口带 repoId）恰成对照 .
- **扫描器归 `Version` 的静态方法**：`Version.scanTargetTree(Path targetRootPath, Long versionId, Long repoId)` 返回 `ScanResult(FolderStructure, List<File>)`。它是 static 的，因为结果只取决于"目标树长什么样"与"这批文件属于哪个版本"，与具体实例无关；它归 `Version` 而非独立组件，因为扫描的产物正是"一个版本的全貌"。
- **`Repository` 不负责创建 Version**：它是操作数据的抽象工具，不决定 Version 该由谁持有、处于什么状态。Version 的创建必须经由 `VersionEngine`；`Repository` 只提供"建记录 + 分配 id + 组装空壳 Version"这一项底层操作，由 `VersionEngine` 调用。
- **`File` 不自行删除与销毁**：它的生命周期完全与 `Version` 绑定，随 Version 的卸载或删除一并结束。它没有 `removeSelf()` 之类的接口。
- **投票阈值**：严格按原话 `count / chunkCount > 0.5`（大于，不是大于等于）。空文件（chunk 数为 0）走"新建身份"分支，内部身份取自身的 `fileId`。
- **命中即丢弃**：命中内存缓存的 chunk 说明它在之前的备份中已写入 chunk 仓库，无需重写；但其 chunkHash **仍须写入 chunkHashOrderList**，否则还原时无法复原该块。
- **fileId 的生成**：`FileIdGenerator` 依"当前秒级时间戳（高 32 位）+ 相对路径哈希（低 31 位）"编码成 Long。路径部分必须取相对路径而非仅文件名 —— 同一仓库内不同目录下可存在同名文件。进程内另有一层去重，确保 id 绝不重复（重复 id 会让两个不同文件共用身份，投票将误判它们是同一文件的演进）。
- **表2 的去重**：原话"let DB itself solve same data pblm" —— 插入用 `INSERT OR IGNORE`，唯一约束即复合主键 `(repo_id, chunk_hash, version_id)` 与 `(repo_id, chunk_hash, intnl_file_id)`。
- **step 10 的方向**：RAM 缓存是**表2**的内存镜像，表2 是权威。原话 "make cacheInRAM's chunkHash - intnlFileId same as cacheInDB's" 字面上是"两者相同"，实现上以表2 为准全量对齐。

### 6.3 备份产物

**权威副本在 DB**（`Repository.saveVersion` 写入）：versionId、repoId、generateTime、repoType、目录树、文件版本信息列表（relativePath + meta data + chunkHashes + sfcFileId + intnlFileId）。

**派生的可读清单**（文件系统）：`备份库/<repoId>/<versionId>/version.json` —— 同一份内容的人类可读形式，仅供查看与诊断。

> **还原只读 DB，不读 version.json**。两者若不一致，以 DB 为准。这避免了"两套权威源"导致还原出错。

---

## 7. 还原流程（G2）

### 7.1 调用链

```
Repo.restoreVersionTo(versionId, targetPath)
    ├─ 1. LazyLoadVersion(versionId)      → 从 DB 加载 Version（含目录树 + 文件信息）
    ├─ 2. 按 repoType 决定输出根：
    │       DIRECTORY → targetPath/<原目录名>/   （PRD R5 / UC-15）
    │       FILE      → targetPath/<原文件名>
    ├─ 3. version.restoreTo(实际输出根, chunkManager)
    │       ├─ 3a. 重建目录结构与目录 meta data（reStoreFolderStruction）
    │       ├─ 3b. 逐文件 reBuildFile：按 chunkHashes 向 ChunkManager 取 chunk → 依序拼接 → 写文件
    │       │       └─ 文件相对路径取自 File.getRelativePath（原话："so can we put the file in the right place"）
    │       └─ 3c. 冲突处理：**本单元只做 REPLACE**（PRD R7 的 SKIP / RENAME 记入待办）
    └─ 4. unLoadVersion()                  → 卸载销毁 Version 实例
```

### 7.2 关键细节

- **还原只读 chunk 仓库**，不修改任何 chunk，不修改目标路径（PRD R6："不覆盖、不合并、不回写守护目标路径"）。
- **step 1 与 step 4 的配对**：用户原话强调"在每个Repo内每个操作加载了Version后 , 在操作结束时 , 一定要对Version进行卸载"。用 try/finally 保证异常路径下也卸载。
- **step 3a 的目录 meta data**：还原时设置目录的 `lastModifiedTime`。
- **符号链接**：备份时跳过，还原后不存在（PRD 与原话均未规定，本单元按"跳过"处理）。
- **step 3c 的冲突判断**：目录型 repo 的"同名"判断以相对路径为准；本单元固定 REPLACE，SKIP / RENAME 记入待办。
- **原目录名**：从 `Repo.targetPath` 的文件名取。
- **还原所需的 chunk 文件系统组件由 `Repo` 传入**：`Version` 不持有 chunk 仓库路径，因此自己造不出该组件，只能由持有者 `Repo` 交来。

---

## 8. 待确认事项

| # | 事项 | 影响 |
|---|---|---|
| A | PRD 全文无 chunk / 去重表述，与用户原始需求笔记的 chunk 存储模型无口径。是否需要在 PRD 补充一条"存储层采用内容寻址分块去重"？ | 文档一致性，不影响实现 |
| C | 用户原始需求笔记的 `repoName` / `repoLables` 与 PRD R25 的"描述（唯一文字标识，上限 200 UTF-8 字符）"命名与含义不一致。`Repo` 是否需要一个描述字段？ | 影响 Repo 的持有数据 |
| D | PRD UC-16 要求"查看各 Repo 及各 version 版本的占用"。chunk 模型下，version 的物理占用（独占 chunk 字节）与逻辑占用（全部引用字节）不等价，取哪个？ | 影响后续查询单元，不影响本单元 |
| F | `RepoStatusChange` 枚举目前是空的。本次是否补齐三态（`UNCHANGED` / `BECAME_ABNORMAL` / `RECOVERED_NORMAL`）？`maintainSelfStatus` 本单元不实现，但枚举可先补。 | 影响是否动 `Enum/RepoStatusChange.java` |
| I | `chunkManager` 包内是否还需要一个 public 门面类？本轮采取的是"`ChunkManager` 是 `Repo` 直接接触的唯一入口，备份期间各 `File` 接触的是 `ChunkBackUpWindow`，内部件全部 package-private"的做法。 | 影响 §10 文件落点 |

---

## 9. 实现前置的必修项

以下两项**不是本设计引入的**，是当前代码库已存在的破损，必须先修才能编译与测试：

1. **`RepoManageEngine.java:85`** —— `public unLoadAllRepo()` 缺返回类型，应为 `public void unLoadAllRepo()`。
2. **`application.properties` 无 datasource 配置** —— `spring-boot-starter-jdbc` 自动装配失败，导致 `LslaNoeApplicationTests.contextLoads` 报错。需要配置 SQLite datasource 并提供 `DataSource` bean（Spring Boot 4.2 无内置 SQLite 自动配置）。

---

## 10. 组件清单与文件落点

```
src/main/java/com/lsla/lslanoe/
├── Domain/
│   ├── Repo/
│   │   ├── Repo.java                    （持有数据 + 实现 backUp / restoreVersionTo / removeVersion）
│   │   ├── VersionEngine.java           （Version 生命周期管理，全 repo 共用）
│   │   ├── BackupPathUnreachableException.java
│   │   ├── Enum/
│   │   │   ├── RepoStatusChange.java    （路径可达状态的三态）
│   │   │   └── VersionState.java        （UNINITIALIZED / INITIALIZED）
│   │   ├── version/                     （Version 的子组件）
│   │   │   ├── Version.java             （initBackUp / restoreTo / scanTargetTree）
│   │   │   ├── File.java                （单个文件的投影 + 备份执行单元；切分与投票为静态方法）
│   │   │   ├── FolderStructure.java     （文件夹结构树投影）
│   │   │   ├── ChunkBoundaryDetector.java（public 契约，滚动哈希算法可替换）
│   │   │   ├── VoteCounter.java         （package-private：计票）
│   │   │   └── FileIdGenerator.java     （package-private：时间+路径编码的文件身份）
│   │   └── chunkManager/                （chunk 机制管理层）
│   │       ├── ChunkManager.java        （★ 每个 repo 各有一个：引用关系侧 + 文件系统侧
│   │       │                              路径与两张引用表的唯一持有处；绝对掌控权）
│   │       ├── ChunkBackUpWindow.java   （★ 一次备份发出去的暂存区：并发去重 + 身份快照）
│   │       ├── ChunkWindowBusyException.java（★ "备份正在占用缓存"：悲观拒绝锁的拒绝面）
│   │       ├── ChunkCacheSnapshot.java  （record：缓存的不可变快照）
│   │       ├── ChunkCacheInDB.java      （两张引用表的实际读写）
│   │       ├── ChunkNaming.java         （chunk 文件命名约定）
│   │       └── FileRef.java             （chunk 引用关系的传递对象）
│   ├── Persistence/
│   │   └── Repository.java              （持久化抽象层，接口）
│   ├── RepoManageEngine/
│   │   └── RepoManageEngine.java        （编排层，只管 Repo 生命周期）
│   └── RepoQueryEngine/
│       └── RepoQueryEngine.java         （查询层）
└── Infrastructure/
    └── SqliteDataSourceConfig.java      （DataSource bean）
```

**包归属说明**：
- 包结构按组件层级组织：`Repo` 在 `Domain.Repo`，`Version` 及其子组件在 `Domain.Repo.version`，Repo 的 chunk 机制子组件在 `Domain.Repo.chunkManager`。
- `Version.restoreTo` 与 `initBackUp` 为 public —— 因为备份与还原由 `Repo` 直接调用 `Version` 完成，而非经由 `VersionEngine` 转发；隔离改由 `VersionEngine` 的 repoId 参数保证。
- **`chunkManager` 包内组件的 public 面压到最小**：`ChunkManager` 是 `Repo` 直接接触的唯一入口，内部件（`ChunkCacheInDB` / `ChunkNaming`）不越界；备份期间各 `File` 接触的是 `ChunkBackUpWindow`。
- **`ChunkManager` 是每个 repo 各有一个的**（与 `VersionEngine` 恰成对照）：repoId 在构造时注入，组件天然只服务于一个 Repo，接口里不出现 repoId。chunk 仓库路径亦在它构造时注入 —— `Repo` 连转交都不做。

---

## 11. 验证方式

- **单元级**：以临时目录 + 内存 SQLite 建 `Repo`，走完 `generateVersion → backUp → saveVersion → restoreVersionTo`，断言还原结果与目标路径逐字节一致。
- **去重级**：对同一目录连续备份两次（内容不变），断言 chunk 数量不翻倍、第二次无新 chunk 写入。
- **跨版本级**：修改目标路径后再次备份，断言未修改文件复用旧 chunk、修改文件产生新 chunk。
- **隔离级**：两个不同 Repo 备份相同内容，断言各自 chunk 仓库独立（**不**跨 repo 去重，验证 §3.1 约束 ①）。
- **边界级**：空目录、单空文件、小于最小块尺寸的文件、大于最小块尺寸的文件、恰好命中块边界容量的文件、**在文件开头插入少量字节后其余块仍能命中既有 chunk**（CDC 去重有效性的核心验证）、符号链接（应被跳过，不入清单）、不可读文件。
- **还原冲突级**：目标位置已有同名内容时，REPLACE 的结果。
- **lazyLoad 级**：未加载的 Version 直接调 `restoreTo` 应失败；加载后还原结果正确。
- **双表级**：备份后表1 有本 version 的全部 chunk 引用、表2 有对应的身份引用；删除 version 后，表1 中该 version 的行消失，凡因此失去全部引用的 chunk，其表2 行也被级联删除，而被其他 version 共享的 chunk 其表2 行保留。
- **repoId 隔离级**：两个 repo 写入同名 chunkHash，断言表1 / 表2 中两者的行互不干扰（复合主键含 repo_id）。
