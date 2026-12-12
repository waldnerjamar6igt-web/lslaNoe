package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.Repo.Repo;
import com.lsla.lslanoe.Domain.repository.Version.Version;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkRefs;

import java.nio.file.Path;
import java.util.List;

/* 组件释意 :
    mapper 组件 , 是操作关系型数据库的抽象层 .
    原话 : "repository组件 是操作关系型数据库的抽象层 , 职责是 在repo和version创建时候 ,
            先提供接口在数据库中创建对象(实际上就是分配Id和相应的存储结构) ,
            在软件启动时 从数据库中获取repo , 在 需要还原时 从数据库中 获得version(主要是文件结构和文件meta data) ,
            提供repo和version的刷新一致性接口 用以维持当前运行时repo 和version 的数据和状态 与 数据库中的状态一致 ,
            对于 autoBackUper 提供储存 每个repo的自动备份间隔时间 和 刷新一致性 .
            设计上 关系型数据库 只管 可以被字段化的部分 , 备份产生的 数据文件 并不在其职责范围内 , 数据库只是持有其路径引用 .
            由repo和version运行时对象 管理 其目标路径文件和历史版本文件 ." .
    **它由 repository 改名为 mapper** :
    "repository" 这个词已被用作**整个大包**的名字 ( 装着 Repo 与 Version 两个业务包 ,
    以及它们共同依赖的公共件 ) , 若这一层抽象仍叫 repository , 便与包名同名 ,
    徒增阅读时的分辨成本 ;
    而"mapper" 恰当地表达了它做的事 : 把内存中的对象映射到关系型数据库的行 ,
    以及反向读回 . 这是 MyBatis 一类的工具早已用熟的名字 .
    原话 : "Repository作为一个大包 其 内部有 Repo , Version 这两个包 ,
            原来的repository 也就是操作数据库的抽象层现在叫做mapper即可" .

    它不是一个独立的业务部件 , 而是 **RepoManageEngine 与 Repo 共同依赖的下级组件** :
        一方面 , RepoManageEngine 借它创建 repo ( 分配 repoId 与存储结构 ) 与销毁 repo ;
        另一方面 , Repo 借它读写自身与自身历史版本在数据库中的数据 .
    因此它不独立对使用者暴露 , 只被上述二者依赖 .

    **它是操作数据的抽象工具 , 不是业务决策者** :
    它只回答"数据在数据库里是什么样 , 怎么写进去 , 怎么读出来" ,
    不回答"这份数据该不该存在 , 该由谁持有 , 该在什么状态下存在" .
    原话 : "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
            version的创建必须通过versionEngine进行" .
    **但那个 VersionEngine 现已解散** , 见下文 .
    **但 Version 实例的生命周期 , 现在由本组件负责** :
    原先有一个专门的 VersionEngine 组件管这件事 ,
    现已解散 , 因为它所做的事 , 拆开来只有三件 :
    一 , **在数据库里建一条 Version 记录** —— 这本就是本组件的事 ;
    二 , **把数据库里的 Version 读成内存里的实例** —— 也是本组件的事 ;
    三 , **把内存里的实例写回数据库 , 并结束它的内存生命周期** —— 还是本组件的事 .
    三件全是"数据进 , 数据出" , 没有一件需要另立一个组件 ;
    而另立组件的代价 , 是 Version 的引用要在好几处之间转手 ,
    反而把"谁持有 Version"这件事弄复杂 .
    原话 : "versionEngine这个组件没有存在的必要 ,
            我认为在最新的设计和我们的一致性讨论下 ,
            version 实例 的生命周期 由 mapper进行负责即可" .
    **"一个 repo 至多持有一个 Version"这条约束 , 也随之瓦解** :
    它原本要防的是"内存里堆积着多个版本 , 内存吃不消 , 且状态容易乱" ;
    现改为**操作内局部持有** —— 谁要用 Version , 谁就去读一个 ,
    用完立刻写回并丢掉 ;
    这样内存里同时存在的 Version , 最多就是当前正在操作的那几个 ,
    而不是一个 repo 长期挂着的那一个 ;
    且"用完即丢"这件事 , 由 Repo 的 try-finally 保证 ,
    不需要一个常驻组件去记着谁持有什么 .
    原话 : "Version在内存中的实例会占用大量的内存 , 故此分离 , 只有在需要的时候才将其实例化
            对其进行操作 , 操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
    **它同时承载 chunk 引用关系表的操作** :
    这两张表 ( 表1 chunkHash-versionId , 表2 chunkHash-intnlFileId ) 原先由
    一个只被 chunk 管理器调用的内部件掌管 ;
    现改为 : **表的操作归 Mapper** , 它以 ChunkRefs 契约的形式暴露 ,
    而内存中的镜像则归 Repo 自身持有 .
    原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
            不需要用什么 engine和 manager帮助其管理其数据" .
*/
/* 影射的数据 :
    本组件自身不持有业务数据 , 只持有数据库连接等基础设施 . 业务数据在数据库中 .
*/
/* 拥有的状态 :
    无 ( 除数据库自身状态外 , 本组件不维护任何运行时业务状态 ) .
*/
/* 职责和边界 :
    1. 在 repo 创建时分配 Id 与相应的存储结构 .
    2. 在软件启动时从数据库中获取全部 repo .
    3. 在需要还原时从数据库中获得 version ( 主要是文件夹结构 , 文件metaData 与 chunk顺序表 ) .
    4. 提供 repo 与 version 的刷新一致性接口 .
    5. 为 autoBackUper 储存每个 repo 的自动备份间隔时间并提供刷新一致性 .
    6. 提供 chunk 引用关系表 ( 表1 与 表2 ) 的读写 .
    7. **负责 Version 实例的完整生命周期** : 创建 , 加载 , 卸载 , 删除 .
    边界 :
    1. 只管可以被字段化的部分 ( repoId , versionId , 文件夹结构 , 文件和文件夹的 metaData ,
       路径引用 , 自动备份间隔等 ) ; 备份产生的数据文件本身不在其职责范围内 , 只持有路径引用 .
    2. 不管理目标路径文件和历史版本文件 — 那是 Repo 与 Version 运行时对象的职责 .
    3. 不执行备份 , 不维护路径状态 , 不持有 autoBackUpSwitch .
    4. 不负责系统日志 .
    5. **本组件是"伪删除"的执行者** :
       上层对象 ( Repo / Version ) 的删除接口 , 本身不删任何一行 ,
       只在内存中打一个待删除标记 , 再由本组件的一次写回扫描该标记 ,
       真正完成清除 .
       原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
               这个接口内部会扫描这个标记 , 如果 isRemoved=true ,
               那么它就会将整个repo的全部数据删除掉" ;
              "version.removeSelf(); 的实现机制应该同理" .
       **这样安排的好处** :
       删除与随后的落库 , 落在同一次持久化往返里 ,
       上层不必操心"标记打在哪一行 , 谁来扫它 , 扫到之后做什么" .
    6. **本组件把 repo 的元数据与它的状态分作两行** :
       一 , repo 的元数据行 ( targetPath , generateTime , versionIds ) ;
       二 , repo 的状态行 ( 是否异常 , 变更序号 , 上次检查时刻 ) .
       之所以分行 , 是因为二者是**两条不同的不变量** ,
       各有自己的触发时机 ; 若共处一行 , 两次写回就会互相覆盖 ,
       后写的那一次把前一次顺手抹掉 .
       状态行只由 Repo 写 , 元数据行也只由 Repo 写 , 但它们互不干涉 .
       原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
               因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
               竞争写入下 的一致性问题" .
    7. **本组件负责 Version 实例的完整生命周期** :
       一 , **创建** ( generateVersion ) : 在数据库中建立一条 Version 记录 ,
           预分配其 versionId , 并写入该 Repo 的备份目标路径 ;
           **只落库 , 不加载** .
       二 , **加载** ( loadVersion ) : 把数据库中的 Version 读成内存里的实例 ,
           连同其文件夹结构 , 文件元信息与 chunk 顺序表一并取出 , 返回其引用 .
       三 , **卸载** ( unLoadVersion ) : 把内存中 Version 的全部状态写回数据库 ,
           随后该实例的内存生命周期即告结束 .
       四 , **删除** ( removeVersion ) : 把该 Version 在数据库中的全部元信息清除 ,
           使其不再是一个历史版本 .
       **这四件事全是"数据进 , 数据出" , 没有一件需要另立组件** ;
       而 Version 的引用也不必在好几个组件之间转手 .
       原话 : "versionEngine这个组件没有存在的必要 ,
               我认为在最新的设计和我们的一致性讨论下 ,
               version 实例 的生命周期 由 mapper进行负责即可" .
       **本组件不组装 Version 对象 , 也不决定其状态** :
       它只负责数据的进出 ;
       一个 Version 该不该被备份 , 该不该被还原 , 该不该被删 ,
       那些是 Repo 与 Version 自身的事 .
*/
/* 一致性 :
    **本组件是全系统持久化一致性的最终落点** , 它的一举一动都落在竞写的射程之内 .
    一 , **它不提供跨多次调用的原子性** :
        一次备份要写很多东西 ( 版本元信息 , 若干文件 , 若干 chunk 引用 ) ,
        若分多次调用 , 中途失败就会留下半成品 .
        解决办法有二 : 其一 , 由调用方把这些调用包进一个事务 ;
        其二 , **改变次序 , 使中间态无害** .
        本设计取的是第二条 :
        **先落 chunk 文件 , 后落引用关系** ,
        这样即使中途失败 , 最多留下几个无人引用的 chunk 文件 ,
        靠一次全量清除即可回收 , 而不会留下"引用已登记 , 文件却不存在"的悬挂引用 .
        原话 : "反了就会产生悬挂引用 —— 表里还指着某个 chunk , 文件却已被删 .
                宁可反过来 : 先删文件后清引用 , 最坏只是留下指向已删文件的引用 ,
                那还能靠一次全量清除修复 ; 反过来则是永久损坏" .
    二 , **它不提供乐观锁 , 也不提供悲观锁** :
        它只如实执行单条语句 , 不做并发裁决 ;
        那些裁决留在上层 —— 因为只有上层知道"这次改动该跟什么互斥" .
    三 , **伪删除标记的扫描 , 本身就是一次并发点** :
        扫描标记并执行级联清除 , 与另一次并发的写回 ,
        若落在同一批行上 , 后者会把前者的清除覆盖掉 ,
        或者前者把后者的数据删掉 ;
        故这一段必须在一个事务里 , 且该事务要与并发写回互斥 .
        当前尚未实现 , 属后续待办 .
    四 , **chunk 引用表按 repoId 分区** :
        两个 repo 对同一 chunk 哈希的引用 , 是两行 , 互不干涉 ;
        这使得"删除一个版本 , 只清它自己那几行"成为可能 ,
        也使得"哪些 chunk 失去了全部引用"这个问题 , 可以在单个 repo 的范围内回答 .
        原话 : "每个Repo只能和管理维护 自身的 chunk仓库 , 无法察觉到其他repo的chunk仓库 ,
                所以在设计数据库的时 , 应当把 repoId作为 主键" .
    五 , **本组件现在负责 Version 的生命周期 , 这带来一条新的竞写** :
        "加载一个版本"与"删除同一个版本"可能并发 .
        加载侧会读出一个正在被删除的版本的半截数据 ;
        删除侧若先落库 , 随后的卸载还会把已删的版本又写回来 .
        故这两件事必须互斥 ,
        而裁决的那把锁 , 在 Repo 手里 ——
        本组件只负责数据的进出 , 不负责决定何时该进出 .
        原话 : "versionEngine这个组件没有存在的必要 ,
                我认为在最新的设计和我们的一致性讨论下 ,
                version 实例 的生命周期 由 mapper进行负责即可" .
    六 , **"一个 repo 至多持有一个 Version"这条约束 , 已不复存在** :
        原先它要防的是"内存里堆积着多个版本 , 内存吃不消" ;
        现改为**操作内局部持有** —— 谁要用 , 谁就来读一个 , 用完即丢 ;
        这样内存里同时存在的 Version , 最多就是当前正在操作的那几个 .
        代价是 : **本组件不再持有任何运行期状态** ,
        它是纯粹的数据通道 ;
        好处是 : 不再需要一个组件去记着"谁持有了什么" ,
        也就不会有"持有关系"与"真实状态"走偏的可能 .
        原话 : "Version在内存中的实例会占用大量的内存 , 故此分离 , 只有在需要的时候才将其实例化
                对其进行操作 , 操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
*/
public interface Mapper extends ChunkRefs {

