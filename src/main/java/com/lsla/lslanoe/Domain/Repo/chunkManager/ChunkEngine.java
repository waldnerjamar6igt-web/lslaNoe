package com.lsla.lslanoe.Domain.Repo.chunkManager;

import javax.sql.DataSource;
import java.io.IOException;
import java.nio.file.Path;
import java.sql.SQLException;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/* 组件释意 :
    chunk 引擎 .
    它是**全体 Repo 共用的一个组件** , 不是每个 Repo 各持一份 .
    原话 : "其不是作为一个 单例的 , 他不是每个Repo都对应一个 , 其是 多个 repo共享的 组件" .
    **它把 chunk 机制的两侧合为一处** :
        一 , **引用关系侧** : chunk 版本引用关系 ( chunkHash - versionId )
            与 chunk 文件引用关系 ( chunkHash - intnlFileId ) 的内存镜像 ,
            以及这两张表的实际读写 ;
        二 , **文件系统侧** : 各 Repo 的 chunk 仓库路径 , chunk 文件的增删 ,
            以及一份"无畏并发同时新增写"的安全缓存 .
    合为一处之后 , "某块 chunk 是否需要写入" 与 "某块 chunk 是否已经存在" ,
    这两个原本分属两个组件的判据 , 在同一处得到解答 .
    原话 : "直接将 chunkCacheInRAM 和 chunkFileSys 合并成一个 组件 ,
            其原来职责 , 持有数据 , 和 提供的接口一并合并" .

    **共用的前提是严格隔离** :
    本组件的每一个接口都要求调用方显式给出 repoId ,
    本组件据此确保每个 Repo 只能看见 , 只能改动**属于自己的** chunk 世界 ,
    使 Repo 之间互不知晓对方 chunk 仓库的存在 .
    原话 : "每个Repo只能和管理维护 自身的 chunk仓库 , 无法察觉其他repo的chunk仓库 ,
            所以在设计数据库的时 , 应当把 repoId作为 主键" .
    隔离由两处共同保证 :
    一 , **数据库层** : 两张引用表以含 repo_id 的复合主键分区 , 查询天然限定在本 repo 的作用域内 ;
    二 , **内存层** : 本组件持有的是"每个 repo 至多一个分区" ,
        而非"全局至多一份状态" . 不同 repo 的分区各自独立 ,
        一个 repo 的备份与清理不会牵动另一个 repo .
    这与 `VersionEngine` 的隔离方式完全一致 —— 二者都是全 repo 共用 ,
    都以 repoId 为第一参数 , 都把各自的 per-Repo 状态按 repoId 分槽存放 .

    **它持有各 repo 的 chunk 仓库路径 , 且是这些路径的唯一持有者** :
    原先路径曾被三方 ( Repo / Version / chunk 仓库组件 ) 各自持有 ,
    于是"谁有权改它"成了一个问题 ;
    现由本组件独占 , 路径不再是数据 , 而只是本组件的内部 .
    原话 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" ;
           "chunkFileSys 持有的就是 chunk文件仓库的 增删 权限" .

    **它维护的并发缓存是"chunk 文件已存在"的判据 , 也是并发去重的裁决点** :
    原话 : "并且去重也得依靠这个组件" ;
           "多个file并发执行的情况下 , 判断该chunk是不是新增的 , 其实需要一个快速的支持多线程写安全的缓存 ,
            其刷新速度必须足够快 , 几乎就像是哈希表一样 ,
            判断chunk是否要新增不能靠等version备份完成后才刷新的 chunkHash 缓存 ,
            必须得在version并发file备份的时候就开始维护一个chunkHash 支持多线程查写安全的哈希无序集" ;
           "无畏并发同时新增写" .
    这块缓存必须**高并发新增写安全** , 因为备份期间多个 File 并发切分 ,
    彼此要就同一个问题达成一致 —— "我刚切出来的这一块 , 文件是不是已经在仓库里了 ?" .
    若这个判断没有原子性 , 则同一份内容会被并发写盘多次 ,
    且谁先谁后完全取决于线程调度 .

    **为什么它不能只靠"文件已存在则跳过"兜底** :
    那等于用磁盘状态代替判断本身 , 既慢又不确定 ;
    且"检查是否存在"与"写入"之间存在窗口 , 两个线程可同时通过检查 .
    故必须有一份内存中的原子集合来裁决 .

    **它与缓存的关系** :
    它的引用关系侧就是一份"内存缓存" , 是两张引用表的镜像 ;
    但它**不是**那个用来投票的内存缓存 —— 投票依据的是 `ChunkCacheSnapshot` ,
    那是它在某一时刻的不可变拷贝 .
    原话 : "chunkCacheInRAM 持有的是 缓存 , 包括 chunk版本引用关系 chunkHash - versionId
            和 chunk与文件引用关系chunkHash-intnlFileId" ;
           "其更新缓存的接口 只应该被 repo调用 ,
            其应该设计一个接口 , 这个接口的返回值是返回当前时刻的缓存快照 ,
            这个快照是record , file,initBackUp的 真实身份识别投票 需要 用到 这个 缓存快照" .
*/
/* 持有的数据 :
    一 , 数据库连接来源 . 缓存的同步需要它 .
    二 , **各 repo 的 chunk 分区** . 即 repoId -> 该 repo 的 chunk 世界 .
        每个分区含 : 该 repo 的 chunk 仓库路径 , 两张引用表的内存镜像 ,
        以及"chunk 文件已存在"的并发缓存 .
        这是本组件的全部 per-Repo 状态 , 一律按 repoId 分槽存放 .
    三 , **各 repo 的 chunk 仓库路径** . 即 备份库/<repoId>/chunks/ .
        **本组件是这些路径的唯一所有者** , 上层均不持有 .
*/
/* 拥有的状态 :
    一 , 各分区的四张索引内容 . 它们是两张引用表的内存副本 , 表才是权威 .
    二 , 各分区的已存在 chunk 哈希集合内容 . 随备份与清理不断增减 .
    三 , **本组件不持有任何"本次备份会话"性质的状态** :
        "某块 chunk 是否已经写盘"这类判断由各分区内的并发缓存承担 ;
        分区的引用关系侧在一次备份进行期间保持不变 , 备份结束后才被整体刷新 .
*/
/* 职责和边界 :
    1. 在 Repo 实例化的同时把本 Repo 的缓存从数据库读进内存 .
    2. 在版本备份完成后 , 把本次备份产生的新 chunk 与身份写入两张引用表 , 并刷新内存缓存 .
    3. 在版本删除后 , 清除该版本所占的引用 , 并交出因此失去全部版本引用的 chunk .
    4. 扫描并清除无头 chunk : 既清引用关系 , 也删磁盘上的 chunk 文件 .
    5. 提供当前时刻的缓存快照 , 供备份过程中的身份识别投票使用 .
    6. 新增 chunk : 把切出的块写入指定 repo 的 chunk 仓库 .
    7. 删除 chunk : 删除指定 repo 的 chunk 仓库中指定的 chunk 文件 .
    8. 裁决并发写入 : 原子地判定"这块 chunk 是否已经存在 , 该不该由我写盘" .
    9. 读回 chunk 内容 , 供还原使用 .
    边界 :
    1. **不做 chunk 的切分 , 不做身份投票** . 二者是 File 自身的静态机制 .
    2. **不认识 Version , 不认识 File , 不认识身份** .
       它只接受"一批文件用到了哪些 chunk , 各自归属哪个身份"这样的数据 , 由调用方转交 .
    3. **不分配 id** .
    4. **备份进行期间 , 其引用关系侧内容必须保持不变** :
       一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
       写入只发生在全部文件备份结束之后 .
    5. **更新缓存的接口只由 Repo 调用** :
       原话 : "其更新缓存的接口 只应该被 repo调用" .
       理由 : 缓存的改写必须与数据库的改写严格同步 , 二者若分属不同调用者 ,
       就会出现"库已改而缓存未改"或反之的窗口 ;
       而备份与删除这两个触发时机 , 本就只由 Repo 掌握 .
    6. **本组件是 chunk 文件的唯一写入口** :
       新增与删除 chunk 文件一律经由本组件 ,
       上层 ( Repo / Version / File ) 一律不直接接触 chunk 文件 .
    7. **本组件是全 repo 共用的 , 但它绝不允许跨 repo 串味** :
       每个接口都以 repoId 为第一参数 , 一切动作都落在该 repo 的分区内 .
*/
public final class ChunkEngine {

