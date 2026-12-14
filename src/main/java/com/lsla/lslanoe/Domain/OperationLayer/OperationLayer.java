package com.lsla.lslanoe.Domain.OperationLayer;

import com.lsla.lslanoe.Domain.RepoQueryEngine.RepoQueryEngine;
import com.lsla.lslanoe.Domain.RepoQueryEngine.VersionVO;
import com.lsla.lslanoe.Domain.VersionDiff.VersionDiff;
import com.lsla.lslanoe.Domain.VersionDiff.VersionDiffEngine;
import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.PathStatusChange;
import com.lsla.lslanoe.Domain.repository.Repo;
import com.lsla.lslanoe.Domain.repository.Version;
import com.lsla.lslanoe.Domain.repository.chunk.ChunkManager;

import java.nio.file.Path;
import java.sql.SQLException;
import java.util.Objects;

/* 组件释意 :
    **抽象操作层** .
    它只做三件事 , 且只做这三件 :
        一 , **取锁与还锁** ;
        二 , **编排动作序列** ;
        三 , **调用数据库抽象层** ( Mapper 与 ChunkManager ) .
    它不判定业务 , 不读写数据 , 不决定自己何时被调用 .

    **它为何存在** :
    在此之前 , "一份备份要按什么顺序做哪几步 , 期间独占谁" 这件事没有归属者 :
    业务对象 ( Repo / Version ) 只管自己的语义 ,
    数据库抽象层只管数据的进出 ,
    上层引擎只管何时触发 .
    三者之间的那句序列 , 落在任何一个身上都会把它压变形 :
        落在 Version 上 → 它就得认识 Mapper 与事务 , 破坏"version 不认识持久化"的边界 ;
        落在 Mapper 上 → 它就得懂业务 , 破坏"数据通道不做决策"的边界 ;
        落在引擎上 → 每个引擎都要各写一遍 , 序列立刻分叉 .
    故它单独成层 , 并成为**唯一**同时看得见锁、事务、两个抽象层与业务对象的地方 .

    **本类当前已实现七个用例** :
    生成 repo / 备份 / 还原 / 删版本 / 删 repo / 清无头 chunk / 维护路径状态 .
    **但门锁尚未接入** :
    七个流程现在都不取锁 , 也不划事务 ——
    故本类"取锁还锁"那一条职责目前只是纪律 , 不是事实 .
    何时接锁由后续决定 ( LockManager 仍是只有契约的空实现 ) .
*/
/* 影射的数据 :
    无 . 本层不持有任何业务数据 :
    Repo 的引用由 RepoManageEngine 给出 , Version 的实例经 Mapper 取用且用完即交还 .
*/
/* 拥有的状态 :
    无 ( 除三个协作者端口的引用外 , 本层不维护任何运行时业务状态 ) .
    它刻意**不缓存**任何 Repo 或 Version 实例 ——
    一旦缓存 , 它就变成了又一个"管别人生命周期"的组件 .
*/
/* 职责和边界 :
    1. **取锁还锁** ( **尚未接入** ) : 一次操作本应在整段序列期间独占其 repo ,
       取锁在前 , 还锁在 finally 里 , 且不早于事务提交 .
       目前的七个流程都不取锁 , 见类注释 .
    2. **编排** : 把"一次业务操作"拆成有序的几步 ,
       并决定哪几步在事务之内、哪几步在锁之内 .
    3. **调用抽象层** : 一切落库动作经 Mapper 与 ChunkManager ,
       本层自己不写一行 SQL , 也不碰 chunk 字节 .
    4. **划定事务边界** ( 部分接入 ) : 一次操作中必须同生共死的写入 ,
       本应同处一个事务 ; 目前只有 generateRepo 与 backUpRepo 用
       Mapper.withinTransaction 包了起来 , 其余删除类用例尚未包 .
       不包时中途失败会留下半截状态 , 故那些接口的"一致性"里都写明了这一点 .
    边界 :
    1. **不做业务判定** : 该不该备份 / 路径通不通 / 版本是否存在 ,
       归上层组件与业务对象 ; 本层只执行既定语义 .
    2. **不实现数据读写** : 见上 .
    3. **不决定触发时机** : 命令行、定时器、自动维护者各自触发 ,
       本层只提供"做一次"的入口 .
    4. **不外露 Repo 与 Version 的实例** : 入口只收 repoId 与必要参数 ,
       实例在本层内部取用与交还 .
    5. **不实现门锁本身** : 门锁是 LockManager 的实现 ,
       本层只负责按纪律调用它 .
*/
/* 一致性 :
    一 , **本层是"锁"与"事务"这两道闸门的交汇处 , 且次序固定** :
        取锁 → 开事务 → 编排 → 提交 → 还锁 .
        一 , **锁必须先于事务** :
            若先开事务再取锁 , 两个操作会同时持有写事务并互相等待 ,
            在 SQLite 这类"写者串行"的库上就是死锁 .
        二 , **还锁不得早于提交** :
            提交之前还锁 , 后来者会读到尚未落盘的数据 .
        三 , **取锁还锁在 try-finally 之内** :
            中途抛异常 ( 路径不可达、磁盘满、chunk 读不出 ) 时 ,
            事务回滚 , 锁必须照还 , 否则该 repo 会被永久卡住 .
    二 , **它把"多个来源撞在一起"这件事收成一处** ( **设计如此 , 尚未接入** ) :
        备份 ( 用户触发 / 自动备份 ) , 还原 , 删版本 , 清无头 chunk ,
        都是同一个 repo 上的操作 ; 它们之间的互斥应由本层的锁统一裁决 .
        原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
                不需要chunkBackUpWindow来保证 一致性" .
    三 , **它不消除竞写 , 只把它们排成序** :
        锁只管"同时" , 事务只管"全成或全不成" ;
        跨进程的写入次序仍要靠数据库层面的乐观锁 —— 这一层同样尚未落地 .
    四 , **本阶段的实际状态** :
        七个流程都不取锁 , 事务只包了两处 .
        故各用例的"一致性"里 , 凡涉及竞写的都写着"本阶段不处理" ,
        那是当前事实 , 不是笔误 .
    五 , **本层自身不加自己的锁** :
        它不持有共享状态 , 故没有本层内部需要互斥的东西 ;
        唯一的锁是 LockManager 给出的、以 repo 为粒度的门锁 .
*/
public class OperationLayer {

