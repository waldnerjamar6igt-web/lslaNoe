package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Repo.Enum.RepoStatusChange;
import com.lsla.lslanoe.Domain.Persistence.Repository;
import com.lsla.lslanoe.Domain.Repo.chunkManager.ChunkBackUpWindow;
import com.lsla.lslanoe.Domain.Repo.chunkManager.ChunkManager;
import com.lsla.lslanoe.Domain.Repo.Version;
import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    Repo 是 **repo 的逻辑语义空间内的两大主业务对象之一** ,
    与 Version 同属一个语义空间 , 同处一个包 .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" .

    **它是"一个被备份的目标"的内存投影** :
    每个 Repo 对应本自动备份软件所影射的一个备份目标 ,
    该目标只能是一个文件或一个文件夹 .
    原话 : "一个 Repo 指向本机的一个路径 ; 该路径只能是一个文件或一个文件夹" .

    **它需要在内存中持续存在** ,
    直到整个软件在用户要求下 , 对其影射的目标目录彻底停止维护(删除) , Repo 才进行销毁 .

    **它对外提供的三个业务动作 , 全部交给 Version 自己去处理** :
        一 , **新产生备份** —— 由 Version 完成切分 , 投票 , 与本版本的 chunk 引用登记 ;
        二 , **删除特定版本** —— 由 Version 释放它对 chunk 的引用 , 并交由 chunk 侧清理无头 chunk ;
        三 , **还原特定版本** —— 由 Version 依其影射的元信息与 chunk 顺序表 , 把该历史形态还原到指定路径下 .
    原话 : "首先repo 现在的职责 就是 进行 删除特定版本 , 还原特定版本 ,
            以及新产生备份都直接 交给 Version 自己处理" ;
           "Version是 对应的repo里面versionId对应的 版本 的 所有数据 ... 的全部所有者" .
    **Repo 自身不执行业务动作 , 它只负责发起 , 协调 , 与边界** :
    它持有 Version 的生命周期管理组件与 chunk 管理组件 ,
    由它们为 Version 提供协作 , 再由 Version 完成实际的业务动作 .