    /* 数据库连接来源 . 缓存的同步经由它 . */
    private final DataSource dataSource;

    /* 各 repo 的 chunk 分区 . 以 repoId 为键 , 实现跨 repo 的隔离 .
       与 VersionEngine 的分槽做法一致 : 共用组件 , 各自状态 . */
    private final Map<Long, RepoChunkContext> contexts = new ConcurrentHashMap<>();

    /* 职责实现 :
        构造一个 chunk 引擎 .
    */
    /* 接口释意 :
        输入数据库连接来源 .
    */
    /* 接口职责 :
        把本组件与持久化层绑定 . 本组件**不持有任何 repo 专属的状态** ,
        它的全部状态都以 repoId 为键分区存放 , 故可由全体 Repo 共用 .
        与 VersionEngine 的构造完全同理 .
    */
    public ChunkEngine(DataSource dataSource) {
        this.dataSource = java.util.Objects.requireNonNull(dataSource, "dataSource");
    }

    /* 职责实现 :
        取得某个 repo 的 chunk 分区 , 必要时新建 .
    */
    /* 接口释意 :
        输入 repoId , 以及该 repo 的 chunk 仓库根路径 .
    */
    /* 接口职责 :
        各 repo 的分区彼此独立 : 一个 repo 的分区被创建或修改 , 都不影响其他 repo .
        分区在**首次需要时**创建 , 故本组件不必预先知道有哪些 repo ;
        但 chunk 仓库路径须由调用方给出 —— 那条路径归本组件独占 ,
        调用方无从自行推算 .
    */
    private RepoChunkContext contextOf(Long repoId, Path chunkRepoPath) {
        return contexts.computeIfAbsent(repoId, id -> new RepoChunkContext(id, chunkRepoPath, dataSource));
    }