    /* 持久化抽象层 : repo 行与 version 行的读写 , 以及事务边界 . */
    private final Mapper mapper;

    /* chunk 内容本身的读写端口 : 写一块 , 读一块 .
       它只管内容 , 不管引用表 , 也不管无头判定 ——
       两张引用表与 chunk 行的增删归 Mapper ;
       "哪些 chunk 成了无头"由 Repo 判定 , 由 Mapper 剔除 . */
    private final ChunkManager chunkManager;

    /* 门锁 : 以 repo 为粒度的独占权 , 取锁与还锁归本层按纪律调用 . */
    private final LockManager lockManager;

    /* 查询侧端口 : 只读 , 把版本装成可供对比的快照 .
       **用例八 只经它取数** : 本层不自己去拼 FileVO / FolderNodeVO ,
       那是"查询怎么呈现"的事 , 归 RepoQueryEngine . */
    private final RepoQueryEngine queryEngine;

    /* 职责实现 :
        装配一个操作层 , 指定它的三个协作者 .
    */
    /* 接口释意 :
        输入持久化抽象层 , chunk 内容端口 , 门锁 , 以及查询侧端口 .
    */
    /* 接口职责 :
        把"本层的一切落库动作都经由 Mapper 与 ChunkManager" ,
        "一切互斥都经由 LockManager" ,
        以及"对比所需的版本快照一律向 RepoQueryEngine 索取"这三条约束固定下来 .
        **本层不自行创建这四个协作者** , 它们的生命周期在装配时即已确定 .
        **装配不做任何 IO** : 构造器只记下引用 .
    */
    /* 一致性 :
        竞写 : 无 . 本方法只做一次引用装配 .
        原子性 : 不涉及 .
    */
    /* 注 : 第四个参数是 2026-12 为用例八补上的 ;
       此前只有三个 , 因为"装载成 VO"这件事当时还没有归属者 . */
    public OperationLayer(Mapper mapper, ChunkManager chunkManager, LockManager lockManager,
            RepoQueryEngine queryEngine) {
        this.mapper = mapper;
        this.chunkManager = chunkManager;
        this.lockManager = lockManager;
        this.queryEngine = queryEngine;
    }