    /* 职责实现 :
        实现Mapper承诺的 在 repo 创建时 , 先在数据库中创建对象(实际上就是分配Id和相应的存储结构) .
    */
    /* 接口释意 :
        输入备份目标本体路径 .
    */
    /* 接口职责 :
        为新 repo 分配 repoId , 在备份库中建立以其命名的专属文件夹 ,
        构造出持有该 id 与目标路径的 Repo 并返回 .
        本方法由 RepoManageEngine 在创建 repo 时调用 .
        **装配契约** : 实现本方法时 , 需为该 repo 装配好它的全部协作对象 :
        一 , **ChunkRefs** , 即 chunk 引用关系表的读写契约 ,
            该 repo 的两张引用表都带 repoId , 故读写天然限定在本 repo 范围内 ;
        二 , **该 repo 的 chunk 仓库路径** , 它归 Repo 持有 ;
        三 , 上述二者与该 repo 的 id , 一并注入 Repo .
        **原先这里还装配着一个 VersionEngine** ,
        但那个组件已解散 —— Version 的生命周期本组件自己就管 ,
        无需另装一个 .
        **chunk 仓库路径由本组件转交 , 但不归本组件持有** :
        它归 Repo 独占 , 本组件只是把那条路径告诉 Repo ,
        此后一切读写都由 Repo 以参数形式发起 .
        原话 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" .
        原话 : "所以Version的创建过程 应该先调用Version version = repository.generateVersion(Long RepoId) .
        将repoId传入 , 然后其传出已经分配Id但是还为初始化的Version对象 , 然后 repo.backUp(version) ;
        将version传入 , 由Repo的backUp方法内部将其初始化和填充数据 . 然后 repository.save(version)" .
    */
    /* 一致性 :
        竞写 : **存在** . 两个创建请求可能同时分配 repoId .
               分配必须由数据库的序列或唯一约束来保证 , 不能靠"先查最大值再加一" .
        原子性 : 单条插入是原子的 . 建目录与插入行是两件事 ,
               须**先建目录 , 后插行** : 反了会留下一个没有目录的 repo 行 .
    */
    Repo generateRepo(Path targetPath);