*/
/* 影射的数据 :
    **本组件是"假持有"** :
    它在内存中只持有极少的数据 , 却完整地影射了整个备份仓库 .
    原话 : "这并不是说 repo每次实例化都相当于要将所有数据 实例化到对象内部 ,
            其本质上是假持有 , 就是其内部不会持太多的数据 ,
            其真正持有的数据 就是 所有的versionId引用 , 和 repoId , targetPath , generateTime" .
    **它持有的 , 是"指向数据的引用" ; 它不持有的 , 是"数据本身"** :
    各个 version 的元信息 , 文件结构 , 文件列表 , chunk 顺序表 , 身份标记 ,
    全部留在数据库里 , 需要时按需读取 ;
    本对象只在内存中留一把 id , 外加几条路径与时刻 .
    这使它可以在内存中同时存在许多个 , 而不构成负担 .

    一 , 自身的身份与目标 .
        即本 Repo 是谁 , 它守护的是哪个路径 , 那个路径是个目录还是个文件 ,
        它是什么时候被创建的 .
        原话 : "其真正持有的数据 就是 所有的versionId引用 , 和 repoId , targetPath , generateTime" ;
               "一个 Repo 指向本机的一个路径 ; 该路径只能是一个文件或一个文件夹" .
        **它影射的 , 是整个 repo 的全部数据** :
        其名下每一个 version 的元信息 , 每一条 chunk 引用关系 ,
        每一条历史身份标记 , 以及 chunk 仓库中的每一份 chunk .
        但它**内存中只留得下一把 id** , 其余的按需去库里取 .
        原话 : "repo , version , repoStatus 本质上 都是 数据库中 所对应数据的全部影射 .
                repo前面说过 , 其就是repo的全部数据的影射" .

    二 , **各 version 的 id 引用** .
        即本 repo 下有哪些历史版本 .
        它是**假持有**的典型 : 持有的是 id , 不是 Version 实例 .
        **它不是权威** : 备份成功后版本数会增加 , 而本对象不会自动知道自己多了哪一个 ;
        权威始终在数据库 , 需要最新者时应当重新读取 .

    三 , **本 Repo 的 chunk 管理器** .
        即 ChunkManager . 它是**每个 Repo 都有的一个组件对象** ,
        是一个非常底层的 , 与本 Repo 的 Version 深度定制的备份与还原机制
        深度耦合在一起的技术实现部件 .
        原话 : "我对其设计成一个 每个repo都有的一个组件对象 ,
                是一个 非常底层的 , 和当前 Repo Version的 深度定制化
                备份和还原机制 深度耦合在一起的 一个 技术实现 部件" .
        **它从根本上持有本 Repo 的三样东西** :
        一 , **整个 chunk 文件仓库** ;
        二 , **版本 chunk 引用表** ( versionId - chunkHash ) ;
        三 , **file 历史身份快速识别缓存** ( chunkHash - intnlFileId ) .
        原话 : "其根本上持有整个chunk文件仓库 , 版本chunk引用表 versionId-chunkHash ,
                file历史身份快速识别缓存 chunkHash-intnlFileId"
        **它对这些数据拥有绝对的掌控权限** :
        对这些数据的全部更改都必须经由调用它实现 , 不可越过 .
        原话 : "他对这些数据拥有绝对的掌控权限 ,
                对这些数据的全部更改都必须通过调用chunkManager实现 ,不可越过"
        **它与 File 的耦合点只有一处** :
        它在 file.initBackUp() 的实现中提供多线程新增写入安全的 chunk 新增去重机制 ,
        具体表现为一个窗口 .
        原话 : "其职责是 在 file.initBackUp() 的实现中
                提供多线程新增写入安全的 chunk新增去重机制"
        **它还独占本 Repo 的 chunk 仓库路径** :
        依据 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" .
        **本 Repo 不直接触碰 chunk 文件与引用表** , 一切经由它行事 ;
        它也只暴露给本 Repo 使用 , 更新缓存的接口只由本 Repo 调用 .
        原话 : "其更新缓存的接口 只应该被 repo调用" .

    四 , Version 生命周期管理组件 的操控权限 
        即 VersionEngine . Version 的创建 , 懒加载与卸载都由它负责 ,
        因为 Version 的生命周期较为复杂 , 集中到专门的组件里管理 , 比散落在本 Repo 中更清晰 .
        原话 : "Version这个对象的 生命周期比较复杂 , 我认为需要 组建来管理Version的生命周期 ,
                包括 创建 , 懒加载 , 只读加载(此时Version不允许写操作) , 和 卸载 ,
                这些内容不能直接交给Repo管理 , 应该 创建一个 子组件 VersionEngine 来进行管理" .
        本 Repo **不直接持有 Version** , 一律经由它取得 .

    五 , **路径可达状态的载体** .
        即 RepoStatus . 它**已经从本 Repo 内部拆了出去** ,
        理由 : 这个状态会被多个来源反复写入 , 需要自己守住自己那条不变量 ,
        拆出去之后 , 它的锁便不会牵连备份与还原 .
        原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
                因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .

    六 , 通往持久化数据的通道
        即读写自身数据所依赖的持久化抽象层 .
        原话 : "实例化Repo可以读写 自身及自身的历史Version在数据库中的数据" .
*/
/* 拥有的状态 :
    **本 Repo 不再持有路径可达状态** :
    那个布尔量 ( isAbnormal ) 已经连同它的那把锁 ,
    一并搬进了独立的 RepoStatus 组件 .
    原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
            因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
            竞争写入下 的一致性问题" .
    **本 Repo 只持有 RepoStatus 的引用** ,
    它自己不存副本 , 故不存在"两处各说各话"的可能 .

    另有一项由懒加载机制产生的过程状态 : 当前是否正持有已加载的 Version . 该状态由 VersionEngine 维护 ,
    它不是对外暴露的业务状态 , 只用于保证"一个操作结束后一定卸载" .
*/
/* 职责和边界 :
    对于目标路径进行备份操作 , 备份产生并且维护Version . 维护自身(不可新创建自身但可以删除) .
    实例化Repo可以读写 自身及自身的历史Version在数据库中的数据 .

    调用Version的还原职责 , 可以将Version 整体(包括其文件结构 , 文件 , 文件的metaData) 还原到指定路径下 .
    调用Version的维护备份产生的历史职责 , 提供对其的清理删除 操作 .
        在删除Version后, 进行维护chunk , 对于当前repo管理的chunk仓库做 去重处理 .

    彻底将自身影射的Repo停止维护(删除Version数据和chunk仓库等 , 销毁自身) .
    维护自身路径可达是否发生异常 , 并且提供检查后恢复异常的措施 .

    边界 :
    1. **Version 的整个生命周期由 VersionEngine 负责** . 外部不接触 Version :
       备份与还原时 , 本 Repo 经由 VersionEngine 取得 Version 的引用 ,
       操作完毕由 VersionEngine 卸载 . Version 的还原接口不开放给外部 ,
       不存在绕过本 Repo 直接还原某个 Version 的路径 .
       本 Repo **不自行实现 Version 的加载与卸载机制** , 那两项由 VersionEngine 承担 ;
       本 Repo 只负责"何时加载 , 何时卸载" .
    2. 本 Repo 只管理自己的 chunk 仓库 , 无法察觉其他 Repo 的 chunk 仓库 , 也不做跨 Repo 的全局去重 .
    3. 本 Repo 不分配 repoId 与 versionId , 那由 Repository 负责 .
    4. 本 Repo 的创建与销毁经由 RepoManageEngine 进行 , 该引擎只管理本 Repo 的生命周期 ,
       不转发备份与还原动作 . 使用者取得本 Repo 的引用后 , 直接调用 backUp / restoreVersionTo 即可 .
    5. 本 Repo 的职责限于 : 调用 Version 完成备份 , 以及维护本 Repo 仓库自身的状态 .
       备份的内在过程由 Version 完成 , 本 Repo 不代为编排 .
    6. **本 Repo 是备份窗口的开窗者与保存者** :
       备份开始前 , 本 Repo 向 ChunkManager 开一个窗口 ,
       交给 Version.initBackUp , 再由 Version 层层传给各 File ;
       全部文件备份完成后 , 本 Repo 令 ChunkManager 保存该窗口 .
       窗口保存之前 , 仓库分毫未动 ; 保存之时 , 一切原子落地 , 随即将窗口销毁 .
       备份出错 , 本 Repo 令 ChunkManager 关闭该窗口 , 把一切丢弃 ,
       否则本 Repo 的 chunk 机制将被永远占着 , 下一次备份再也开不了窗 .
       Version 与 File 自身从不直接改动仓库 .
       原话 : "如果 备份出错 , 那么外部可以调用直接销毁window" ;
              "这个接口的职责就是 将window写入(写入去重后的chunk文件,并且刷新缓存) ,
               然后将window销毁" .
    7. **本 Repo 对 chunk 仓库与引用表的全部操作 , 一律经由 ChunkManager 完成** ,
       不直接接触 chunk 文件仓库 , 不直接读写 chunk 引用表 .
       **但"何时该扫无头 chunk"这个决策 , 归本 Repo** :
       那一次扫描要同时触及表1 , 表2 与 chunk 仓库 ,
       这三者的原子性只有本 Repo 能守住 ;
       而物理动作仍由 chunk 管理器执行 , 因为 chunk 仓库路径归它独占 .
       原话 : "这个 职责应该交给 涉及了 对于 chunkVersion引用表 ,
               历史身份标记表 , 以及chunk仓库的 数据原子性 ,
               所以交给repo 去实现这个接口比较好" .
       原话 : "其对于 chunk文件仓库 没有写的权限" ;
              "其职责就是 新增 和 删除 chunk必须调用他" ;
              "对这些数据的全部更改都必须通过调用chunkManager实现 ,不可越过" .
    8. **本 Repo 不持有 chunk 仓库的路径 , 也不对它作任何操作** .
       那条路径归 ChunkManager 独占 ;
       本 Repo 自身不创建 , 不删除 , 不写入 , 不遍历 chunk 文件 .
    9. **本 Repo 实例化的同时 , 其 chunk 缓存即被加载** :
       否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
       该加载由 ChunkManager 完成 , 本 Repo 只在构造时触发它 .
    10. **本 Repo 是备份窗口的开窗者与保存者** :
        备份开始前 , 本 Repo 向 ChunkManager 开一个窗口 ,
        交给 Version.initBackUp , 再由 Version 层层传给各 File ;
        全部文件备份完成后 , 本 Repo 令 ChunkManager 保存该窗口 .
        窗口保存之前 , 仓库分毫未动 ; 保存之时 , 一切原子落地 , 随即将窗口销毁 .
        **窗口由 ChunkManager 持有 , 本 Repo 无需把窗口交回去** ,
        保存时凭 versionId 表明"是开出它的这次备份在保存它" .
        原话 : "chunkBackUpWindow的 .insertChunk 和 cachePreFresh 在所有file完成initBackUp之后
                整个窗口就是一个完整的原子了 , 这时候 就可以调用 chunkManager.write(chunkBackUpWindow) ;
                进行写入本次原子操作" ;
               "因为 window已经被chunkManager持有了" ;
               "我希望最打开window的version实例来保存 , 而不是被随便一个version保存" .
        **窗口是防止多个来源同时触发备份的锁** :
        窗口开着的时候 , 本 Repo 再被触发备份 , 开窗会被直接拒绝 ,
        提示"备份正在占用缓存" .
        原话 : "本质上就是把上面的乐观锁设计变成了 悲观拒绝锁设计" ;
               "上面的window是直接开给 新增version备份用的 , 为的就是防止多个来源触发备份机制" .
*/