    /* 职责实现 :
        **用例一 : 创建一个 repo** —— 分配身份 , 认下备份目标 , 落行 .
    */
    /* 接口释意 :
        输入要守护的备份目标本体路径 ; 输出新造出来的 Repo 实例 .
    */
    /* 接口职责 :
        这是一个**已落地的用例** , 其流程是定死的四步 , 且全在一个事务之内 :
            一 , 开事务 ;
            二 , **Repo repo = mapper.generateRepo()** ——
                此时 repo 内部只有它创建时的基本数据与 id ,
                目标路径尚未给出 ( 它是 null ) ;
            三 , **repo.init(targetPath)** ——
                完成 targetPath 字段的填充 , 一经填写便不可改变 ;
                它在内部校验目标真实可达 , 不可达即抛错 ;
                targetPath 不为 null 即象征初始化完成 ;
            四 , **mapper.save(repo)** —— 调用数据库写入 repo ;
            五 , 事务结束 .
        **顺序不可颠倒** :
        init 必须在 save 之前 —— 否则会先落下一行没有目标的 repo ;
        save 必须在事务之内 —— 它是这次用例子唯一的落库动作 .
        **不可达的路径不会留下任何东西** :
        init 抛出 BackupPathUnreachableException 后事务回滚 ,
        既不落行 , 也不把半成品交给调用方 .
        **本阶段不处理竞写与锁** : 按当前约定 , 一致性留到门锁机制落地时再说 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : **分配 id 与落行同在一个事务** ;
                 中途失败即整体回滚 , 库里不会留下半初始化的 repo 行 .
    */
    public Repo generateRepo(Path targetPath) throws SQLException {
        return mapper.withinTransaction(() -> {
            Repo repo = mapper.generateRepo();
            repo.init(targetPath);
            mapper.save(repo);
            return repo;
        });
    }