    /* 职责实现 :
        实现Mapper承诺的 在 version 创建时 , 先在数据库中创建对象(实际上就是分配Id和相应的存储结构) .
    */
    /* 接口释意 :
        输入所属的 repoId .
    */
    /* 接口职责 :
        为新 version 在数据库中建立记录并分配其 versionId ,
        **并把该 Repo 的 targetPath 一并写入这条记录** ,
        并**返回新分配的 versionId** ,
        其数据本体目录为 备份库/<repoId>/<versionId>/ .
        **它不返回 Version 实例** :
        因为它只落库 , 不加载 ;
        调用者拿着这个 versionId , 再显式调用 loadVersion 才拿得到实例 .
        原话 : ".generateVersion(RepoId) 应该返回 versionId ,
                此时只是在数据库中创建 , 不对其进行加载 ,
                要求 调用者必须手动 调用 loadVersion(repoId,versionId)进行加载" .
        **本方法只落库 , 不加载** :
        它返回 versionId , 调用者必须**手动**调用 loadVersion(repoId, versionId) 才能取得实例 .
        原话 : ".generateVersion(RepoId) 应该返回 versionId ,
                此时versionEngine只是在数据库中创建 , 不对其进行加载 ,
                要求 调用者必须手动 调用 VersionEngine.loadVersion(repoId,versionId)进行加载" .
        **它把该 Repo 的 targetPath 一并写入这条记录** ,
        所以 Version.initBackUp() 这个接口 不需要传入参数 .
        原话 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分 ,
                所以 version.initBackUp() 这个接口 不需要传入参数" .
        **目标路径在此时写入 , 而不是在备份那一刻才查** :
        一个版本备份的是哪棵树 , 自其诞生起就是确定的事实 ;
        写入之后 , 版本记录自初生起便是完整的 ,
        备份动作也不必再去回查它 .
        本组件在此只提供"建记录 + 分配 id + 写入 targetPath"这一项底层操作 ,
        它不组装 Version 对象 , 也不决定 Version 的后续状态 ,
        更不知道它将被如何使用 .
    */
    /* 一致性 :
        竞写 : **存在** . versionId 的分配必须由数据库保证唯一 .
        原子性 : 单条插入是原子的 .
    */
    Long generateVersion(Long repoId);