public class Repo {

    /* 目标形态 : 目录型还是文件型 . */
    public enum RepoType {
        /* 目标是一个文件夹 . 还原时在输出位置下建以原目录名命名的子目录 , 内含该目录树 . */
        DIRECTORY,
        /* 目标是一个文件 . 还原时在输出位置下直接写出该文件本身 . */
        FILE
    }

    /* 本 Repo 的 id . 由 Repository 分配 . 它同时也是本 Repo 在备份库中的目录名 ,
       也是 chunk 引用关系表中用于区分各 Repo 的组成部分 . */
    private final Long repoId;

    /* 要备份的目标本体路径 . */
    private final Path targetPath;

    /* 本 Repo 的目标形态 . 目录型与文件型在扫描方式与还原输出形态上不同 . */
    private final RepoType repoType;

    /* 本 Repo 的创建时刻 . 第一域查看 repo 具体信息要显示该字段 . */
    private final Instant generateTime;

    /* 本 Repo 的 chunk 管理器 . 它是**每个 Repo 都有的一个组件对象** ,
       是一个非常底层的 , 与本 Repo 的 Version 深度定制的备份与还原机制
       深度耦合在一起的技术实现部件 .
       它从根本上持有本 Repo 的整个 chunk 文件仓库 ,
       以及版本 chunk 引用表与 file 历史身份快速识别缓存 ;
       对这些数据的全部更改都必须经由它 , 不可越过 .
       原话 : "我对其设计成一个 每个repo都有的一个组件对象 ,
               是一个 非常底层的 , 和当前 Repo Version的 深度定制化
               备份和还原机制 深度耦合在一起的 一个 技术实现 部件" . */
    private final ChunkManager chunkManager;

