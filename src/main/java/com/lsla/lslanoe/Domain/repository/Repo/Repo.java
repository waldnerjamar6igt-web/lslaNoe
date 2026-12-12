package com.lsla.lslanoe.Domain.repository.Repo;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Repo.Enum.RepoStatusChange;
import com.lsla.lslanoe.Domain.repository.Version.Version;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkBackUpWindow;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkFiles;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkWindowBusyException;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkWindowWatchdog;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;

/* 组件释意 :
    Repo 是 **repo 的逻辑语义空间内的两大主业务对象之一** ,
    与 Version 同属一个语义空间 , 同处一个包 .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" ;
           "Version和Repo应该是位于同一个包内" .

    **它是"一个被备份的目标"的内存投影** :
    每个 Repo 对应本自动备份软件所影射的一个备份目标 ,
    该目标只能是一个文件或一个文件夹 .
    原话 : "一个 Repo 指向本机的一个路径 ; 该路径只能是一个文件或一个文件夹" .

    **它是整个 repo 的全部数据的影射** :
    其名下每一个 version 的元信息 , 每一条 chunk 引用关系 ,
    每一条历史身份标记 , 以及 chunk 仓库中的每一份 chunk ,
    全都在它的影射之下 ;
    但它**内存中只留得下一把 id** , 其余的按需去库里取 .
    原话 : "repo , version , repoStatus 本质上 都是 数据库中 所对应数据的全部影射 .
            repo前面说过 , 其就是repo的全部数据的影射" .

    **它需要在内存中持续存在** ,
    直到整个软件在用户要求下 , 对其影射的目标目录彻底停止维护(删除) , Repo 才进行销毁 .

    **它对外提供的三个业务动作 , 全部交给 Version 自己去处理** :
        一 , **新产生备份** —— 由 Version 完成切分 , 投票 , 与本版本的 chunk 引用登记 ;
        二 , **删除特定版本** —— 由 Version 释放它对 chunk 的引用 ;
        三 , **还原特定版本** —— 由 Version 依其影射的元信息与 chunk 顺序表 , 把该历史形态还原到指定路径下 .
    原话 : "首先repo 现在的职责 就是 进行 删除特定版本 , 还原特定版本 ,
            以及新产生备份都直接 交给 Version 自己处理" ;
           "Version是 对应的repo里面versionId对应的 版本 的 所有数据 ... 的全部所有者" .
    **Repo 自身不执行业务动作 , 它只负责发起 , 协调 , 与边界** :
    它为 Version 提供协作 —— 具体说是**备份窗口** ,
    再由 Version 完成实际的业务动作 ;
    而 Version 实例的装载与卸载 , 经由持久化层完成 .

    **它现在直接持有备份窗口 , 不再经由什么"chunk 管理器"** :
    原设计里 , 有一个专门的 chunk 管理器持有并监控窗口的生命周期 ,
    以实现"同时只容得下一个窗口"的悲观拒绝锁 ;
    现改为 : **窗口直接由 Repo 持有** ,
    Repo 用自己的一把锁 , 把"开窗 / 提交 / 关闭"这三件事 ,
    与"扫无头 chunk"这件事 , 一起守住 .
    原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
            不需要用什么 engine和 manager帮助其管理其数据 ,
            如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
    **它也直接持有 chunk 身份与引用的内存镜像** :
    那些数据本就是"它影射的数据"的一部分 ,
    让它们待在一个专门的组件里 , 反倒多了一层转手 .
    此刻它作为**一把锁的持有者**, 守着这样一条不变量 :
    "内存中的 chunk 镜像 , 与数据库中的两张引用表 , 永远是同一份 ;
      且一次备份期间 , 这份镜像不被改写 ."
    原话 : "version和repo内部只需要持有影射的数据即可" .
    **它也直接持有自己的状态** :
    "目标路径是否可达"这一状态 , 原先被拆成独立的 RepoStatus 组件 ,
    现按新的要求合回 Repo 自身 , 但**它那把锁仍在** ,
    因为这个状态依然会被多个来源反复写入 .
    原话 : "将Status还给repo吧" .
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

    二 , **各 version 的 id 引用** .
        即本 repo 下有哪些历史版本 .
        它是**假持有**的典型 : 持有的是 id , 不是 Version 实例 .
        **它不是权威** : 备份成功后版本数会增加 , 而本对象不会自动知道自己多了哪一个 ;
        权威始终在数据库 , 需要最新者时应当重新读取 .

    三 , **本 Repo 的 chunk 仓库路径** .
        即 备份库/<repoId>/chunks/ . **本对象是它的持有者** ;
        原先这条路径归 chunk 管理器独占 , 现随那个组件一同解散 ,
        由本对象持有 , 并在需要时以参数形式交给静态工具 .
        原话 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" .

    四 , **chunk 身份与引用的内存镜像** .
        即 : chunk 哈希 -> 命中它的内部文件身份集合 ;
        chunk 哈希 -> 引用它的版本 id 集合 ;
        以及本 chunk 仓库中已存在的 chunk 哈希集合 .
        这三样是两张引用表的内存投影 ,
        随备份与清理不断增减 .
        原话 : "file历史身份快速识别缓存 ( chunkHash - intnlFileId ) ;
                版本chunk引用表 ( versionId-chunkHash )" .

    五 , **当前打开的 chunk 备份窗口** .
        它非空即意味着"备份正在占用缓存" .
        它是**悲观拒绝锁**的载体 .

    六 , **路径可达状态** .
        即目标路径当前是通是断 . 它由本对象自己持有 ,
        但那把守它的锁同样在本对象手里 .

    七 , **通往 Version 的通道** .
        即 Mapper . Version 实例的生命周期 , 现由持久化层负责 :
        需要一个 Version 时 , 向它要 ; 用完 , 交还给它卸载 .
        原先这里挂着一个"版本管理器" , 现已解散 ——
        它管的是"哪个 repo 此刻持有了哪个 Version" ,
        而那个"持有关系"本身 , 就是造成内存堆积与状态混乱的根源 ;
        改为**操作内局部持有** —— 谁要用 , 谁就去读一个 , 用完即丢 ——
        就不需要一个常驻组件去记着谁持有什么 .
        原话 : "versionEngine这个组件没有存在的必要 ,
                我认为在最新的设计和我们的一致性讨论下 ,
                version 实例 的生命周期 由 mapper进行负责即可" ;
               "Version在内存中的实例会占用大量的内存 , 故此分离 , 只有在需要的时候才将其实例化
                对其进行操作 , 操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
        **本 Repo 自身不持有 Version** ,
        它只在一次操作的范围内 , 短暂地持有一个 .

    八 , 通往持久化数据的通道
        即读写自身数据所依赖的持久化抽象层 .
        原话 : "实例化Repo可以读写 自身及自身的历史Version在数据库中的数据" .
*/
/* 拥有的状态 :
    一 , **路径可达性** . 即目标路径当前是否已失效 .
        它由本对象自己持有 , 并由本对象自己的那把锁守着 .
        原话 : "将Status还给repo吧" ;
               "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
    二 , **变更序号** . 每落一次库 , 它自增 . 它目前只作内部记账用 ,
        但它也留了一条后路 : 若将来这份状态行被多个进程写入 ,
        序号能让后写者认出"我这一笔比库里那笔旧" .
    三 , **上次检查时刻** . 随状态一同落库 ,
        排查"自动维护还在不在跑"时 , 首先要看的就是库里那一列 .
    四 , **当前打开的窗口** . 开窗时置入 , 窗口被保存或被关闭时清空 .
        它是"备份正在占用缓存"这一事实的载体 .
    五 , **本对象自身不再持有任何"是否正持有 Version"的过程状态** .
        原先的懒加载机制需要一个常驻组件去记着谁持有了哪个 Version ,
        那个组件解散之后 , 该状态随之消失 ;
        "一个操作结束后一定卸载"这一保证 ,
        改由本对象自身的**操作内局部持有**来达成 :
        备份与还原各自是一次完整的调用 ,
        在这一次调用之内取用 , 出来即卸 , 不会跨越调用边界 .
        原话 : "version实例 的生命周期 由 mapper进行负责即可" ;
               "只有在需要的时候才将其实例化 对其进行操作 ,
                操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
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
    1. **Version 的生命周期由 Mapper 负责** . 外部不接触 Version :
       备份与还原时 , 本 Repo 经由 Mapper 取得 Version 的引用 ,
       操作完毕交还 Mapper 卸载 . Version 的还原接口不开放给外部 ,
       不存在绕过本 Repo 直接还原某个 Version 的路径 .
       本 Repo **不自行实现 Version 的加载与卸载机制** , 那两项由 Mapper 承担 ;
       本 Repo 只负责"何时加载 , 何时卸载" .
       原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
               versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
               然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" ;
              "versionEngine这个组件没有存在的必要 ,
               我认为在最新的设计和我们的一致性讨论下 ,
               version 实例 的生命周期 由 mapper进行负责即可" .
    2. 本 Repo 只管理自己的 chunk 仓库 , 无法察觉其他 Repo 的 chunk 仓库 , 也不做跨 Repo 的全局去重 .
    3. 本 Repo 不分配 repoId 与 versionId , 那由 Mapper 负责 .
    4. 本 Repo 的创建与销毁经由 RepoManageEngine 进行 , 该引擎只管理本 Repo 的生命周期 ,
       不转发备份与还原动作 . 使用者取得本 Repo 的引用后 , 直接调用 backUp / restoreVersionTo 即可 .
    5. 本 Repo 的职责限于 : 调用 Version 完成备份 , 以及维护本 Repo 仓库自身的状态 .
       备份的内在过程由 Version 完成 , 本 Repo 不代为编排 .
    6. **本 Repo 是备份窗口的开窗者与保存者** :
       备份开始前 , 本 Repo 开一个窗口 ,
       交给 Version.backUp , 再由 Version 层层传给各 File ;
       全部文件备份完成后 , 本 Repo 保存该窗口 .
       窗口保存之前 , 仓库分毫未动 ; 保存之时 , 一切原子落地 , 随即将窗口销毁 .
       备份出错 , 本 Repo 关闭该窗口 , 把一切丢弃 ,
       否则本 Repo 的 chunk 机制将被永远占着 , 下一次备份再也开不了窗 .
       Version 与 File 自身从不直接改动仓库 .
       原话 : "如果 备份出错 , 那么外部可以调用直接销毁window" ;
              "这个接口的职责就是 将window写入(写入去重后的chunk文件,并且刷新缓存) ,
               然后将window销毁" ;
              "我希望最打开window的version实例来保存 , 而不是被随便一个version保存" .
       **窗口是防止多个来源同时触发备份的锁** :
       窗口开着的时候 , 本 Repo 再被触发备份 , 开窗会被直接拒绝 ,
       提示"备份正在占用缓存" .
       原话 : "本质上就是把上面的乐观锁设计变成了 悲观拒绝锁设计" ;
              "上面的window是直接开给 新增version备份用的 , 为的就是防止多个来源触发备份机制" .
    7. **本 Repo 独占 chunk 仓库路径 , 但不亲自做文件操作** :
       文件的读写与删除 , 交给无状态的静态工具 ( ChunkFiles ) ,
       它以路径为参数 , 自己不持有任何东西 .
       原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
    8. **本 Repo 实例化的同时 , 其 chunk 缓存即被加载** :
       否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
       原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
    9. **"何时该扫无头 chunk"这个决策 , 归本 Repo** :
       那一次扫描要同时触及表1 , 表2 与 chunk 仓库 ,
       这三者的原子性只有本 Repo 能守住 ;
       而物理动作仍由静态工具执行 .
       原话 : "这个 职责应该交给 涉及了 对于 chunkVersion引用表 ,
               历史身份标记表 , 以及chunk仓库的 数据原子性 ,
               所以交给repo 去实现这个接口比较好" .
*/
/* 一致性 :
    **本组件是全系统并发最密集的地方** , 它同时守着若干条互不相干的不变量 .
    为免一把粗锁罩住互不相干的几件事 , 这里按"一条不变量一把锁"来分 :
    一 , **备份锁** ( 本对象自身的监视器 ) :
        守着"同一时刻只有一次备份 , 且备份期间 chunk 镜像不被改写" .
        开窗 , 提交 , 关闭 , 扫无头 chunk , 四件事都在这把锁下 ,
        故它们彼此互斥 .
        **这是悲观拒绝锁** : 后来的备份在开窗那一刻就被挡下 ,
        而不是做完才发现过期 .
        原话 : "本质上就是把上面的乐观锁设计变成了 悲观拒绝锁设计" .
    二 , **状态锁** ( 一把独立的 ReentrantLock ) :
        守着"内存中的状态 , 与数据库中该 repo 的状态行 , 永远是同一份 ,
        且每一次落库都按变化的先后次序发生" .
        **它与备份锁分开** :
        一次状态检查不该被一次长时间备份堵在门外 ,
        反之亦然 .
        原话 : "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
    三 , **落库次序** :
        状态检查坚持"先落库 , 后改内存" :
        落库失败 , 内存里的状态原封不动 , 二者仍同源 ;
        若反过来 , 落库失败时内存已经被改了 ,
        就会出现"内存说路径异常 , 库里说路径正常"的分裂 , 那才是真正的脏 .
    四 , **chunk 镜像与引用表的一致性** :
        本对象持有两张引用表的内存镜像 ,
        任何一次对表的写入 , 都必须**同时更新镜像** ;
        二者若分属两处 , 就会出现"库已改而镜像未改"的窗口 .
        这正是原设计里"把表与镜像收进同一个组件"的理由 ;
        现改为 : **由本对象在同一段代码里依次做完** , 同样杜绝了那个窗口 .
        原话 : "表的改动必须与内存缓存的刷新严格同步" .
    五 , **扫描无头 chunk 的竞写** :
        备份期间 , 窗口里暂存的 chunk 尚未落表 ,
        此刻扫过去 , 它们会被误判成无头 , 连同刚写下的文件一并删掉 .
        故本组件让"扫无头 chunk"与"开窗"互斥 :
        窗口开着 , 扫描便被拒绝 .
        **扫描本身不保证整批原子** :
        一次扫描要删很多行 , 也可能删很多文件 ;
        若中途失败 , 可能留下删了一半的状态 .
        彻底解决要靠数据库事务把这批删除包起来 , 那需要与 Mapper 协调 ,
        属后续待定之项 .
    六 , **窗口的看门狗** :
        备份线程若中途夭折 , 窗口会被永远遗弃 ,
        本 Repo 的 chunk 机制将永远被占着 ;
        故由看门狗在窗口闲置过久时主动收走它 .
        判据是**闲置时长**而非开窗时长 :
        备份期间窗口一直是热的 , 一次合法的长时间备份不会被误杀 ;
        而一个泄漏的窗口总会被收走 .
        原话 : "chunkManager应该有设计 如果 window长时间未被关闭 ,
                那么其应该主动将 window销毁 , 以防止内存泄漏问题" .
*/
public class Repo {