    /* 职责实现 :
        实现Mapper承诺的 在软件启动时从数据库中获取repo .
    */
    /* 接口释意 :
        无输入 , 输出数据库中的全部 repo .
    */
    /* 接口职责 :
        每个返回的 repo 都是系统所管理的某一个 repo 的独立投影 , 而不是全部 repo 的汇总 .
        本方法由 RepoManageEngine 在软件启动时调用 .
    */
    /* 一致性 :
        竞写 : **存在** . 读取期间可能有并发写入 .
               启动时的这一次读取 , 撞上写入的概率极低 ,
               但若真撞上 , 读到的可能是一个刚刚被删除的 repo ;
               这由上层在读到 isRemoved 时跳过 .
        原子性 : 单次查询是原子的 . 全量读取不是 ,
               故读到的是"一个时刻的各 repo" , 未必是同一时刻的全貌 .
    */
    List<Repo> loadRepos();

    /* 职责实现 :
        实现Mapper承诺的 在需要还原时从数据库中获得version .
    */
    /* 接口释意 :
        输入所属 repoId 与要获取的 versionId .
    */
    /* 接口职责 :
        取出该 version 的文件夹结构 , 每个文件的 metaData 与 chunk 顺序表 ,
        构造出已持有这些元信息的 Version 实例并返回 , 使其在内存中具备还原能力 .
        元信息以 FolderStructure 与 File 的形式承载 , 二者都是 Version 的子组件 .
        元信息的组装由 Version 自身完成 , 本组件只负责读出数据 .
        失败场景 : 该 versionId 在数据库中不存在时 , 抛出运行时异常 , 不返回 null .
        **本方法是取得 Version 实例的唯一途径** :
        generateVersion 只在数据库中创建 , 不加载 ;
        必须由调用方显式调用本接口 .
        原话 : "要求 调用者必须手动 调用 VersionEngine.loadVersion(repoId,versionId)进行加载 ,
                .loadVersion()接口 返回Version的引用 , 这时候Repo可以 调用Version提供的 initBackUp()" .
    */
    /* 一致性 :
        竞写 : **存在** . 该版本可能正被另一个线程删除 .
               上层必须保证"加载"与"删除"互斥 ,
               否则会读到一个正在被删除的版本的半截数据 .
        原子性 : **一次读取一个版本的全貌 , 应当是一个事务** ,
               否则文件夹结构与文件列表可能来自两个不同的时刻 .
    */
    Version loadVersion(Long repoId, Long versionId);