    /* 职责实现 :
        **用例二 : 为一个 repo 备份出一个新版本** ( 含文件历史身份识别 ) .
    */
    /* 接口释意 :
        输入 repoId ; 输出本次备份出来的 versionId .
    */
    /* 接口职责 :
        四步 , 与用例一同构 —— 校验 , 建 , 填 , 落 :
            一 , **mapper.getRepoForMaintainPath(repoId)**
                 只装载 repo 的基本数据 ( 连版本 id 的全部引用都不装 ) ;
                 它的作用是**前置校验** : 先确认这个仓库存在且已 init ,
                 而不是拿着一个不存在的 id 去建版本 ;
            二 , **mapper.generateVersion(repoId)**
                 在库里建一条版本记录 ( versionId 与 repoId-versionId 引用 ) , 并实例化到内存 ;
                 此时结构与文件皆为 null , 等待初始化备份 ;
                 同一方法还**声明式装载两样 chunk 侧数据** :
                 本版本的 chunk 引用清单 ( 空表 , 备份途中累积 ) ,
                 以及仓库级的历史身份识别表 ( chunkHash → 历史 intnlFileId 集合 ) ;
            三 , **version.initBackUp(chunkManager)**
                 扫描 targetPath , 产出 folderStructure 与全部 file ( 未初始化 ) ,
                 再逐文件调用 file.initBackUp —— 在**每个文件内部**完成
                 切分 , chunk 字节直接新增入库 ( 去重交给数据库 ) , 以及身份投票 ;
                 本版本随后把各文件切出的 chunkHash 汇总成自己的 chunk 引用清单 ;
            四 , **mapper.finishGenerateVersion(version)**
                 把这次生成的新数据写入数据库 : 版本元信息 ( 结构 + 文件 ) ,
                 表1 ( versionId-chunkHash ) , 以及表2 ( chunkHash-intnlFileId ) ;
                 两表都直接写入 , 重复由数据库自己裁决 .
        原话 : "version.initBackUp(chunkManager) ;
                mapper.finishGenerateVersion(version)" .
        **次序不可颠倒** :
        initBackUp 必须在 finishGenerateVersion 之前 ——
        否则会先落一个没有内容的版本 ;
        而 chunk 字节在 initBackUp 途中就已进库 ,
        故 finishGenerateVersion 只补上"这个版本需要它们"与"它们属于哪个身份" .
        **四步仍同处一个事务** , 且次序仍是"先字节 , 后引用" :
        两条保证互补 , 不互相替代 ——
        一 , **次序** : chunk 字节先写 , 引用后写 ,
            故任何时刻读到的引用都指向已存在的字节 ;
        二 , **事务** : 四步同生共死 ,
            故中途失败既不会留下"空版本" , 也不会留下无头 chunk .
        只留次序而不划事务 , 失败时会剩下两样东西 :
        一条已建好却没有内容的版本行 ( 违反"版本在库里就是完整的" ) ,
        以及一批没人引用的 chunk 字节 .
        前者要靠"未完成标记"或"行对读者不可见"才能补 ,
        而把四步包进一个事务就什么都不必补 —— 所以这里划事务 .
        原话 : "只要 Version 存在于数据库中 , 它就是完整的" .
        **本阶段不处理竞写与锁** .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : **四步同处一个事务** , 故全成或全不成 :
                 中途失败 ( 目标不可达 / 磁盘满 / 某块读不出 ) 时 ,
                 版本行与已写的 chunk 字节一并回滚 ——
                 库里既不会有"空版本" , 也不会有无头 chunk .
                 依赖事务而不是依赖清理 , 是因为"空版本"没法自动回收 :
                 它看起来是一个合法版本 , 只有还原时才会发现里面什么都没有 .
                 原话 : "只要 Version 存在于数据库中 , 它就是完整的" .
    */
    public Long backUpRepo(Long repoId) throws SQLException, java.io.IOException {
        Objects.requireNonNull(repoId, "repoId");

        /* 一 , 前置校验 : 这个仓库存在吗 , 它备份的是哪棵树 .
           它在事务之外 : 只读一次 , 且校验不通过时不该开出事务 . */
        Repo repo = mapper.getRepoForMaintainPath(repoId);
        if (repo.getTargetPath() == null) {
            throw new IllegalStateException("repo " + repoId + " 尚未 init(targetPath) , 无法备份");
        }

        try {
            return mapper.withinTransaction(() -> {
                /* 二 , 建版本 : 落行 , 交实例 , 并声明式装载 chunk 侧的两样数据 . */
                Version version = mapper.generateVersion(repoId);

                /* 三 , 填内容 : 扫描 , 逐文件切分入库 , 投票定身份 . */
                try {
                    version.initBackUp(chunkManager);
                } catch (java.io.IOException e) {
                    /* 事务体不得抛受检异常 ; 包一层带出去 , 由外层还原 . */
                    throw new java.io.UncheckedIOException(e);
                }

                /* 四 , 落新数据 : 元信息 + 表1 + 表2 . */
                mapper.finishGenerateVersion(version);

                return version.getVersionId();
            });
        } catch (java.io.UncheckedIOException wrapped) {
            throw wrapped.getCause();
        }
    }