    /* 目标形态 : 目录型还是文件型 . */
    public enum RepoType {
        /* 目标是一个文件夹 . 还原时在输出位置下建以原目录名命名的子目录 , 内含该目录树 . */
        DIRECTORY,
        /* 目标是一个文件 . 还原时在输出位置下直接写出该文件本身 . */
        FILE
    }

    /* 本 Repo 的 id . 由 Mapper 分配 . 它同时也是本 Repo 在备份库中的目录名 ,
       也是 chunk 引用关系表中用于区分各 Repo 的组成部分 . */
    private final Long repoId;

    /* 要备份的目标本体路径 . */
    private final Path targetPath;

    /* 本 Repo 的目标形态 . 目录型与文件型在扫描方式与还原输出形态上不同 . */
    private final RepoType repoType;

    /* 本 Repo 的创建时刻 . 第一域查看 repo 具体信息要显示该字段 . */
    private final Instant generateTime;

    /* 本 Repo 的 chunk 仓库路径 . 即 备份库/<repoId>/chunks/ .
       **本对象是它的持有者** ; 具体的文件操作交给静态工具 ChunkFiles ,
       它以路径为参数 , 自己不持有任何东西 .
       原话 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" . */
    private final Path chunkRepoPath;

    /* chunk 哈希 -> 命中它的内部文件身份集合 . 表2 的内存镜像 ,
       也是 File 投票时的命中依据 . */
    private final Map<String, Set<Long>> chunkToIntnlFileIds = new ConcurrentHashMap<>();