    /* 职责实现 :
        实现Mapper承诺的 提供repo和version的刷新一致性接口 .
    */
    /* 接口释意 :
        输入已被 Repo 备份填充的 version .
    */
    /* 接口职责 :
        把该 version 备份产生的一切数据持久化到数据库 :
        一 , 该版本的文件夹结构 ;
        二 , 全部文件的基本信息 ( 相对路径 , 大小 , 修改时间 , 权限 , 属主属组 ) ;
        三 , 每个文件的历史身份 ( fileId 与 intnlFileId ) ;
        四 , 每个文件的 chunk 哈希顺序表 .
        使运行时状态与数据库状态保持一致 .
        **Version 的备份动作 ( initBackUp ) 自身不写数据库** ,
        备份产生的数据统一在卸载时落库 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 versionEngine.unLoadVersion(repoId) 实现" .
    */
    /* 一致性 :
        竞写 : **存在** . 两个不同的版本可以同时被卸载 ,
               各写各的行 , 互不干涉 ;
               同一个版本被两次卸载 , 则是重复写 , 后者覆盖前者 , 无害 .
        原子性 : **一次版本落库 , 应当是一个事务** :
               它要写文件夹结构 , 写全部文件 , 写身份 ;
               中途失败会留下"文件夹结构已写 , 文件没写"的版本 ,
               而该版本看起来是完整的 , 还原时才会发现文件缺失 .
               故这一批写必须同生共死 .
    */
    void saveVersion(Version version);

    /* 职责实现 :
        把一个 Version 的全部状态写回数据库 , 并结束它的内存生命周期 .
    */
    /* 接口释意 :
        输入要卸载的 Version .
    */
    /* 接口职责 :
        **这是 Version 内存生命的终点** :
        把该版本在内存中的全部内容 ——
        文件夹结构 , 全部文件的基本信息 , 文件的历史身份 , chunk 哈希顺序表 ——
        一并写回数据库 , 随后调用方即可丢掉这个实例 .
        原话 : "操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
        **它与 saveVersion 是同一件事 , 只是站在生命周期的两端** :
        saveVersion 是"写入数据" , 本方法是"写完并收尾" ;
        二者其实可以合并 , 但分开更表意 :
        一次备份的落库 , 与一次普通操作的收尾 , 是同一类动作 .
        **它与"删除版本"是两回事** :
        卸载只是把这个版本的当前状态写回去 ;
        删除则要让它不再是一个历史版本 ;
        若该版本已被标记为待删除 , 本方法在写回之外 ,
        还要真正清除它的元信息 , 那是"伪删除"的落笔处 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
        **它不负责 chunk 引用关系的清理** :
        那属于 Repo 经 ChunkRefs 完成 .
    */
    /* 一致性 :
        竞写 : **存在** . 卸载与"删除该版本"可能并发 ;
               若删除先落库 , 卸载会把已删的版本又写回来 .
               故二者必须互斥 .
        原子性 : **一次卸载 , 即一次版本落库 , 应当是一个事务** :
                 它要写文件夹结构 , 写全部文件 , 写身份 ;
                 中途失败会留下"文件夹结构已写 , 文件没写"的版本 ,
                 而该版本看起来是完整的 , 还原时才会发现文件缺失 .
                 故这一批写必须同生共死 .
    */
    void unLoadVersion(Version version);