    /* 职责实现 :
        取得某个 repo 已存在的 chunk 分区 , 不创建 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供那些假定分区已存在的接口使用 ;
        分区不存在时说明该 repo 从未在本引擎中登记过 , 视为空分区 .
    */
    private RepoChunkContext existingContextOf(Long repoId) {
        RepoChunkContext context = contexts.get(repoId);
        if (context == null) {
            throw new IllegalStateException("该 repo 的 chunk 分区尚未建立: " + repoId);
        }
        return context;
    }

    /* 职责实现 :
        登记某个 repo 的 chunk 分区 , 并指定其 chunk 仓库路径 .
    */
    /* 接口释意 :
        输入 repoId 与该 repo 的 chunk 仓库根路径 .
    */
    /* 接口职责 :
        **在软件 Repo 完成实例化的同时执行** :
        本引擎自建立起便知道每个 repo 的 chunk 仓库在哪 ,
        它的各分区自建立起便知道"哪些 chunk 已经存在" ,
        此后各 File 判断某块是否新出现时 , 无须每次都去磁盘上确认 .
        这也保证各分区的并发缓存与磁盘上的实际内容一致 ,
        否则首次备份中 , 一个已存在的 chunk 会被误判为新出现而被重写 .
        幂等 : 重复登记只是重新对齐 , 不产生额外影响 .
    */
    public void registerRepo(Long repoId, Path chunkRepoPath) {
        throw new UnsupportedOperationException("chunk 分区登记实现待补");
    }

    /* 职责实现 :
        从数据库加载某个 repo 的 chunk 缓存到内存 .
    */
    /* 接口释意 :
        输入所属 repoId .
    */
    /* 接口职责 :
        **在软件 Repo 完成实例化的同时执行** :
        Repo 一旦被造出来 , 它就应当立刻拥有本 Repo 的全部 chunk 身份 ,
        否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
        本接口读出两张引用表的全量内容 , 以表为准重建内存镜像 ,
        使内存镜像与表严格一致 .
        原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" ;
               "cacheInRAM.update() : make cacheInRAM's chunkHash - intnlFileId same as cacheInDB's" .
        幂等 : 重复执行只是重新对齐 , 不产生额外影响 .
        失败场景 : 数据库不可达 , 抛出 SQLException .
    */
    public void loadCacheFromDB(Long repoId) throws SQLException {
        throw new UnsupportedOperationException("缓存加载实现待补");
    }