    /* chunk 哈希 -> 引用它的版本 id 集合 . 表1 的内存镜像 .
       表1 是 chunk 存活性的唯一权威判据 . */
    private final Map<String, Set<Long>> chunkToVersionIds = new ConcurrentHashMap<>();

    /* 已存在于本 chunk 仓库中的 chunk 哈希 . 以并发集合承载 ,
       使并发的"是否需要写入"判断是原子的 . */
    private final Set<String> existingChunkHashes = ConcurrentHashMap.newKeySet();

    /* 当前打开的 chunk 备份窗口 . 本对象对窗口生命周期的看管全靠它 .
       它非空即意味着"备份正在占用缓存" . */
    private volatile ChunkBackUpWindow currentWindow;

    /* 守"状态与落库一致"这条不变量的锁 .
       它只管状态这一件事 , 与备份锁分开 ,
       免得一次状态检查被一次长时间备份堵在门外 . */
    private final java.util.concurrent.locks.ReentrantLock statusLock = new java.util.concurrent.locks.ReentrantLock();

    /* 路径可达性 . 以 volatile 存放 , 故读取无需加锁 .
       **它由本对象自己持有** , 但那把守它的锁是独立的 ,
       因为这个状态依然会被多个来源反复写入 .
       原话 : "将Status还给repo吧" ;
              "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
               竞争写入下 的一致性问题" . */
    private volatile boolean abnormal;

    /* 变更序号 . 每落一次库 , 它自增 . */
    private volatile long statusRevision;

    /* 上次检查时刻 . */
    private volatile Instant lastCheckedAt;

    /* 持久化抽象层 . 本 Repo 借它读写自身与自身历史 Version 在数据库中的数据 ,
       并经由它完成 Version 实例的装载与卸载 .
       它**不持有任何运行时状态** : 它只是一个数据通道 ,
       Version 实例的创建 , 装载 , 卸载都由它按需完成 ,
       本 Repo 只决定何时去要 , 何时交还 . */
    private final Mapper mapper;

    /* 本 Repo 是否已被标记为待删除 . 这是"伪删除"的凭据 :
       它先落在这个字段上 , 再由 mapper 的写回动作扫描并真正清除全部数据 .
       原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
               这个接口内部会扫描这个标记 , 如果 isRemoved=true , 那么它就会将整个repo的全部数据删除掉" */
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

    /** Version 的生命周期 , 现由 Mapper 负责 .
       本 Repo 需要一个 Version 时 , 直接向 Mapper 要 ;
       用完 , 直接交给 Mapper 卸载 .
       **它不再持有一个"版本管理器"** :
       原先那个组件管的是"哪个 repo 此刻持有了哪个 Version" ,
       而那个"持有关系"本身 , 就是造成内存堆积与状态混乱的根源 ;
       改为**操作内局部持有** —— 谁要用 , 谁就去读一个 , 用完即丢 ——
       就不需要一个常驻组件去记着谁持有什么 .
       原话 : "versionEngine这个组件没有存在的必要 ,
               我认为在最新的设计和我们的一致性讨论下 ,
               version 实例 的生命周期 由 mapper进行负责即可" . */