    /* 职责实现 :
        查询某个 version 引用到的全部 chunk 哈希 .
    */
    /* 接口释意 :
        输入所属的 repoId 与 versionId .
    */
    /* 接口职责 :
        读出该 version 在 chunk 引用关系表1 中所占的全部 chunk 哈希 ,
        即"这个版本需要哪些 chunk" .
        供版本删除动作使用 : 版本被删除后 , 它所占的那些 chunk 引用行即被清除 ,
        而其中已无任何版本引用的 chunk 便成为无头 chunk , 需另行清理 .
        本方法只查询 , 不做任何删除 .
    */
    /* 一致性 :
        竞写 : **存在** . 查询期间可能有并发写入 .
               但它只在删除动作中用于"先取清单 , 后清引用" ,
               两者之间若有新版本建立引用 , 那个 chunk 便不会被误判为无头 ;
               少清一个 , 只是留个垃圾 , 下次扫描会收走 .
               故这里的陈旧读是安全的 .
        原子性 : 单次查询是原子的 .
    */
    List<String> listChunkHashesOfVersion(Long repoId, Long versionId);

    /* 职责实现 :
        删除一个 version 在数据库中的记录 .
    */
    /* 接口释意 :
        输入所属 repoId 与要删除的 versionId .
    */
    /* 接口职责 :
        把该 version 的元信息记录从数据库中移除 , 使其不再是一个历史版本 ,
        并**返回**该版本曾占用的 chunk 哈希清单 .
        原话 : "version被通过 versionEngine删除的时候 , 也应该传出 参数 versionId ,
                参数被传入 .removeCacheFresh() 里面 , 这个接口就 进行 维护 chunkHash - versionId ,
                也就是清除有对应的versionId的那些列" .
        **它清除的是元信息 , 不含 chunk 引用关系** :
        后者由 ChunkRefs 承担 , 且必须**先删表1 中该版本的行** ,
        再据此判断哪些 chunk 失去了全部版本引用 .
        原话 : "其删除删除职责 应该更具体 , 是删除 chunkHash-versionId 和 file 以及
                folderStruction 以及自身的 信息 versionId , generateTime 以及 等等的信息 ,
                而不包括 删除 chunk 文件" .
        **本方法承载的是"伪删除"** :
        真正的元信息清除 , 由一次写回动作 ( refreshVersion ) 扫描待删除标记后完成 ,
        使删除与随后的落库 , 落在同一次持久化往返里 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
        **它返回那份清单 , 是因为删引用与判无头是两步** :
        删引用只需知道"哪些行属于这个 versionId" ;
        而"这些 chunk 是否已无人需要" , 要扫**整张表1** 才答得出来 ;
        故调用方拿着这份清单去清引用 , 再另行发起那一次全表扫描 .
    */
    /* 一致性 :
        竞写 : 存在 . 上层必须保证删除与备份互斥 .
        原子性 : 删除该版本的全部元信息 , 应当是一个事务 ,
               否则会留下"文件夹结构已删 , 文件还在"的版本 .
    */
    List<String> removeVersion(Long repoId, Long versionId);