    /* 职责实现 :
        取得某个 repo 当前时刻的缓存快照 .
    */
    /* 接口释意 :
        输入所属 repoId , 输出该 repo 当前时刻的缓存快照 .
    */
    /* 接口职责 :
        快照是**不可变**的 , 它是该 repo 此刻内容的一份拷贝 ,
        取走之后本引擎如何变化都不影响它 .
        备份流程依此展开 :
        一 , Repo 先取一次快照 , 得到"上一次备份结束时的身份分布" ;
        二 , 快照向下传入 Version.initBackUp , 再传入各 File.initBackUp ,
            作为身份识别投票的依据 ;
        三 , 全部文件备份结束后 , Repo 才把汇总结果交给本引擎刷新缓存 .
        原话 : "其应该设计一个接口 , 这个接口的返回值是返回当前时刻的缓存快照 ,
                这个快照是record , file,initBackUp的 真实身份识别投票 需要 用到 这个 缓存快照" ;
               "也就是说 version.initBackUp() 这个接口 应该 传入 chunkFileSys 和 缓存快照" .
        **快照必须在备份开始前取得** : 它反映的是上一次备份留下的身份 ,
        若在备份中途取得 , 刚登记的身份会影响后续文件的投票 ,
        投票结果将随线程调度而变 .
        **隔离** : 取到的是该 repo 自己的快照 , 绝不含其他 repo 的身份 .
    */
    public ChunkCacheSnapshot snapshot(Long repoId) {
        throw new UnsupportedOperationException("缓存快照实现待补");
    }

    /* 职责实现 :
        更新某个 repo 的缓存 , 并与数据库同步 . 接受 Version 备份传出来的那些数据 .
    */
    /* 接口释意 :
        输入所属 repoId , 本次备份涉及的全部文件 , 以及本版本的 id .
    */
    /* 接口职责 :
        这是**唯一**有权改写 chunk 缓存的入口 , 备份完成后由 Repo 调用 ,
        把 Version 与各 File 在备份过程中积累的结果落库 .
        原话 : "chunkRepository还应该提供 .backUpCacheFresh() , 这个接口 负责 接受接受 Version备份传出来的那些数据 ,
                更新缓存 , 其不只是要更新内存中的缓存 , 还必须要进行数据库同步" .
        其动作有三 :
        一 , **登记身份** : 把各 File 用到的 chunk 与它们最终得出的内部身份写入表2 ;
        二 , **登记版本引用** : 把这些 chunk 与本版本的引用登记进表1 ,
            表1 是 chunk 存活的唯一权威来源 ;
        三 , **对齐内存缓存** : 使内存镜像与两张表严格一致 ,
            使下一版本的投票有所依据 .
        该动作必须在**全部文件的备份都结束之后**才可进行 :
        若在某个 File 的备份过程中就改写缓存 , 则一个文件刚登记的身份
        会立刻影响另一个文件的投票 , 投票结果将随线程调度而变 .
        **表2 的写入权限只属于本组件** : 各 File 在备份期间只读缓存快照 ,
        不写任何引用关系 ; 它们写盘只写 chunk 文件本身 .
    */
    public void backUpCacheFresh(Long repoId, List<FileRef> fileResults, Long versionId)
            throws SQLException {
        throw new UnsupportedOperationException("缓存更新实现待补");
    }

    /* 职责实现 :
        维护 chunk 与版本之间的引用关系 , 清除命中给定 versionId 的那些行 .
    */
    /* 接口释意 :
        输入所属 repoId , 以及要删除的 versionId .
    */
    /* 接口职责 :
        删除表1 中命中该 versionId 的全部行 .
        原话 : "version被通过 versionEngine删除的时候 , 也应该传出 参数 versionId ,
                参数被传入 .removeCacheFresh() 里面 , 这个接口就 进行 维护 chunkHash - versionId ,
                也就是清除有对应的versionId的那些列" .
        本接口只管表1 的删除 , **不清理表2 , 也不删 chunk 文件** :
        哪些 chunk 因此失去了全部版本引用 , 是"表1 中该哈希已无任何行"这一事实 ,
        判断与清理交由 cleanHeadlessChunk 统一执行 .
        如此分工 , 是因为"删掉一个版本"与"扫出无头 chunk"是两件事 :
        前者由版本删除动作触发 , 后者是一次全库扫描 ,
        后者可以顺带清理此前任何原因造成的无头 chunk .
    */
    public void removeCacheFresh(Long repoId, Long versionId) throws SQLException {
        throw new UnsupportedOperationException("版本引用清理实现待补");
    }