    /* 持久化抽象层 . 本 Repo 借它读写自身在数据库中的数据 .
       它**不负责创建 Version** : Version 的创建必须经由 VersionEngine ,
       因为 Version 的生命周期由 VersionEngine 统一管理 ,
       而持久化层只是操作数据的抽象工具 , 不该越过 VersionEngine 去造出 Version . */
    private final Repository repository;

    /* 本 Repo 的路径可达状态 . 它**已经不在本对象内部** ,
       而由一个独立的 RepoStatus 组件持有 ;
       本 Repo 只是持有它的引用 , 并把"备份前先看它一眼"这件事交代清楚 .
       原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
               因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
               竞争写入下 的一致性问题" . */
    private final RepoStatus status;

    /* 本 Repo 是否已被标记为待删除 . 这是"伪删除"的凭据 :
       它先落在这个字段上 , 再由 repository 的写回动作扫描并真正清除全部数据 .
       原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
               这个接口内部会扫描这个标记 , 如果 isRemoved=true , 那么其就会将整个repo的全部数据删除掉" */
    private boolean isRemoved;

    /* 本 Repo 名下全部 version 的 id 引用 . 这是**假持有** :
       本对象持有的是 id 集合 , 而非 Version 实例 ;
       它因此可以在内存中只占极小的空间 , 却完整地影射整个备份仓库 .
       原话 : "其真实影射的数据几乎是空壳 , 影射的数据 是 各个版本的引用 versionId ,
               和 repoId , targetPath , generateTime" ;
              "这不是说 repo每次实例化都相当于要将所有数据 实例化到对象内部 ,
               其本质上是假持有 , 就是其内部不会持太多的数据" .
       **版本列表随备份而变** , 故它不是权威 , 只作一次读取的结果 ;
       权威始终在数据库 . */
    private final List<Long> versionIds;

    /* Version 生命周期管理组件 . 本 Repo 的 Version 由它创建 , 加载与卸载 .
       本 Repo 不直接持有 Version , 一律经由它取得 . */
    private final VersionEngine versionEngine;