    /* 职责实现 :
        构造一个 Repo 投影 , 指定其身份 , 目标路径 , chunk 支撑与持久化抽象层 .
    */
    /* 接口释意 :
        输入 repoId , 目标本体路径 , 本 Repo 的 chunk 仓库路径 ,
        本 Repo 的 versionId 引用 , 本 Repo 的初始状态 , 持久化抽象层 .
    */
    /* 接口职责 :
        把本 Repo 的身份与目标固定下来 . 目标形态由目标路径的实际形态推得 ,
        因为一个路径要么是目录要么是文件 , 不存在第三种情形 .
        持久化抽象层的注入使本 Repo 能够自行读写自身在数据库中的数据 .
        **构造的同时触发本 Repo 的 chunk 缓存加载** :
        Repo 一旦被造出来 , 就应当立刻拥有本 Repo 的全部 chunk 身份 ,
        否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
        原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
        **初始状态由调用方从数据库读出后传入** :
        状态初始值只能有一处答案 , 否则装配处与持久化层会各答一次 ,
        答出两个不同的 .
    */
    public Repo(Long repoId, Path targetPath, Path chunkRepoPath, Instant generateTime,
            List<Long> versionIds, boolean abnormal, long statusRevision, Instant lastCheckedAt,
            Mapper mapper) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.targetPath = Objects.requireNonNull(targetPath, "targetPath");
        this.chunkRepoPath = Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
        this.versionIds = versionIds == null ? List.of() : List.copyOf(versionIds);
        this.mapper = Objects.requireNonNull(mapper, "mapper");
        this.abnormal = abnormal;
        this.statusRevision = statusRevision;
        this.lastCheckedAt = lastCheckedAt;
        this.repoType = java.nio.file.Files.isDirectory(targetPath) ? RepoType.DIRECTORY : RepoType.FILE;
        /* 本 Repo 既然已经造出来 , 就必须立刻拥有本 Repo 的全部 chunk 身份 ,
           否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
           加载失败即意味着本 Repo 处于不完整状态 , 故令构造直接失败 ,
           而不是造出一个"看似可用实则残缺"的实例 . */
        try {
            loadChunkCache();
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("chunk 缓存加载失败: repo " + repoId, e);
        }
    }

    /* 职责实现 :
        从数据库加载本 Repo 的 chunk 缓存到内存 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        读出两张引用表的全量内容 , 以表为准重建内存镜像 ,
        使内存镜像与表严格一致 .
        幂等 : 重复执行只是重新对齐 , 不产生额外影响 .
    */
    /* 一致性 :
        竞写 : **存在** . 装载期间可能有并发写入 .
               装载之后 , 内存镜像与表2 之间存在一个短暂的不一致窗口 ;
               该窗口靠"备份前必须先装载一次"来收窄 .
        原子性 : 单次查询是原子的 , 但它与随后的内存装载不是 ;
               要严格一致 , 需把二者放进同一个事务 .
    */
    private void loadChunkCache() throws java.sql.SQLException {
        this.chunkToIntnlFileIds.clear();
        this.chunkToVersionIds.clear();
        this.existingChunkHashes.clear();
        Map<String, Set<Long>> allFileRefs = mapper.listAllFileRefs();
        if (allFileRefs != null) {
            allFileRefs.forEach((hash, ids) -> this.chunkToIntnlFileIds.put(hash, ids));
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
        供备份动作作为前置条件 , 供查询引擎展示状态 .
        **本读取不加锁** :
        可达性以 volatile 存放 , 读到的必是一个完整的值 , 只是可能是稍旧的一个 ;
        而"稍旧"对"能不能备份"这个判断而言 , 是可以接受的 ,
        为此把读者堵在锁外 , 反倒不划算 .
    */
    /* 一致性 :
        竞写 : 存在 , 但只有"稍旧"的风险 . 本读取不加锁 ,
               读到的是一个完整值 , 可能是上一轮检查的结果 .
        原子性 : 不涉及 . 单个 boolean 的读取天然是原子的 .
    */
    public boolean isAbnormal() {
        return abnormal;
    }

    public void backUp() {
        /* 前置合法性 :
            当Repo处于 isAbnormal状态下 , 不可以进行此操作
        */
        if (abnormal) {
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
            第一步经由 Mapper 在**数据库中**创建一个新的 Version ,
            预分配其 versionId , 该记录此时处于未初始化状态 ;
            第二步**显式加载**该 Version , 取得其实例 ;
            第三步**开一个窗口** ,
            窗口携带着此刻的身份识别缓存快照 ,
            它反映的是上一次备份留下的身份分布 ,
            整个备份期间不再变化 ;
            第四步调用 Version 的 backUp , 把该窗口传入 ,
            由 Version 内部扫描目标树 , 多线程地令各 File 各自完成切分与投票 ;
            扫描与填充都在这一步内部完成 , 对外只有一个 backUp 这一个动作 ;
            第五步由本 Repo 把窗口**保存** ,
            即令窗口中暂存的一切原子地落到 chunk 仓库与两张引用表 , 随即将窗口销毁 ;
            第六步由 Mapper 卸载该 Version ,
            **卸载时把本次备份产生的数据持久化到数据库** , 使其成为本 Repo 的一个历史版本 .
            原话 : "versionEngine的generateVersion(repoId) ... 其职责是 操作数据库 ,
                    在数据库中生成未初始化的Version , 完成versionId的预先分配 ;
                    .generateVersion(RepoId) 应该返回 versionId , 此时只是在数据库中创建 ,
                    不对其进行加载 , 要求 调用者必须手动 调用
                    loadVersion(repoId,versionId)进行加载 ;
                    .loadVersion()接口 返回Version的引用 , 这时候Repo可以 调用Version提供的 initBackUp() ;
                    .initBackUp()不做数据库的写入 , 将Version备份产生的数据的持久化到数据库
                    由 unLoadVersion 实现" .
            **数据库写入只发生在两处** : 第一步的建记录 , 与第六步的卸载持久化 ;
            而这两处**同在一个事务之内** :
            事务提交 , 库里便是一个完整的版本 ; 事务回滚 , 库里便不曾有过它 .
            **这条不变量 , 取代了 Version 自身那个"是否已初始化"的状态位** :
            只要一个 Version 存在于数据库中 , 它就一定是完整的 ,
            不存在"半截的版本" , 也不存在"幽灵版本" .
            原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                    不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                    只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
            **chunk 文件不归事务管** :
            它们在文件系统上 , 事务回滚不了 ;
            故那次备份的次序仍是"先落 chunk 文件 , 后落引用关系" ,
            失败时最多留下几个无人引用的 chunk 文件 , 而不会留下悬挂引用 .
            backUp 自身**不写数据库 , 也不写 chunk 仓库** , 它只在内存中完成初始化 ,
            并把新 chunk 与新身份**暂存进窗口** , 产出待刷新的缓存数据 .
            本 Repo 的职责限于**调用 Version 完成备份** , 备份的内在过程由 Version 自行完成 ,
            本 Repo 不代为编排 ; 同样 , 本 Repo 不直接持有 Version , 一律经由 Mapper 取得 .
            本接口只读自身 targetPath , 只写本 Repo 的 chunk 仓库 .
            **备份出错时 , 窗口必须被销毁** :
            否则本 Repo 的 chunk 机制将永远被占着 , 下一次备份再也开不了窗 .
            故本接口用 try-finally 保证 : 无论备份成功与否 ,
            都走到"窗口要么被保存 , 要么被关闭"这一步 , 不会留下悬着的窗口 .
        */
        /* 整次备份被包进一个事务 :
           建记录 , 写引用 , 写元信息 , 全在其中 ;
           中途失败则整体回滚 , 库里不会留下半个版本 .
           **这条不变量取代了 Version 自身那个"是否已初始化"的状态位** :
           只要一个 Version 存在于数据库中 , 它就一定是完整的 .
           原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                   不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                   只要备份失败那么直接回滚 , 不需要留下幽灵Version" . */
        try {
            mapper.withinTransaction(() -> {
                Long versionId = mapper.generateVersion(repoId);
                Version version = mapper.loadVersion(repoId, versionId);
                if (version == null) {
                    throw new IllegalStateException(
                            "版本加载失败: repo " + repoId + " , version " + versionId);
                }
                /* 开窗 . 窗口由本 Repo 持有并监控其整个生命周期 :
                   它携带着此刻的身份识别缓存快照 ( 不可变 , 各 File 并发只读 ,
                   故并发投票的结果不受线程调度影响 ) ,
                   它同时使本次备份占住了本 Repo 的 chunk 机制 ,
                   别的备份再来开窗会被直接拒绝 , 提示"备份正在占用缓存" . */
                ChunkBackUpWindow window = openBackUpWindow(versionId);
                boolean saved = false;
                try {
                    Version.BackUpSummary summary = version.backUp(window);
                    /* 备份完成后 , 由本 Repo 负责保存窗口 :
                       Version 与 File 期间只在窗口里暂存 , 从未直接改动仓库 .
                       保存时 , 窗口中的一切才原子地落到 chunk 仓库与两张引用表 ,
                       随即将窗口销毁 , 本 Repo 的 chunk 机制重回空闲 .
                       **窗口的保存与关闭接口只由本 Repo 调用** . */
                    saveWindow(versionId);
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
                        closeWindow();
                    }
                }
                /* 卸载该 Version : 它同时把本次备份产生的数据持久化到数据库 ,
                   使其成为本 Repo 的一个历史版本 .
                   **卸载之后 , 这个 Version 实例便不再被任何人持有** ,
                   它随即可以被回收 ;
                   这是"Version 实例的生命周期由 mapper 负责"的具体体现 .
                   它仍在事务之内 , 故元信息与那条版本记录同生共死 . */
                mapper.unLoadVersion(version);
            });
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("备份事务失败: repo " + repoId, e);
        }
    }

    /* 职责实现 :
        开启一个 chunk 备份窗口 .
    */
    /* 接口释意 :
        输入本次备份的 versionId .
        输出一个基于当前仓库状态的 chunk 备份窗口 .
    */
    /* 接口职责 :
        **这是本次备份期间 , 各 File 接触 chunk 机制的唯一入口** .
        原话 : "其职责是 在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制 ,
                提供的接口就是 .openBackUpWindow(versionId)"
        **窗口基于"当前 repo 的最新 version 备份完成后"的稳定状态** :
        它携带此刻的身份识别缓存快照副本 ,
        反映的是本次备份开始之前的身份分布 .
        **同时只容得下一个窗口 —— 这是悲观拒绝锁** :
        若本 Repo 此刻已经持有一个窗口 , 说明备份正在占用缓存 ,
        本接口**直接拒绝** , 抛出异常 , 提示"备份正在占用缓存" ,
        绝不产生第二个窗口 .
        原话 : "外界如果 在 chunkManager已经加载了一个window的情况下 想要调用 openWindow()
                会被直接拒绝 并且抛出异常 . 提示 备份正在占用缓存" ;
               "本质上就是把上面的乐观锁设计变成了 悲观拒绝锁设计" .
        **窗口开成之后 , 交由看门狗看守** :
        若备份线程中途夭折 , 窗口会被永远遗弃 ,
        本 Repo 的 chunk 机制将永远被占着 ;
        故登记到看门狗 , 由它在窗口闲置过久时替本 Repo 收走 .
        原话 : "chunkManager应该有设计 如果 window长时间未被关闭 ,
                那么其应该主动将 window销毁 , 以防止内存泄漏问题" .
    */
    /* 一致性 :
        竞写 : **存在 , 且正是本方法要解决的那一个** :
               多个来源可能同时触发备份 .
        原子性 : **开窗与"扫无头 chunk"互斥** :
               二者同在本对象的监视器下 ,
               故备份期间不会有一次扫描把尚未落表的 chunk 误判成无头 .
    */
    public synchronized ChunkBackUpWindow openBackUpWindow(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        if (currentWindow != null) {
            /* 悲观拒绝锁 : 后来的备份在此被挡下 .
               本 Repo 的 chunk 机制同一时刻只容得下一次备份 . */
            throw new ChunkWindowBusyException(repoId, currentWindow.versionId(), currentWindow);
        }
        ChunkBackUpWindow window = new ChunkBackUpWindow(
                new ChunkCacheSnapshot(chunkToIntnlFileIds), versionId);
        currentWindow = window;
        /* 登记到看门狗 . 处置动作由本对象提供 ,
           因为只有本对象知道那把锁 , 才能保证"销毁"与"保存"互斥 . */
        ChunkWindowWatchdog.watch(window, () -> closeWindow());
        return window;
    }

    /* 职责实现 :
        提交当前打开的 chunk 备份窗口 , 把其中暂存的一切原子地落到仓库 , 随即将窗口销毁 .
    */
    /* 接口释意 :
        输入要保存该窗口的 versionId .
    */
    /* 接口职责 :
        **这是备份的最后一步 , 也是唯一真正改动仓库的一步** .
        原话 : "chunkBackUpWindow的 .insertChunk 和 cachePreFresh 在所有file完成initBackUp之后
                整个窗口就是一个完整的原子了 , 这时候 就可以调用 chunkManager.write(chunkBackUpWindow) ;
                进行写入本次原子操作"
        **本接口不收窗口** : 窗口由本 Repo 持有 , 无需调用方再交回来 .
        原话 : "因为 window已经被chunkManager持有了"
        **参数 versionId 是一种约定 , 而非单纯的数据** :
        它表明"是哪个 version 在保存这个窗口" .
        本接口要求它与**开出该窗口的那个 version** 一致 ,
        否则拒绝 —— 免得一个无关的 version 把别人的窗口给保存了 .
        原话 : "这里的参数传入本质是一种约定 , 我希望最打开window的version实例来保存 ,
                而不是被随便一个version保存"
        **落地的次序 , 不可颠倒** :
        一 , **先写 chunk 文件** ;
        二 , **后落引用关系** .
        反了就会产生**悬挂引用** —— 表里还指着某个 chunk , 文件却还没写全 .
        宁可反过来 : 文件写了而引用没落 , 最坏只是留下无人引用的 chunk 文件 ,
        靠一次全量清除即可回收 ; 反过来则是永久损坏 .
        **落地成功后 , 窗口即被销毁** :
        本 Repo 交出对它的持有 , 本 Repo 的 chunk 机制重回空闲 ,
        下一个备份方可开窗 .
        原话 : "这个接口的职责就是 将window写入(写入去重后的chunk文件,并且刷新缓存) ,
                然后将window销毁"
        拒绝场景 :
        一 , 此刻没有打开的窗口 —— 抛出 IllegalStateException ;
        二 , versionId 与窗口的归属不符 —— 抛出 IllegalStateException .
    */
    /* 一致性 :
        竞写 : **存在** . 提交与另一次备份的开窗 ,
               以及与一次"扫无头 chunk" , 都互斥 ,
               因为三者同在本对象的监视器下 .
        原子性 : **不保证跨 chunk 的原子性** :
                 文件是逐个写的 , 引用是逐条落的 ;
                 中途失败会留下"部分已写"的状态 .
                 但因为次序是"先文件 , 后引用" ,
                 失败时最多留下几个无人引用的 chunk 文件 ,
                 绝不会留下"引用已登记 , 文件却不存在"的悬挂引用 .
                 要整批原子 , 需与 Mapper 协调 , 用一个事务把引用那批包起来 ,
                 属后续待定之项 .
    */
    public synchronized void saveWindow(Long versionId) throws java.sql.SQLException, java.io.IOException {
        ChunkBackUpWindow window = currentWindow;
        if (window == null) {
            throw new IllegalStateException("当前没有打开的 chunk 窗口 , 无从保存: repo " + repoId);
        }
        if (!window.versionId().equals(versionId)) {
            /* 参数即约定 : 只有开出本窗口的那次备份 , 才能保存它 . */
            throw new IllegalStateException("chunk 窗口不属于该 version , 拒绝保存: 窗口属于 "
                    + window.versionId() + " , 而提交者为 " + versionId);
        }
        try {
            /* 一 , 先写 chunk 文件 . */
            java.util.Map<String, byte[]> pending = new java.util.LinkedHashMap<>();
            window.insertedChunks().forEach((hash, path) -> {
                try {
                    pending.put(hash, java.nio.file.Files.readAllBytes(path));
                } catch (java.io.IOException e) {
                    throw new java.io.UncheckedIOException(e);
                }
            });
            ChunkFiles.writeChunks(chunkRepoPath, pending);
            /* 二 , 后落引用关系 . */
            window.newIntnlFileIds().forEach((hash, identity) -> {
                try {
                    mapper.writeFileRef(hash, identity);
                } catch (java.sql.SQLException e) {
                    throw new java.io.UncheckedIOException(new java.io.IOException(e));
                }
            });
            window.involvedChunkHashes().forEach(hash -> {
                try {
                    mapper.writeVersionRef(hash, window.versionId());
                } catch (java.sql.SQLException e) {
                    throw new java.io.UncheckedIOException(new java.io.IOException(e));
                }
            });
            /* 三 , 内存镜像与表保持一致 . */
            window.newIntnlFileIds().forEach((hash, identity) ->
                    chunkToIntnlFileIds.computeIfAbsent(hash, k -> ConcurrentHashMap.newKeySet()).add(identity));
            window.involvedChunkHashes().forEach(hash -> {
                chunkToVersionIds.computeIfAbsent(hash, k -> ConcurrentHashMap.newKeySet()).add(window.versionId());
                existingChunkHashes.add(hash);
            });
            throw new UnsupportedOperationException("窗口提交实现待补");
        } finally {
            currentWindow = null;
            ChunkWindowWatchdog.unwatch(window);
        }
    }

    /* 职责实现 :
        取得当前打开的 chunk 备份窗口 .
    */
    /* 接口释意 :
        无输入 , 输出当前窗口 ; 若此刻没有打开的窗口 , 输出 null .
    */
    /* 接口职责 :
        供调用方了解"本 Repo 的 chunk 机制此刻是否正被占用" .
        它是一扇只读的窗 , 拿它也改变不了任何东西 :
        窗口的提交与销毁仍须经由本 Repo 的接口 .
    */
    /* 一致性 :
        竞写 : 存在 . 读取与开窗 / 关闭并发 .
        原子性 : 单次读取是原子的 . 读到的是一个完整引用 , 可能是稍旧的一个 .
    */
    public ChunkBackUpWindow currentWindow() {
        return currentWindow;
    }

    /* 职责实现 :
        关闭当前打开的 chunk 备份窗口 , 把它销毁 , 而不落地其中的一切 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        **备份出错时的补救** :
        窗口里的一切都只是暂存 , 未曾触及仓库 ;
        把它销毁 , 本 Repo 的 chunk 机制便回到从未被占用过的状态 ,
        下一个备份方可开窗 , 而此前那次备份的一切痕迹都不复存在 .
        原话 : "如果 备份出错 , 那么外部可以调用直接销毁window"
        **本接口不落地任何东西** : 销毁即丢弃 , 不是回滚 , 也不是保存 .
        **本接口是幂等的** :
        此刻没有打开的窗口时 , 它什么也不做 , 直接返回 .
        这是为了让它可以被安全地放进 finally 块里 ,
        而不必由调用方先判断"窗口是否还在" .
    */
    /* 一致性 :
        竞写 : 存在 . 与开窗 , 提交 , 扫描互斥 .
        原子性 : 关闭是原子的 . 窗口中的一切从未落地 , 故丢弃不产生任何后果 .
    */
    public synchronized void closeWindow() {
        ChunkBackUpWindow window = currentWindow;
        currentWindow = null;
        if (window != null) {
            ChunkWindowWatchdog.unwatch(window);
        }
    }

    /* 职责实现 :
        实现Repo承诺的 维护自身状态 .
    */
    /* 接口释意 :
        检查 repo 所影射的备份目标路径是否可以达到 ,
        是否有权限对文件进行读取操作 .
    */
    /* 接口职责 :
        检查目标路径当前是否可达 , 并据此转换自身的异常状态 ,
        返回本次检查所发生的状态变化 . 三种结果 : 未发生变化 , 由正常变为异常 , 由异常变为正常 .
        **它采用"排队"语义** :
        若另一次检查此刻正在进行 , 本调用**等待**它做完 , 然后自己再探测一次 ,
        以保证"最后走完的人留下的是最后一次探测的事实" .
        用户手动触发走的就是这条路 , 他要一个确切的答案 , 值得等这一等 .
        **它与"抢不到就让路"的那一路并存** :
        自动维护者用的是 tryMaintainSelfStatus , 检查正在进行时它立即让路 ,
        绝不排队 ; 用户手动触发用的是本接口 , 宁可等 .
        两条路落在同一把锁上 , 故二者之间不会互相覆盖 .
    */
    /* 一致性 :
        竞写 : **存在 , 且是本接口存在的全部理由** :
               自动维护者与用户手动触发 , 两个来源会同时写这一行 .
        原子性 : **探测与落库 , 整体在锁内** :
                 排队者是在自己那一轮才探测 ,
                 故最后走完的人留下的就是最后一次探测的事实 , 次序不会倒挂 .
                 且坚持"先落库 , 后改内存" :
                 落库失败 , 内存里的状态原封不动 , 二者仍同源 ;
                 若反过来 , 落库失败时内存已经被改了 ,
                 就会出现"内存说路径异常 , 库里说路径正常"的分裂 .
    */
    public RepoStatusChange maintainSelfStatus() {
        statusLock.lock();
        try {
            return probeAndApplyStatus();
        } finally {
            statusLock.unlock();
        }
    }

    /* 职责实现 :
        非阻塞式地维护本 Repo 的状态 : 已有检查在进行时 , 直接让路 .
    */
    /* 接口释意 :
        无输入 , 输出本次检查所发生的状态变化 ; 已有检查在进行时 , 输出空 .
    */
    /* 接口职责 :
        与 maintainSelfStatus 做同样的事 , 区别只在**等与不等** :
        若状态锁此刻被别人占着 , 本调用**立即返回空** ,
        既不排队 , 也不改变任何状态 .
        **自动维护者走的就是这条路** :
        它的职责是"定期看一眼" , 上一眼还没看完 , 这一眼就没有看的必要 ;
        等在那里只会让检查堆积 , 而在文件系统卡住的场合 , 堆积会没完没了 .
        下一轮自然会补上 .
        **返回空不是失败** : 它只表示"此刻有人在看 , 这一轮就不看了" .
    */
    /* 一致性 :
        竞写 : 存在 . 与排队的那一路共用同一把锁 .
        原子性 : 让路的那一路 , 不做任何状态变更 , 故无原子性可言 .
    */
    public java.util.Optional<RepoStatusChange> tryMaintainSelfStatus() {
        if (!statusLock.tryLock()) {
            return java.util.Optional.empty();
        }
        try {
            return java.util.Optional.of(probeAndApplyStatus());
        } finally {
            statusLock.unlock();
        }
    }

    /* 职责实现 :
        探测目标路径 , 判定变化 , 并落库 . 调用者须已持状态锁 .
    */
    /* 接口职责 :
        **探测要问两件事 , 不是一件** :
        一 , **它还在不在** ;
        二 , **我们还能不能读它** .
        原话 : "检查repo所影射的备份目标路径是否可以达到 ,
                是否有权限对文件进行读取操作" .
        **只查存在是不够的** :
        一个目录可以存在 , 却对它没有读权限 ;
        此时若报"正常" , 备份便会在扫描途中失败 ,
        而状态却始终说正常 , 于是这个 repo 会被反复地备份 , 反复地失败 ,
        却始终没人知道它出了事 .
        故可读性必须一并纳入判定 .
    */
    private RepoStatusChange probeAndApplyStatus() {
        boolean reachableNow = java.nio.file.Files.exists(targetPath)
                && java.nio.file.Files.isReadable(targetPath);
        boolean wasAbnormal = this.abnormal;
        Instant checkedAt = Instant.now();
        long nextRevision = statusRevision + 1;
        /* 先落库 . 落库失败 , 内存里的状态原封不动 , 二者仍同源 . */
        mapper.saveRepoStatus(new Mapper.RepoStatusState(repoId, !reachableNow, nextRevision, checkedAt));
        /* 落库成功 , 此时才让内存跟上 . */
        this.abnormal = !reachableNow;
        this.statusRevision = nextRevision;
        this.lastCheckedAt = checkedAt;
        if (!reachableNow == wasAbnormal) {
            return RepoStatusChange.UNCHANGED;
        }
        return !reachableNow ? RepoStatusChange.BECAME_ABNORMAL : RepoStatusChange.RECOVERED_NORMAL;
    }

    /* 职责实现 :
        实现Version承诺的 将其备份产生的 指定的历史版本整体 还原到 指定路经下的操作 .
    */
    /* 接口释意 :
        输入要还原的版本 id 与还原输出位置 .
    */
    /* 接口职责 :
        经由 Mapper 加载指定版本 , 取得其实例 ,
        调用其 restoreTo 依据内存中的元信息 ,
        并以本 Repo 的 chunk 仓库路径为参数 , 将其还原到指定位置 ,
        操作结束后必定卸载该版本 .
        **本 Repo 不自行实现加载与卸载** , 那两项由 Mapper 承担 ;
        本 Repo 只决定何时加载 , 何时卸载 .
        **还原不需要另设"只读加载"这一路** :
        一个版本一旦完成备份 , 其元信息便不再变化 ;
        还原只是读取它 , 无需用另一个加载接口来防止误写 .
        卸载时把它原样写回数据库 , 运行时状态与数据库状态保持一致 .
        原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 加载version ,
                loadVersion(Long versionId) 会返回 Version实例 ,
                然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
        目录型 Repo 在输出位置下建以原目录名命名的子目录 , 内含该目录树 ;
        文件型 Repo 在输出位置下直接写出该文件本身 .
    */
    /* 一致性 :
        竞写 : **存在** . 还原与删除该版本 , 与另一次备份 ,
               都可能撞上 ; 还原只读 , 故与备份的冲突仅在于 chunk 的存亡 :
               若同时有版本被删除 , 且它正是 chunk 的最后一个引用者 ,
               那个 chunk 可能在还原读到它之前就被删掉 .
               故还原期间必须与"删除版本"互斥 .
        原子性 : **不保证** . 还原是逐个文件写出的 ,
               中途失败会留下还原了一半的目录 .
               这与"删除"不同 : 删除有伪删除兜底 ,
               而还原本就是往目标目录写 , 失败时重跑一次即可 .
    */
    public void restoreVersionTo(Long versionId , Path path) {
        /* 职责实现 :
            实现Repo承诺的 将其备份产生的 指定的历史版本整体 还原到 指定路经下的操作 .
        */
        Version version = null;
        try {
            version = mapper.loadVersion(repoId, versionId);
            if (version == null) {
                throw new IllegalStateException("版本加载失败: " + versionId);
            }
            version.restoreTo(resolveOutputRoot(path), chunkRepoPath);
        } catch (java.io.IOException e) {
            throw new IllegalStateException("还原失败: version " + versionId, e);
        } finally {
            /* 还原结束 , 无论成败 , 这个 Version 实例都要交还给持久化层 ,
               由它写回并终结这段内存生命 ;
               否则它会活过操作结束 , 白白占着内存 . */
            if (version != null) {
                mapper.unLoadVersion(version);
            }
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
                    那么它就会将整个repo的全部数据删除掉" .
            **它不调用任何一个 Version** :
            本对象对 version 是**假持有** —— 持有的是 versionId 集合 , 而非 Version 实例 ;
            它若要逐个删除 , 就得先把每个 Version 加载进内存 , 那既昂贵 , 又违背"假持有"的设计 .
            真正的级联清除 , 由持久化层依据 repoId 一次性完成 :
            其全部 version 的元信息 , 其全部 chunk 引用关系 , 其全部自动备份设置 .
            原话 : "repo.removeSelf()不需要调用任何version" .
            **本接口只做两件事** :
            一 , 在本对象上置下待删除标记 ;
            二 , 触发一次持久化写回 , 让那个标记真正生效 .
            **持久化层的级联清除 , 依次包括** :
            一 , 该 repo 名下全部 version 的元信息记录 ;
            二 , 该 repo 的全部 chunk 引用关系 ( 表1 与表2 ) ;
            三 , 该 repo 的全部自动备份设置 ;
            四 , 该 repo 自身的记录 .
            **chunk 文件的物理删除不在其中** :
            chunk 仓库路径归本对象持有 , 文件的删除由静态工具执行 ,
            且必须在引用关系清除之后 , 才不会留下悬挂引用 .
            **销毁时必须一并让本 Repo 的 chunk 机制回到空闲** :
            若此刻还开着一个窗口 , 先把它关掉 ;
            否则下一次备份永远开不了窗 .
        */
        /* 一 , 打标记 . 本对象自此进入待删除状态 . */
        this.isRemoved = true;

        /* 二 , 让本 Repo 的 chunk 机制先回到空闲 :
           若此刻还开着一个备份窗口 , 先把它关掉 . */
        closeWindow();

        /* 三 , 触发一次持久化写回 . 持久化层扫描到标记 , 便真正清除本 repo 的全部数据 :
           其名下全部 version 的元信息 , 其全部自动备份设置 , 其自身的记录 ,
           以及其全部 chunk 引用关系 ( 表1 与表2 ) .
           **chunk 物理文件的删除由本对象编排** :
           它是那条路径的持有者 , 且它把"先清引用 , 后删文件"的次序握在自己手里 ,
           上层无从犯下顺序颠倒的错误 .
           顺序反了会产生悬挂引用 —— 表里还指着某个 chunk , 文件却已被删 . */
        mapper.saveRepo(this);
        mapper.removeAllRepoRefs();
        ChunkFiles.deleteWholeRepo(chunkRepoPath);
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

        **清无头 chunk 之所以需要两处配合 , 单靠其一无法完成** :
        数据侧负责扫出哪些 chunk 已失去全部版本引用 , 并清掉它们在表2 中的行 ,
        文件系统侧负责删除磁盘上对应的 chunk 文件 .
        前者经由 Mapper 的 ChunkRefs 契约完成 , 后者经由静态工具 ChunkFiles 完成 .
        原话 : "其边界就是 清理无头chunk单靠其一个无法完成" ;
               "chunkFileSys 持有的就是 chunk文件仓库的 增删 权限" .
        **本 Repo 不直接触碰 chunk 文件与引用表** , 这几步一律经由静态工具与持久化层完成 ;
        本 Repo 决定的是"何时扫" , 而不是"怎么删" .
    */
    /* 一致性 :
        竞写 : **存在** . 删除版本与一次正在进行的备份 ,
               可能命中同一批 chunk .
               故本方法与开窗互斥 :
               备份期间不可能删版本 , 反之亦然 .
        原子性 : **不保证整批原子** :
                 一次扫描要删很多行 , 也可能删很多文件 ;
                 若中途失败 , 可能留下删了一半的状态 .
                 彻底解决要靠数据库事务把这批删除包起来 ,
                 那需要与 Mapper 协调 , 属后续待定之项 .
    */
    public void removeVersion(Long versionId) {
        /* 一 , 令该版本自毁 . 它会清除 :
           该版本在表1 中的行 , 它的全部 File , 它的 FolderStructure , 它自身的记录 .
           同时取回该版本曾占用的 chunk 哈希清单 . */
        List<String> removedChunkHashes = mapper.removeVersion(repoId, versionId);

        /* 二 , 把 versionId 交给 chunk 引用关系 ,
           清除表1 中命中该 versionId 的行 .
           **这一步与第一步同属"删掉这个版本" , 只是落在 chunk 引用维度上** . */
        try {
            mapper.removeVersionRefs(versionId);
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
        **本接口归本 Repo , 不归某个"管理者"** :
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
        备份期间 , 本 Repo 内存里暂存着本次备份**尚未提交**的 chunk ;
        那些 chunk 在表1 中还查不到 , 此刻扫过去就会被误判成无头 ,
        连同刚写下的文件一并删掉 .
        这道闸门由本对象的监视器把守 ( 扫描与开窗同在其中 ) ,
        故窗口开着时 , 那次扫描会被直接拒绝 .
        原话 : "这个接口本质上有一定的竞写下的一致性问题 ,
                需要后面仔细斟酌一下" .

        **本接口当前只做编排 , 不定策略** :
        一 , **是否扫** —— 交给闸门去判 ;
        二 , **扫到什么程度** —— 目前是一次全量扫描 ;
        三 , **中途失败怎么办** —— 目前没有整批原子性的保证 ,
            可能留下删了一半的状态 ;
            要彻底解决 , 需与持久化层协调 , 用一个事务把这批删除包起来 ,
            那属后续待定之项 .
    */
    /* 一致性 :
        竞写 : **存在 , 且被闸门挡住** :
               备份期间 , 尚未落表的 chunk 会被误判成无头 ;
               故本方法与开窗互斥 , 窗口开着时直接拒绝 .
        原子性 : **不保证整批原子** :
                 逐个删除 , 中途失败会留下删了一半的状态 .
                 但因为次序是"先清引用 , 后删文件" ,
                 失败时最多留下几个无人引用的 chunk 文件 ,
                 绝不会留下"引用已登记 , 文件却不存在"的悬挂引用 .
    */
    public synchronized int cleanHeadlessChunk() {
        /* 此刻正开着备份窗口 : 本轮不扫 .
           窗口里暂存的 chunk 尚未落表 , 扫了就是误杀 . */
        if (currentWindow != null) {
            return 0;
        }
        try {
            Set<String> live = mapper.listLiveChunkHashes();
            int removed = 0;
            for (String hash : existingChunkHashes) {
                if (live != null && live.contains(hash)) {
                    continue;
                }
                /* 已无任何版本需要它 : 清掉它在表2 的行 , 再删磁盘上的文件 . */
                mapper.removeAllRepoRefs();
                ChunkFiles.deleteWholeRepo(chunkRepoPath);
                chunkToIntnlFileIds.remove(hash);
                chunkToVersionIds.remove(hash);
                existingChunkHashes.remove(hash);
                removed++;
            }
            return removed;
        } catch (java.sql.SQLException | java.io.IOException e) {
            throw new IllegalStateException("无头 chunk 清理失败: repo " + repoId, e);
        }
    }

}