    /* 职责实现 :
        **用例三 : 把一个版本还原到指定位置** .
    */
    /* 接口释意 :
        输入要还原的 versionId , 以及使用者指定的还原位置 ;
        不收 Repo , 也不收 repoId —— 版本凭 versionId 全库唯一定位 .
    */
    /* 接口职责 :
        这是一个**已落地**的用例 , 只有两步 , 全程不写数据库 :
            一 , **取版本** : mapper.getVersionForRestore(versionId) ——
                载回来的实例持有文件夹结构、全部 file 的数据 ,
                并且凭注入的 chunkManager 能够读到本仓库的全部 chunk 字节 ;
                之所以指定这一档 , 是因为还原要靠 chunk 顺序表把内容拼回去 ,
                少一档就拼不出来 ;
            二 , **还原本体** : version.restoreTo(targetPath, chunkManager) ——
                把 chunkManager 注入进去 , 它才读得到 chunk 去还原文件 .
            三 , **就地弃置版本** : 本用例不保留该实例 ——
                它不放进任何字段 , 也不放进任何表 ,
                方法返回时最后一个强引用随之消失 , 由 GC 回收 .
        **为什么还原之后不交还持久化层** :
        还原是**只读**的 —— 它没有改变版本本身的任何事实 ,
        故不调用 mapper.save(version) .
        从前那条"用完必须交还持久化层"是为"读出来改了再写回"的场合设的 ;
        还原不在其列 , 写回反而会把一份刚读出来的旧数据又盖回去 .
        **为什么强调"直接 GC 回收"** :
        CONTENT 档的实例是系统里最占内存的一种对象 ——
        整棵文件夹结构、全部文件的元信息、以及每份文件的 chunk 顺序表都在它身上 .
        留一个引用 , 就等于把这份负担一直背在内存里 ;
        故本用例只在方法栈上持有它 , 出来即放 .
        **还原不需要事务** : 它只读 chunk 行与元信息 ,
        写的是使用者指定的位置 , 不在数据库里 .
        **还原的原子性不在本层** : 往目标目录逐层写 ,
        中途失败会留下还原了一半的目录 ;
        它与"删除"不同 —— 删除在库里一次做完 ,
        还原本就是往目标写 , 重跑一次即可 .
        本阶段不处理竞写与锁 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : **不在数据库一侧** , 本层不划事务 ;
                 还原本就是幂等的重跑式操作 , 失败重来 .
    */
    public void restoreVersionTo(Long versionId, Path targetPath)
            throws java.io.IOException {
        Objects.requireNonNull(versionId, "versionId");
        Objects.requireNonNull(targetPath, "targetPath");

        /* 一 , 取版本 : 必须 CONTENT 档 , 否则拼不回内容 . */
        Version version = mapper.getVersionForRestore(versionId);

        /* 二 , 还原本体 : chunkManager 注入进去 , 它才读得到 chunk . */
        version.restoreTo(targetPath, chunkManager);

        /* 三 , 到此为止 : version 只是本方法的局部变量 ,
           返回即失去最后一个强引用 , 由 GC 回收 ;
           不写库 , 也不留在任何地方 . */
    }

    /* 职责实现 :
        **用例四 : 删除一个版本** .
    */
    /* 接口释意 :
        输入 versionId —— 它全库唯一 , 故不收 repoId , 也不收 Repo .
    */
    /* 接口职责 :
        这是一个**已落地**的用例 , 只有一步 :
            mapper.removeVersion(versionId) ;
        它删掉的范围恰是 :
            一 , version 行自身 ( 含 repoId 与 versionId 的那一列 ) ;
            二 , 表1 中属于它的行 ( versionId-chunkHash , 版本 chunk 引用标记 ) ;
            三 , 它的全部 file 记录 ;
            四 , 它的 folderStructure 记录 .
        **本用例不处理的两样** ( 有意留给别处 ) :
            一 , **chunk 的删除** —— chunk 可能还被别的版本引用着 ;
            二 , **文件历史身份标记** ( 表2 chunkHash-intnlFileId ) ——
                它比某一个版本的寿命长 .
        这两样由用例五 removeRepo 在清整个仓库时一并处理 ,
        或由无头 chunk 的清理单独收掉 .
        **它不载入任何对象** : 删除只需要 id .
        这正是它与"读出版本、打待删除标记、再写回"那一套的分野 :
        那一套为了删一个东西 , 得先把东西整份读进内存 ——
        而删除本来就不需要知道它长什么样 .
        本阶段不处理并发与锁 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 四组删除应同生共死 ;
                 本阶段只做单次调用 , 事务边界随 removeVersion 的实现而定 .
    */
    public void removeVersion(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        mapper.removeVersion(versionId);
    }