    /* 职责实现 :
        扫描并清除某个 repo 的无头 chunk .
    */
    /* 接口释意 :
        输入所属 repoId .
    */
    /* 接口职责 :
        扫描表2 中的全部 chunk 哈希 , 凡在表1 中已不存在的 , 即为**无头 chunk** ,
        其在表2 中的行与磁盘上的 chunk 文件都应被清除 .
        原话 : "其接口应该有 .cleanHeadlessChunk(); 不需要传入参数 , 也不返回参数 ,
                其职责就是 扫描 所有的 chunkHash - intnlFileId 中的 那些chunkHash
                在chunkHash - version 中已经不存在的那批 , 直接在chunkHash-intnlFileId中全部清除掉 ,
                并且删除 chunk文件仓库中对应的chunk 文件" .
        判据是"表1 中没有该哈希" : 表1 是 chunk 存活的唯一权威来源 ,
        表2 中出现而表1 中没有的 , 说明已无任何版本需要它 .
        清除动作包含两项 : 删除表2 中该哈希的行 , 删除 chunk 仓库中对应的文件 .
        该动作应在删除版本之后执行 , 使刚被删除的版本所释放的 chunk 得到清理 .
        **合并之后 , 这两件事在本组件内一并完成** :
        引用关系与物理文件同属本组件的职责 , 故无须再与另一个组件分工 .
        **隔离** : 扫描与清理都限定在该 repo 的分区内 , 不牵动其他 repo .
    */
    public void cleanHeadlessChunk(Long repoId) throws SQLException, IOException {
        throw new UnsupportedOperationException("无头 chunk 清理实现待补");
    }

    /* 职责实现 :
        取得某个 repo 存活 chunk 的全集 .
    */
    /* 接口释意 :
        输入所属 repoId , 输出该 repo 全部仍被版本引用的 chunk 哈希集合 .
    */
    /* 接口职责 :
        以表1 去重得出 . 作为物理清理的存活基准 ,
        供 cleanHeadlessChunk 内部执行差集删除 .
    */
    public Set<String> listLiveChunkHashes(Long repoId) throws SQLException {
        throw new UnsupportedOperationException("存活集合查询实现待补");
    }

    /* 职责实现 :
        取得某个 repo 全部已知 chunk 哈希的集合 .
    */
    /* 接口释意 :
        输入所属 repoId , 输出该 repo 全部已被登记过的 chunk 哈希集合 .
    */
    /* 接口职责 :
        供 Repo 在实例化时把 chunk 仓库中已有的 chunk 装载进本引擎的并发缓存 ,
        使各分区自建立起便知道"哪些 chunk 已经存在" , 无须每次都去磁盘上确认 .
        它比 listLiveChunkHashes 更宽 : 后者只取仍被版本引用的 ,
        而本方法取的是全部已知者 .
    */
    public Set<String> listAllChunkHashes(Long repoId) throws SQLException {
        throw new UnsupportedOperationException("全量 chunk 哈希查询实现待补");
    }

    /* 职责实现 :
        取得某个 chunk 在某个 repo 内的全部内部文件身份 .
    */
    /* 接口释意 :
        输入所属 repoId 与 chunk 哈希 , 输出引用它的内部文件身份集合 .
    */
    /* 接口职责 :
        供内存镜像与投票环节对照 , 保证内存与表2 一致 .
    */
    public Set<Long> listIntnlFileIds(Long repoId, String chunkHash) throws SQLException {
        throw new UnsupportedOperationException("身份查询实现待补");
    }