    /* 职责实现 :
        构造一个 Repo 投影 , 指定其身份 , 目标路径 , chunk 支撑与持久化抽象层 .
    */
    /* 接口释意 :
        输入 repoId , 目标本体路径 , 本 Repo 的 chunk 管理器 ,
        持久化抽象层 , Version 生命周期管理组件 .
    */
    /* 接口职责 :
        把本 Repo 的身份与目标固定下来 . 目标形态由目标路径的实际形态推得 ,
        因为一个路径要么是目录要么是文件 , 不存在第三种情形 .
        持久化抽象层的注入使本 Repo 能够自行读写自身在数据库中的数据 .
        **本 Repo 不接触 chunk 仓库路径 , 连转交都不做** :
        该路径在 chunk 管理器构造时便已归它 , 它是这条路径的唯一持有者 ,
        本 Repo 自身不留存该字段 , 也不对它作任何操作 .
        依据 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" ;
               "他从根本上持有整个chunk文件仓库" .
        **构造的同时触发本 Repo 的 chunk 缓存加载** :
        Repo 一旦被造出来 , 就应当立刻拥有本 Repo 的全部 chunk 身份 ,
        否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
        原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
    */
    public Repo(Long repoId, Path targetPath, Instant generateTime, List<Long> versionIds,
            ChunkManager chunkManager,
            Repository repository, VersionEngine versionEngine, RepoStatus status) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.targetPath = Objects.requireNonNull(targetPath, "targetPath");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
        this.versionIds = versionIds == null ? List.of() : List.copyOf(versionIds);
        this.chunkManager = Objects.requireNonNull(chunkManager, "chunkManager");
        this.repository = Objects.requireNonNull(repository, "repository");
        this.versionEngine = Objects.requireNonNull(versionEngine, "versionEngine");
        this.status = Objects.requireNonNull(status, "status");
        this.repoType = java.nio.file.Files.isDirectory(targetPath) ? RepoType.DIRECTORY : RepoType.FILE;
        /* 本 Repo 既然已经造出来 , 就必须立刻拥有本 Repo 的全部 chunk 身份 ,
           否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
           加载失败即意味着本 Repo 处于不完整状态 , 故令构造直接失败 ,
           而不是造出一个"看似可用实则残缺"的实例 . */
        try {
            chunkManager.loadCacheFromDB();
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("chunk 缓存加载失败: repo " + repoId, e);
        }
    }

    public Long getRepoId() {
        return repoId;
    }

    public Path getTargetPath() {
        return targetPath;
    }

    public Instant getGenerateTime() {
        return generateTime;
    }

    public RepoType getRepoType() {
        return repoType;
    }

    /* 职责实现 :
        查询本 Repo 的目标路径当前是否已失效 .
    */
    /* 接口释意 :
        无输入 , 输出目标路径当前是否已失效 .
    */
    /* 接口职责 :
        转交 RepoStatus 的回答 . 本 Repo 自身不再持有这个布尔量 ,
        故不存在"内存里的 Repo 说正常 , 而状态组件说异常"的分裂 .
        原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象" .
    */
    public boolean isAbnormal() {
        return status.isAbnormal();
    }

    public void backUp() {
        /* 前置合法性 :
            当Repo处于 isAbnormal状态下 , 不可以进行此操作

        */
        if (status.isAbnormal()) {
            throw new IllegalStateException("repo 处于异常状态 , 不可备份: " + repoId);
        }
        if (!java.nio.file.Files.exists(targetPath)) {
            throw new BackupPathUnreachableException(repoId, "备份目标路径不可达: " + targetPath);
        }

        /* 职责实现 :
            实现Repo组件承诺的备份操作 .
        */
        /* 接口释意 :
            无输入 . Version 由本 Repo 自行产生 , 不向外部暴露 .
        */
        /* 接口职责 :
            第一步经由 VersionEngine 在**数据库中**创建一个新的 Version ,
            预分配其 versionId , 该记录此时处于未初始化状态 ;
            第二步**显式加载**该 Version , 取得其实例 ;
            第三步向 chunk 管理器**开一个窗口** ,
            窗口携带着此刻的身份识别缓存快照 ,
            它反映的是上一次备份留下的身份分布 ,
            整个备份期间不再变化 ;
            第四步调用 Version 的 initBackUp , 把该窗口传入 ,
            由 Version 内部扫描目标树 , 多线程地令各 File 各自完成切分与投票 ;
            第五步由本 Repo 把窗口**保存** ,
            即令窗口中暂存的一切原子地落到 chunk 仓库与两张引用表 , 随即将窗口销毁 ;
            第六步由 VersionEngine 卸载该 Version ,
            **卸载时把本次备份产生的数据持久化到数据库** , 使其成为本 Repo 的一个历史版本 .
            原话 : "versionEngine的generateVersion(RepoId) ... 其职责是 操作数据库 ,
                    在数据库中生成未初始化的Version , 完成versionId的预先分配 ;
                    .generateVersion(RepoId) 应该返回 versionId , 此时versionEngine只是在数据库中创建 ,
                    不对其进行加载 , 要求 调用者必须手动 调用
                    VersionEngine.loadVersion(repoId,versionId)进行加载 ;
                    .loadVersion()接口 返回Version的引用 , 这时候Repo可以 调用Version提供的 initBackUp() ;
                    .initBackUp()不做数据库的写入 , 将Version备份产生的数据的持久化到数据库
                    由 versionEngine.unLoadVersion(repoId) 实现" .
            **数据库写入只发生在两处** : 第一步的建记录 , 与第六步的卸载持久化 .
            initBackUp 自身**不写数据库 , 也不写 chunk 仓库** , 它只在内存中完成初始化 ,
            并把新 chunk 与新身份**暂存进窗口** , 产出待刷新的缓存数据 .
            本 Repo 的职责限于**调用 Version 完成备份** , 备份的内在过程由 Version 自行完成 ,
            本 Repo 不代为编排 ; 同样 , 本 Repo 不直接持有 Version , 一律经由 VersionEngine 取得 .
            本接口只读自身 targetPath , 只写本 Repo 的 chunk 仓库 .
            **备份出错时 , 窗口必须被销毁** :
            否则本 Repo 的 chunk 机制将永远被占着 , 下一次备份再也开不了窗 .
            故本接口用 try-finally 保证 : 无论备份成功与否 ,
            都走到"窗口要么被保存 , 要么被关闭"这一步 , 不会留下悬着的窗口 .
        */
        Long versionId = versionEngine.generateVersion(repoId);
        Version version = versionEngine.loadVersion(repoId, versionId);
        if (version == null) {
            throw new IllegalStateException("版本加载失败: repo " + repoId + " , version " + versionId);
        }
        /* 开窗 . 窗口由 chunk 管理器持有并监控其整个生命周期 :
           它携带着此刻的身份识别缓存快照 ( 不可变 , 各 File 并发只读 ,
           故并发投票的结果不受线程调度影响 ) ,
           它同时使本次备份占住了本 Repo 的 chunk 机制 ,
           别的备份再来开窗会被直接拒绝 , 提示"备份正在占用缓存" . */
        ChunkBackUpWindow window = chunkManager.openBackUpWindow(versionId);
        boolean saved = false;
        try {
            Version.BackUpSummary summary = version.initBackUp(window);
            /* 备份完成后 , 由本 Repo 负责保存窗口 :
               Version 与 File 期间只在窗口里暂存 , 从未直接改动仓库 .
               保存时 , 窗口中的一切才原子地落到 chunk 仓库与两张引用表 ,
               随即将窗口销毁 , 本 Repo 的 chunk 机制重回空闲 .
               **窗口的保存与关闭接口只由本 Repo 调用** . */
            chunkManager.saveWindow(versionId);
            saved = true;
        } catch (java.io.IOException e) {
            throw new IllegalStateException("备份失败: repo " + repoId, e);
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("chunk 窗口提交失败: repo " + repoId, e);
        } finally {
            /* 备份出错时 , 窗口里的东西统统丢弃 , 仓库分毫未动 ;
               但窗口必须让位 , 否则下一次备份无法开窗 .
               closeWindow 是幂等的 : 窗口若已被保存 , 它什么也不做 . */
            if (!saved) {
                chunkManager.closeWindow();
            }
        }
        /* 卸载该 Version : 它同时把本次备份产生的数据持久化到数据库 ,
           使其成为本 Repo 的一个历史版本 . */
        versionEngine.unLoadVersion(repoId);
    }

    /* 职责实现 :
        实现Repo组件承诺的 维护自身状态 .
    */
    /* 接口释意 :
        检查 repo 所影射的备份目标路径是否可以达到 , 是否有权限对文件进行读取操作 .
    */
    /* 接口职责 :
        检查目标路径当前是否可达 , 并据此转换自身的异常状态 ,
        返回本次检查所发生的状态变化 . 三种结果 : 未发生变化 , 由正常变为异常 , 由异常变为正常 .
        **本接口已把"状态"这件事整个交了出去** :
        真正的探测 , 判定 , 落库 , 全在 RepoStatus 内部完成 ,
        本 Repo 只是转交 .
        原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
                因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
        **本接口采用"排队"语义** :
        若自动维护者此刻正在检查 , 本调用**等待**它做完 , 然后自己再探测一次 ,
        以保证"最后走完的人留下的是最后一次探测的事实" .
        用户手动触发走的就是这条路 , 他要一个确切的答案 , 值得等这一等 .
        **它与"抢不到就让路"的那一路并存** :
        自动维护者用的是 tryMaintain , 检查正在进行时它立即让路 ,
        绝不排队 ; 用户手动触发用的是本接口 , 宁可等 .
        两条路落在同一把锁上 , 故二者之间不会互相覆盖 .
    */
    public RepoStatusChange maintainSelfStatus() {
        return status.maintain();
    }

    public void restoreVersionTo(Long versionId , Path path) {
        /* 职责实现 :
            实现Repo承诺的 将其备份产生的 指定的历史版本整体 还原到 指定路经下的操作 .
        */
        /* 接口释意 :
            输入要还原的版本 id 与还原输出位置 .
        */
        /* 接口职责 :
            经由 VersionEngine 加载指定版本 , 取得其实例 ,
            调用其 restoreTo 依据内存中的元信息与本 Repo 的 chunk 文件系统组件
            将其还原到指定位置 , 操作结束后必定卸载该版本 .
            **本 Repo 不自行实现加载与卸载** , 那两项由 VersionEngine 承担 ;
            本 Repo 只决定何时加载 , 何时卸载 .
            **还原不需要另设"只读加载"这一路** :
            一个版本一旦完成备份 , 其元信息便不再变化 ;
            还原只是读取它 , 无需用另一个加载接口来防止误写 .
            卸载时把它原样写回数据库 , 运行时状态与数据库状态保持一致 .
            原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
                    versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
                    然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
            目录型 Repo 在输出位置下建以原目录名命名的子目录 , 内含该目录树 ;
            文件型 Repo 在输出位置下直接写出该文件本身 .
        */
        try {
            Version version = versionEngine.loadVersion(repoId, versionId);
            if (version == null) {
                throw new IllegalStateException("版本加载失败: " + versionId);
            }
            version.restoreTo(resolveOutputRoot(path), chunkManager);
        } catch (java.io.IOException e) {
            throw new IllegalStateException("还原失败: version " + versionId, e);
        } finally {
            versionEngine.unLoadVersion(repoId);
        }
    }

    /* 职责实现 :
        依据本 Repo 的目标形态 , 决定还原输出的根目录 .
    */
    /* 接口释意 :
        输入使用者指定的还原位置 .
    */
    /* 接口职责 :
        目录型 Repo 输出 <指定位置>/<原目录名>/ ; 文件型 Repo 输出 <指定位置>/<原文件名> .
    */
    private Path resolveOutputRoot(Path path) {
        Path fileName = targetPath.getFileName();
        String name = fileName == null ? "" : fileName.toString();
        return path.resolve(name);
    }

    /* 职责实现 :
        实现Repo承诺的 删除 自身 , 彻底停止 对于影射的仓库的维护 , 并且删除Version数据的操作
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        删除本 Repo 的全部数据 , 使其不再被维护 .
        它会触及数据库与文件系统 , 故可能抛出异常 .
    */
    public void removeSelf() throws java.sql.SQLException, java.io.IOException {
        /* 职责实现 :
            实现Repo承诺的 删除 自身 , 彻底停止 对于影射的仓库的维护 , 并且删除Version数据的操作
        */
        /* 接口职责 :
            **本接口是"伪实现"** :
            它不亲自去删除任何一行数据 , 而是先在自己身上打一个待删除的标记 ,
            再由一次持久化写回 , 让持久化层扫描到这个标记 , 真正清除本 repo 的全部数据 .
            原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
                    这个接口内部会扫描这个标记 , 如果 isRemoved=true ,
                    那么其就会将整个repo的全部数据删除掉" .
            **它不调用任何一个 Version** :
            本对象对 version 是**假持有** —— 持有的是 versionId 集合 , 而非 Version 实例 ;
            它若要逐个删除 , 就得先把每个 Version 加载进内存 , 那既昂贵 , 又违背"假持有"的设计 .
            真正的级联清除 , 由持久化层依据 repoId 一次性完成 :
            其全部 version 的元信息 , 其全部 chunk 引用关系 , 其全部自动备份设置 .
            原话 : "repo.removeSelf()不需要调用任何version" .
            **本接口只做两件事** :
            一 , 在本对象上置下待删除标记 ;
            二 , 触发一次持久化写回 , 让那个标记真正生效 .
            **它不调用任何一个 Version** , 也不加载任何一个 Version :
            本对象对 version 是假持有 , 它只有一把 versionId ;
            真正的级联清除由持久化层依据 repoId 一次性完成 .
            原话 : "repo.removeSelf()不需要调用任何version" ;
                   "整个仓库的销毁 以来的是 将每个version进行销毁" ;
                   "这是其 实现 几乎是 伪实现" .
            **持久化层的级联清除 , 依次包括** :
            一 , 该 repo 名下全部 version 的元信息记录 ;
            二 , 该 repo 的全部 chunk 引用关系 ( 表1 与表2 ) ;
            三 , 该 repo 的全部自动备份设置 ;
            四 , 该 repo 自身的记录 .
            **chunk 文件的物理删除不在其中** :
            chunk 仓库路径归 chunk 管理器独占 , 文件的删除由它执行 ,
            且必须在引用关系清除之后 , 才不会留下悬挂引用 .
            **销毁时必须一并关掉本 Repo 的 chunk 管理器** :
            它内部有一名常驻的窗口看门狗 , 若不一并关掉 ,
            那条调度线程会一直活着 , 既拖住 JVM 的退出 , 又徒然耗着资源 .
            即便如此 , 本 Repo 被销毁 , 其 chunk 机制也应当先回到空闲 :
            若此刻还开着一个窗口 , 先把它关掉 .
        */
        /* 一 , 打标记 . 本对象自此进入待删除状态 . */
        this.isRemoved = true;

        /* 二 , 让本 Repo 的 chunk 机制先回到空闲 :
           若此刻还开着一个备份窗口 , 先把它关掉 ;
           并关掉看门狗 , 使它不再巡看 . */
        chunkManager.closeWindow();
        chunkManager.close();

        /* 三 , 触发一次持久化写回 . 持久化层扫描到标记 , 便真正清除本 repo 的全部数据 :
           其名下全部 version 的元信息 , 其全部自动备份设置 , 其自身的记录 ,
           以及其全部 chunk 引用关系 ( 表1 与表2 ) .
           **chunk 物理文件的删除由 chunk 管理器编排** :
           它知道那条路径的唯一所在 , 且它把"先清引用 , 后删文件"的次序握在自己手里 ,
           上层无从犯下顺序颠倒的错误 .
           顺序反了会产生悬挂引用 —— 表里还指着某个 chunk , 文件却已被删 . */
        repository.saveRepo(this);
        chunkManager.removeWholeChunkRepo();
    }

    /* 职责实现 :
        取得本 Repo 名下全部 version 的 id .
    */
    /* 接口释意 :
        无输入 , 输出 versionId 列表的只读视图 .
    */
    /* 接口职责 :
        供外部查知本 repo 下有哪些历史版本 .
        **它是一份读取的结果 , 不是权威** :
        备份成功后版本数会增加 , 但本对象不会自动知道自己多了哪一个 ;
        权威始终在数据库 , 需要最新者时应当重新读取 .
    */
    public List<Long> getVersionIds() {
        return Collections.unmodifiableList(versionIds);
    }

    /* 职责实现 :
        暴露本 Repo 是否已被标记为待删除 .
    */
    /* 接口释意 :
        无输入 , 输出是否已标记待删除 .
    */
    /* 接口职责 :
        供外部与持久化层查知本 repo 是否已进入待删除状态 .
        该标记在 removeSelf 被调用时置下 , 在真正的数据清除完成后 ,
        持久化层会把这一行本身也一并删除 .
    */
    public boolean isRemoved() {
        return isRemoved;
    }

    /* 职责实现 :
        实现Repo承诺的 删除备份产生的指定历史版本 .
    */
    /* 接口释意 :
        输入要删除的版本 id .
    */
    /* 接口职责 :
        删除一段历史 , 并维护本 Repo 的 chunk 仓库 .
        **它分成两段 , 责任方不同** :
        一 , **删掉"这个版本"这件事 , 归 Version 自己** :
            该版本在表1 中的行 , 它的全部 File , 它的 FolderStructure ,
            以及它自身的记录 ( versionId , generateTime 等 ) ,
            都由 Version 的删除职责承担 .
            原话 : "其删除删除职责 应该更具体 , 是删除 chunkHash-versionId 和 file 以及
                    folderStruction 以及自身的 信息 versionId , generateTime 以及 等等的信息" ;
                   "version.removeSelf(); 的实现机制应该同理" .
        二 , **"还有谁需要这些 chunk"这件事 , 归本 Repo** :
            因为这要扫**整张表1** , 才知道哪些 chunk 已经没有任何版本引用 ;
            而一个版本只看得到自己那几行 , 它答不了这个问题 .
            原话 : "考虑到其真实实现 , 过程中数据一定得扫整个chunkHash-versionId表 ,
                    这样的话就让 removeSelf这个接口 触及到了 其他version的 chunkHashVersion引用表 ,
                    所以 cleanHeadlessChunk 这个职责 应该 让 repo 去做" .

        **执行次序 , 不可颠倒** :
        一 , 先令该版本自毁 , 使表1 中属于它的行消失 ;
        二 , 再扫全表 , 把因此失去全部版本引用的 chunk 判为无头 , 清掉表2 的行与磁盘上的文件 .
        反了则扫不到刚释放的 chunk , 那批文件会一直留到下一次扫描 .
        原话 : "chunkRepository的职责就是 删除 对应的chunk - version 列 ,
                并且顺便执行一次 扫描并且清除无头chunk" .

        **清无头 chunk 之所以需要两个组件配合 , 单靠其一无法完成** :
        chunk 管理器负责扫出哪些 chunk 已失去全部版本引用 , 并清掉它们在表2 中的行 ,
        以及删除磁盘上对应的 chunk 文件 ;
        本 Repo 负责**编排**这次扫描 , 并保证它与备份互斥 .
        原话 : "其边界就是 清理无头chunk单靠其一个无法完成" ;
               "chunkFileSys 持有的就是 chunk文件仓库的 增删 权限" .
        **本 Repo 不直接触碰 chunk 文件与引用表** , 这几步一律经由 chunk 管理器完成 ;
        本 Repo 决定的是"何时扫" , 而不是"怎么删" .
    */
    public void removeVersion(Long versionId) {
        /* 一 , 令该版本自毁 . 它会清除 :
           该版本在表1 中的行 , 它的全部 File , 它的 FolderStructure , 它自身的记录 .
           同时取回该版本曾占用的 chunk 哈希清单 . */
        List<String> removedChunkHashes = versionEngine.removeVersion(repoId, versionId);

        /* 二 , 把 versionId 交给本 Repo 的 chunk 管理器 ,
           清除表1 中命中该 versionId 的行 .
           **这一步与第一步同属"删掉这个版本" , 只是落在 chunk 引用维度上** . */
        try {
            chunkManager.removeCacheFresh(versionId);
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("chunk 引用清理失败: repo " + repoId, e);
        }

        /* 三 , 扫全表 , 清无头 chunk .
           这一步要问的是"哪些 chunk 已经没有任何版本要了" ,
           那只有扫整张表1 才知道 , 故归本 Repo 编排 . */
        cleanHeadlessChunk();
    }

    /* 职责实现 :
        扫描本 Repo 的 chunk 引用表 , 清除已成为无头的 chunk .
    */
    /* 接口释意 :
        无输入 , 输出本次清除了多少个 chunk .
    */
    /* 接口职责 :
        **本接口归本 Repo , 不归 chunk 管理器** :
        一次无头 chunk 扫描 , 要同时触及三样东西 :
        一 , 表1 ( chunkHash-versionId ) —— chunk 存活与否的**唯一权威** ;
        二 , 表2 ( chunkHash-intnlFileId ) —— 身份标记 ;
        三 , chunk 文件仓库 —— 物理文件 .
        这三者的原子性 , 必须在**一个**地方被守住 ;
        而那个地方必须是本 Repo , 因为只有它同时看得见这三条 .
        原话 : "这个 职责应该交给 涉及了 对于 chunkVersion引用表 ,
                历史身份标记表 , 以及chunk仓库的 数据原子性 ,
                所以交给repo 去实现这个接口比较好" .

        **它必须与备份互斥** :
        备份期间 , chunk 管理器内存里暂存着本次备份**尚未提交**的 chunk ;
        那些 chunk 在表1 中还查不到 , 此刻扫过去就会被误判成无头 ,
        连同刚写下的文件一并删掉 .
        这道闸门由 chunk 管理器自己把守 ( 它与开窗同在一个监视器上 ) ,
        故窗口开着时 , 那次扫描会被直接拒绝 .
        原话 : "这个接口本质上有一定的竞写下的一致性问题 ,
                需要后面仔细斟酌一下" .

        **本接口当前只做编排 , 不定策略** :
        一 , **是否扫** —— 交给 chunk 管理器的闸门去判 ;
        二 , **扫到什么程度** —— 目前是一次全量扫描 ;
        三 , **中途失败怎么办** —— 目前没有整批原子性的保证 ,
            可能留下删了一半的状态 ;
            要彻底解决 , 需与持久化层协调 , 用一个事务把这批删除包起来 ,
            那属后续待定之项 .
    */
    public int cleanHeadlessChunk() {
        try {
            return chunkManager.sweepHeadlessChunks();
        } catch (java.sql.SQLException | java.io.IOException e) {
            throw new IllegalStateException("无头 chunk 清理失败: repo " + repoId, e);
        }
    }
}