    /* 职责实现 :
        **用例五 : 删除一个 repo 及其全部数据** .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        这是一个**已落地**的用例 , 只有一步 :
            mapper.removeRepo(repoId) ;
        它把这个仓库清得一件不留 :
            一 , 其名下全部 version 的数据 ( version 行 , file , folderStructure , 表1 ) ;
            二 , 表2 的文件历史身份标记 ;
            三 , chunk 字节行 ;
            四 , 自动备份设置 ;
            五 , repo 的状态行 ;
            六 , repo 行自身 .
        **与用例四的口径差别 , 正是"删一个"与"删全部"的差别** :
        删一个版本时 , 其余的版本还要活着 , 故 chunk 与身份标记不能动 ;
        删整个仓库时 , 没有任何东西还需要它们 , 留着就是纯粹的垃圾 .
        **它同样不载入对象 , 也不逐个载入 version** :
        全部按 repoId 一次性清掉 —— "假持有"的设计在这里兑现 :
        删一个上千版本的仓库 , 不需要把那一千个版本读进内存 .
        本阶段不处理并发与锁 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 六组删除应同生共死 ;
                 中途失败会留下一个删了一半的仓库 , 比"什么都没删"更难收拾 .
    */
    public void removeRepo(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        mapper.removeRepo(repoId);
    }

    /* 职责实现 :
        **用例六 : 清理某个 repo 的无头 chunk** .
    */
    /* 接口释意 :
        输入 repoId ; 输出本次剔掉了多少个无头 chunk .
    */
    /* 接口职责 :
        三步 , 与其它用例同构 —— 装载 , 交给业务对象判断 , 交给持久化落库 :
            一 , `mapper.getRepoForCleanChunk(repoId)`
                 交出附带表1 与 chunk 仓库清单的 Repo ; 名字即声明了这次付多少内存 ;
            二 , `repo.cleanHeadlessChunk()`
                 纯内存比对 , 把无头哈希记进 Repo 自己的 headlessChunkHashList ;
                 它**不接收任何协作者** , 也不删任何东西 ;
            三 , `mapper.saveForCleanHeadLessChunk(repo)`
                 把清单里的哈希从表2 与 chunk 仓库里剔掉 , 并让 Repo 销账 .
        **判断在 Repo , 删除在 Mapper** :
        本层不加任何自己的判断 , 差集怎么算归 Repo ;
        也不碰任何字节 , 剔行归 Mapper 的持久化接口 .
        原话 : "mapper 不可以 被 repo 和 version 持有 , 也不可以被临时注入 ."
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 三步应同生共死 ; 本阶段不划事务 ,
                 中途失败只会留下"扫出来了但没剔" , 台账还在 Repo 上 ,
                 下一次扫描会重来 —— 不会错删 .
    */
    public int cleanHeadlessChunk(Long repoId) throws SQLException {
        Objects.requireNonNull(repoId, "repoId");

        Repo repo = mapper.getRepoForCleanChunk(repoId);      /* 装载表1 与仓库清单 */
        int cleaned = repo.cleanHeadlessChunk();              /* 纯内存比对 , 记账 */
        mapper.saveForCleanHeadLessChunk(repo);               /* 剔表2 与 chunk 行 , 销账 */
        return cleaned;
    }

    /* 职责实现 :
        **用例七 : 维护某个 repo 记录的路径可达状态** .
    */
    /* 接口释意 :
        输入 repoId ; 输出本次检查带来的变化方向 ( 未变 / 刚失效 / 刚恢复 ) .
    */
    /* 接口职责 :
        三步 , 与其它用例同构 :
            一 , `mapper.getRepoForMaintainPathStatus(repoId)`
                 只装载 targetPath 与 pathStatus 两个字段 ;
            二 , `repo.maintPathStatus()`
                 调系统工具探一次可达性 , 与自身记录的 pathStatus 比对 ,
                 写回自己的字段 , 并交出变化方向 ;
            三 , `mapper.saveForMaintPthSts(repo)`
                 把那一列写回库 .
        **探测在 Repo , 落库在 Mapper** :
        Repo 既不持有 Mapper 也不收临时注入的协作者 ,
        故"写"这一步只能由本层串起来 .
        原话 : "状态维护 不应该由于 repo 内部 调用 mapper 实现" .
        **本层不加自己的判断** : 什么叫可达 , 变化怎么算 , 归 Repo .
        **变化为 UNCHANGED 时仍然落一次库** :
        按你的流程三步总是一起走 ; 想省这一笔可在本层加个 if ,
        但那属于性能取舍 , 不改变接口 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 ( 自动维护者与用户手动触发会同时探同一个路径 ) .
        原子性 : 三步应同生共死 ; 本阶段不划事务 .
                 中途失败只会让库里留着上一次的结论 , 下一次检查会盖过它 ——
                 不会产生"库里说通 , 实际不通"之外的坏状态 ,
                 而那正是下一次检查要纠正的东西 .
    */
    public PathStatusChange maintainRepoPathStatus(Long repoId) throws SQLException {
        Objects.requireNonNull(repoId, "repoId");

        Repo repo = mapper.getRepoForMaintainPathStatus(repoId); /* 只装载两个字段 */
        PathStatusChange change = repo.maintPathStatus();        /* 探测 + 比对 + 写自身 */
        mapper.saveForMaintPthSts(repo);                         /* 落那一列 */
        return change;
    }