    /* 职责实现 :
        把一个 repo 的当前状态写回数据库 , 并在其已被标记待删除时 , 真正清除其全部数据 .
    */
    /* 接口释意 :
        输入运行时 repo .
    */
    /* 接口职责 :
        **本接口是"伪删除"的落笔处** :
        Repo.removeSelf() 只在内存中打一个标记 , 再调用本接口 ;
        本接口在写回标记之外 , 还要扫描该标记 ,
        若其已被置上 , 便把该 repo 的**全部**数据一并清除 :
        一 , 其名下全部 version 的元信息记录 ;
        二 , 其全部 chunk 引用关系 ;
        三 , 其全部自动备份设置 ;
        四 , 其自身的记录 .
        原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
                这个接口内部会扫描这个标记 , 如果 isRemoved=true ,
                那么它就会将整个repo的全部数据删除掉" .
        **清除 chunk 引用关系与删除 chunk 物理文件 , 须由调用方另行安排** :
        本组件不持有 chunk 仓库路径 , 也不认识 chunk .
        故本接口负责数据库一侧 , 物理一侧由调用方另行安排 ;
        两者必须**先引用后文件** , 否则会产生悬挂引用 .
        **它同时承担 repo 的刷新一致性** :
        把该 repo 的当前状态 ( 包括其路径可达状态 , 其 version 引用 ) 写回数据库 ,
        维持运行时与数据库一致 .
        它取代了旧的 refreshRepo —— 二者本就是同一个动作 ,
        合并为一份 , 避免两份写回逻辑各自漂移 .
        **它不负责写回路径可达状态** :
        那一项归 Repo 独占 , 与本接口是**两条不同的不变量** ,
        各有自己的触发时机 ;
        若共处一行 , 两次写回就会互相覆盖 , 后写的那次把前一次顺手抹掉 .
    */
    /* 一致性 :
        竞写 : **存在** . 状态检查与元数据写回可能并发 ,
               两者各写各的那一行 , 互不干涉 ;
               但"扫描待删除标记并级联清除"这一段 ,
               与另一次并发的写回撞上 , 就可能互相覆盖 .
               故级联清除必须在一个事务里完成 .
        原子性 : **级联清除必须是一个事务** :
               删一半的 repo , 比没删更糟 .
    */
    void saveRepo(Repo repo);

    /* 职责实现 :
        读出一个 repo 的路径可达状态 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供 Repo 在实例化时 , 把该 repo 的初始状态读出来 .
        该 repo 从未被检查过时 , 返回 null .
    */
    /* 一致性 :
        竞写 : 存在 . 单次查询是原子的 .
        原子性 : 单次查询是原子的 .
    */
    RepoStatusState loadRepoStatus(Long repoId);

    /* 职责实现 :
        把一个 repo 的路径可达状态写回数据库 .
    */
    /* 接口释意 :
        输入运行时 repo 状态 .
    */
    /* 接口职责 :
        写回 Repo 所持有的那一行 .
        **该行独立于 repo 的元数据行 , 单独成行** :
        "保存 repo 元数据"与"更新路径状态"是**两条不同的不变量** ,
        各有自己的触发时机 ;
        若二者共处一行 , 两次写回就会互相覆盖 , 后写的那次把前一次顺手抹掉 ,
        这就是丢失更新 .
        原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
                因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
        **该行只由 Repo 写** , 别的组件连碰都不碰 ,
        于是这一行上的并发问题 , 收敛在 Repo 内部一把锁里 .
    */
    /* 一致性 :
        竞写 : **存在 , 且是本方法存在的全部理由** :
               自动维护者与用户手动触发 ,
               两个来源会同时写这一行 .
               该行由 Repo 内部一把锁守 ,
               且写入是"先落库 , 后改内存" , 失败时二者仍同源 .
        原子性 : 单行写入是原子的 .
    */
    void saveRepoStatus(RepoStatusState state);

    /* 职责实现 :
        删除一个 repo 在数据库中的记录 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        把该 repo 的记录从数据库中移除 , 使其不再是一个被维护的仓库 .
        **本方法只管 repo 自身的记录** :
        其名下 version 的元信息 , 其 chunk 引用关系 , 其自动备份设置 ,
        皆由 saveRepo 在扫描到待删除标记时一并清除 ;
        其 chunk 物理文件 , 由调用方另行安排 .
        原话 : "整个repo的全部数据删除掉" .
    */
    /* 一致性 :
        竞写 : 存在 .
        原子性 : 单行删除是原子的 .
    */
    void removeRepo(Long repoId);

    /* 职责实现 :
        读取一个 repo 是否已被标记为待删除 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供持久化层自身的级联删除 , 以及外部的查询 ,
        得知该 repo 是否已进入待删除状态 .
        该标记是"伪删除"的凭据 : 它先落在行上 , 再由一次写回动作真正触发级联清除 .
    */
    /* 一致性 :
        竞写 : 存在 . 单次查询是原子的 .
        原子性 : 单次查询是原子的 .
    */
    boolean isRepoRemoved(Long repoId);