    /* 职责实现 :
        原子地认领一个"尚不在某个 repo 仓库中的 chunk" .
    */
    /* 接口释意 :
        输入所属 repoId 与 chunk 哈希 , 输出本次是否由本调用方认领 .
    */
    /* 接口职责 :
        并发切分时 , 多个文件可能同时遇到同一个此前不存在的 chunk .
        本方法以原子方式判定该 chunk 是否已被认领 :
        未被认领则认领并返回 true , 由调用方负责把字节写入 chunk 仓库 ;
        已被认领则返回 false , 调用方应丢弃该块字节 , 视作去重 .
        **本方法是整个去重机制的唯一裁决点** :
        多个 File 并发切出同一块内容时 , 只有认领到它的那一个负责写盘 ,
        其余的直接丢弃 , 且结果与线程调度无关 .
        原话 : "并且去重也得依靠这个组件" .
        **调用方在调用本方法之前 , 应当先确认该 chunk 确实尚未存在** :
        已经存在的 chunk 属于仓库中的既有内容 , 直接复用 , 无须认领 , 也不该走写入路径 .
        判据由 isHit 给出 .
        **隔离** : 认领凭据按 repoId 分区 , 一个 repo 的认领不影响另一个 repo .
    */
    public boolean claimNewChunk(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException("chunk 认领实现待补");
    }

    /* 职责实现 :
        查询某个 chunk 是否已存在于某个 repo 的仓库 .
    */
    /* 接口释意 :
        输入所属 repoId 与 chunk 哈希 , 输出是否已存在 .
    */
    /* 接口职责 :
        供各 File 判断"这一块是仓库中的既有内容 , 可直接复用 , 无须重写" .
        这是一次只读查询 , 不产生任何认领副作用 .
    */
    public boolean isHit(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException("chunk 存在查询实现待补");
    }

    /* 职责实现 :
        写出一个 chunk 到某个 repo 的 chunk 仓库 . 若该 chunk 已存在 , 则跳过 , 不重复写入 .
    */
    /* 接口释意 :
        输入所属 repoId , chunk 的哈希与内容 .
    */
    /* 接口职责 :
        承载跨版本共享的 chunk 存储 . 已存在即跳过 , 使得同一份内容在多次备份中只占一份磁盘空间 .
        **本方法只负责写盘 , 不负责裁决** :
        并发备份时 , 同一块 chunk 由谁负责写盘 , 由 claimNewChunk 决定 ;
        本方法的"已存在则跳过"只是幂等兜底 , 不是并发裁决 .
    */
    public void store(Long repoId, String chunkHash, byte[] content) throws IOException {
        throw new UnsupportedOperationException("chunk 写入实现待补");
    }

    /* 职责实现 :
        从某个 repo 的 chunk 仓库读回一个 chunk 的内容 .
    */
    /* 接口释意 :
        输入所属 repoId 与 chunk 的哈希 , 输出其内容 .
    */
    /* 接口职责 :
        为还原提供 chunk 字节 . 还原方据此把 chunk 依序拼回原文件 .
    */
    public byte[] read(Long repoId, String chunkHash) throws IOException {
        throw new UnsupportedOperationException("chunk 读取实现待补");
    }

    /* 职责实现 :
        清理某个 repo 的无引用 chunk .
    */
    /* 接口释意 :
        输入所属 repoId 与仍然存活的 chunkHash 集合 .
    */
    /* 接口职责 :
        删除该 repo 的 chunk 仓库中不在存活集合内的全部 chunk 文件 .
        幂等 : 重复执行不产生额外影响 .
        该 chunk 仓库中只存放 chunk , 目录内每一个文件都是一个以 chunkHash 命名的 chunk ,
        因此可直接以文件名与存活集合求差集 , 无须再按后缀甄别 .
        原话 : "chunkRepo.removeHeadlessChunk(chunkHashList) : check the chunkHash list .
                cause chunkRepo's each chunk named chunkHash.chunk . it's easy to find and search.
                which chunk in chunkRepo don't hit the chunkHashList get cleaned" .
    */
    public void removeHeadlessChunks(Long repoId, Set<String> liveChunkHashes) throws IOException {
        throw new UnsupportedOperationException("无引用 chunk 清理实现待补");
    }

    /* 职责实现 :
        删除某个 repo 的一个指定的 chunk 文件 .
    */
    /* 接口释意 :
        输入所属 repoId 与要删除的 chunk 的哈希 .
    */
    /* 接口职责 :
        删除该 repo 的 chunk 文件仓库中该哈希所对应的文件 .
        供无头 chunk 的清理使用 :
        一个 chunk 失去了全部版本引用 , 其磁盘上的文件应随之消失 .
        幂等 : 该文件本就不存在时 , 重复执行不产生额外影响 .
    */
    public void removeChunk(Long repoId, String chunkHash) throws IOException {
        throw new UnsupportedOperationException("chunk 文件删除实现待补");
    }

}