    /* 职责实现 :
        **用例八 : 比对两个版本的全部差别** .
    */
    /* 接口释意 :
        输入两个 versionId ( 前 / 后 ) ; 输出一份 VersionDiff .
    */
    /* 接口职责 :
        三步 , 与其它用例同构 , 只是第三步不是写库而是调函数 :
            一 , `queryEngine.requireFromSameRepo(a, b)`
                 先拦跨仓库 —— 跨仓库的文件内部身份不可比 , 比出来的结论是假的 ;
            二 , `queryEngine.getVersionVOForDiff(a)` / `(b)`
                 各装一份 CONTENT 档快照 ; 装完即与 Version 实例脱钩 ;
            三 , `VersionDiffEngine.cmpDiff(voA, voB)`
                 纯函数比对 : 路径口径 + 身份口径 + 目录口径 + 空间账 .
        **本层不加自己的判断** : 什么叫"内容变了" , 什么叫"换了位置" ,
        全在 VersionDiffEngine ; 本层只保证"先验同仓 , 再装齐 , 后比对"这个次序 .
        原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用" .
        **它是唯一一个不写库的用例** :
        故不取锁 , 也不划事务 —— 读侧与写入方本就没有互斥关系 ,
        代价只是两份快照未必来自同一瞬间 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 两次装载是两个独立快照 , 中间若有备份提交 ,
                 后一份会包含那次备份 , 前一份不会 ——
                 对比结论因此可能"多出"一个刚写下的变化 .
                 这是读侧固有的陈旧问题 , 不是错误 , 但应当告知使用者
                 ( VersionDiff 里带着两份 VO 的 generateTime ) .
    */
    public VersionDiff cmpVersionDiff(Long versionIdBefore, Long versionIdAfter)
            throws SQLException {
        Objects.requireNonNull(versionIdBefore, "versionIdBefore");
        Objects.requireNonNull(versionIdAfter, "versionIdAfter");

        /* 一 , 先拦跨仓库 : 宁可在这里抛 , 也不要交出一份假的差异报告 . */
        queryEngine.requireFromSameRepo(versionIdBefore, versionIdAfter);

        /* 二 , 各装一份自足的快照 . 顺序即"前 → 后" , 与呈现一致 . */
        VersionVO before = queryEngine.getVersionVOForDiff(versionIdBefore);
        VersionVO after = queryEngine.getVersionVOForDiff(versionIdAfter);

        /* 三 , 纯函数比对 : 不写库 , 不留实例 , 不取锁 . */
        return VersionDiffEngine.cmpDiff(before, after);
    }

    /* 职责实现 :
        取得本层为某个 repo 取的那把门锁的端口 .
    */
    /* 接口释意 :
        无输入 , 输出门锁端口 .
    */
    /* 接口职责 :
        供上层在"要不要排队"这件事上做选择时使用 :
        本层的各流程默认走排队 ;
        自动维护类组件若想走让路 , 需自己先 tryAcquire ,
        拿不到就跳过这一轮 , 而不是进来等 .
        **本方法不给业务对象用** : Repo 与 Version 从不需要门锁 .
    */
    /* 一致性 :
        竞写 : 无 . 只是暴露一个已装配好的端口 .
        原子性 : 不涉及 .
    */
    public LockManager lockManager() {
        return lockManager;
    }
}