    /* 职责实现 :
        读取一个 version 是否已被标记为待删除 .
    */
    /* 接口释意 :
        输入所属 repoId 与 versionId .
    */
    /* 接口职责 :
        同 isRepoRemoved , 是"伪删除"的凭据 :
        version 先把待删除标记写在行上 , 再由一次写回动作真正触发其元信息的清除 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
    */
    /* 一致性 :
        竞写 : 存在 . 单次查询是原子的 .
        原子性 : 单次查询是原子的 .
    */
    boolean isVersionRemoved(Long repoId, Long versionId);

    /* 职责实现 :
        实现Mapper承诺的 version 的刷新一致性 .
    */
    /* 接口释意 :
        输入运行时 version .
    */
    /* 接口职责 :
        把该 version 的当前内存状态写回数据库 .
        **本方法同时是"销毁 version"的落笔处** :
        若该 version 已被标记为待删除 , 本方法在写回标记之外 ,
        还要把该 version 的元信息记录真正清除 , 使其不再是一个历史版本 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
        **它不负责 chunk 引用关系的清理** :
        那由 Repo 经 ChunkRefs 完成 .
    */
    /* 一致性 :
        竞写 : 存在 . 同一个 version 被两次写回 , 后者覆盖前者 , 无害 .
        原子性 : 单个 version 的元信息写回 , 应当是一个事务 .
    */
    void refreshVersion(Version version);

    /* 职责实现 :
        实现Mapper承诺的 为 autoBackUper 储存每个repo的自动备份间隔时间 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        读出该 repo 的自动备份状态 ; 不存在时返回 null .
    */
    /* 一致性 :
        竞写 : 存在 . 自动备份器与用户都可能改这一行 .
        原子性 : 单次查询是原子的 .
    */
    AutoBackupState loadAutoBackupState(Long repoId);

    /* 职责实现 :
        实现Mapper承诺的 为 autoBackUper 提供自动备份状态的刷新一致性 .
    */
    /* 接口释意 :
        输入运行时自动备份状态 .
    */
    /* 接口职责 :
        把该自动备份状态写回数据库 .
    */
    /* 一致性 :
        竞写 : **存在** . 自动备份器在推进"下次备份时刻" ,
               用户也可能手动改间隔 .
               两者写同一行 , 后者覆盖前者 ;
               覆盖掉"下次备份时刻"最坏只是多备份一次或晚备份一次 , 无害 .
        原子性 : 单行写入是原子的 .
    */
    void saveAutoBackupState(AutoBackupState state);

    /* 职责实现 :
        取得指定 repo 的全部版本 id .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供上层判断某版本是否存在 , 以及统计该 repo 的版本数量 .
    */
    /* 一致性 :
        竞写 : 存在 . 读取期间可能有并发增删 .
        原子性 : 单次查询是原子的 .
    */
    List<Long> listVersionIds(Long repoId);

    /* 组件释意 :
        一个 repo 的路径可达状态 , 在数据库中对应的那一行 .
        它**单独成行** , 不与 repo 的元数据混在一处 ,
        理由见 saveRepoStatus .
    */
    /* 影射的数据 :
        1. repoId : 所属 repo , 亦是本行的主键 .
        2. abnormal : 目标路径当前是否已失效 .
        3. revision : 变更序号 , 每落一次库自增 . 用于识别陈旧写入 .
        4. lastCheckedAt : 上次检查时刻 .
    */
    /* 拥有的状态 :
        无 . 这是一个不可变的行 .
    */
    /* 职责和边界 :
        1. 只承载 Repo 所需的状态字段 .
        2. 边界 : 不含 repo 的元数据 ( targetPath , generateTime , versionIds ) ,
           那些归 saveRepo .
        3. 边界 : 不含 chunk 相关字段 , 不含 Version 相关字段 .
    */
    record RepoStatusState(Long repoId, boolean abnormal, long revision,
                           java.time.Instant lastCheckedAt) {
    }

    /* 组件释意 :
        自动备份状态 .
    */
    /* 影射的数据 :
        1. repoId : 所属 repo .
        2. interval : 自动备份间隔 .
        3. lastBackupTime : 上次备份时间 .
        4. nextBackupTime : 下次备份时间点 .
    */
    /* 拥有的状态 :
        无 .
    */
    /* 职责和边界 :
        1. 只承载 autoBackUper 所需的自动备份相关字段 .
        2. 边界 : 不含 autoBackUpSwitch , 那是 autoBackUper 的运行时状态 .
    */
    record AutoBackupState(Long repoId, java.time.Duration interval,
                           java.time.Instant lastBackupTime, java.time.Instant nextBackupTime) {
    }

}
