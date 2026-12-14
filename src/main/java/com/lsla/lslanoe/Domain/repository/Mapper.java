package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.metainfo.File;
import com.lsla.lslanoe.Domain.repository.metainfo.FolderStructure;

import java.nio.file.Path;
import java.sql.SQLException;
import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.Set;
import java.util.function.Supplier;

/* 组件释意 :
    mapper 组件 , 是操作关系型数据库的抽象层 .
    原话 : "repository组件 是操作关系型数据库的抽象层 ,
            在repo和version创建时候 , 先提供接口在数据库中创建对象(实际上就是分配Id和相应的存储结构) ,
            在软件启动时 从数据库中获取repo , 在 需要还原时 从数据库中 获得version(主要是文件结构和文件meta data) ,
            提供repo和version的刷新一致性接口 用以维持当前运行时repo 和version 的数据和状态 与 数据库中的状态一致 ,
            对于 autoBackUper 提供储存 每个repo的自动备份间隔时间 和 刷新一致性 .
            设计上 关系型数据库 只管 可以被字段化的部分 , 备份产生的 数据文件 并不在其职责范围内 , 数据库只是持有其路径引用 ."
    **上引最后一句已被推翻** :
    chunk 的字节不再放在计算机文件系统上 , 而是**直接存在数据库里** ;
    故整个持久化层的职责范围从"可被字段化的部分"扩到"包含 chunk 内容" .
    原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
            我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    **这份职责被切成三个部分 , 不在本组件一家身上** :
    一 , **repo 行 , version 行 , 两张 chunk 引用表 , 以及 chunk 行的增删** → 本组件 ;
    二 , **chunk 字节本身的写入与读出** → ChunkManager ;
    三 , **"哪些 chunk 成了无头"的判定** → Repo.cleanHeadlessChunk ( 纯内存比对 ) .
    三者本属同一个数据库 , 但对外分开 ,
    因为"一个 repo 是什么" , "某块内容还在不在" , "某块内容还有没有人要"
    是三个不同的问题 , 各有自己的不变量 .
    **一行只有一个主人** :
    表1 / 表2 / chunk 行由本组件写与删 ,
    ChunkManager 只管字节的进出 , Repo 只管判定 —— 三方都不越界 ,
    否则"谁删谁不删"就没人说得清 .
    **这条改变换来的 , 是悬挂引用问题的整体消失** :
    原先 chunk 在文件系统上 , 数据库事务管不着 ,
    故"写 chunk 文件"与"登记引用"只能靠次序去容忍失败 ,
    失败时留下无人引用的 chunk 文件 .
    改存数据库之后 , 两者落在同一次写入里 ,
    失败即整体回滚 ; 库里既不会有"引用在而字节不在" ,
    也不会有"字节在而引用不在" .
    "只要 Version 存在于数据库中 , 它就是完整的"这条不变量 ,
    由此从元信息一层扩展到**它所需的内容**一层 .

    **它同时是 Repo 与 Version 两个核心业务对象的唯一实例化入口** :
    二者的构造器是包级私有的 , 只有本包内的 mapper 实现能够产出它们 ;
    外部代码想要一个 Repo 或一个 Version , 只能向本组件索取 .
    原话 : "repo和version都必须通过mapper组件来实例化" .

    **它不是独立的业务部件 , 而是由 OperationLayer 统一调用的下级组件** :
    凡"按顺序做几步"的动作都归 OperationLayer ,
    本组件只提供单步的读写与事务边界 ,
    并**不替任何业务对象编排** .
    **它不进业务对象的口袋** :
    Repo 与 Version 都不持有本组件的引用 ,
    故而"状态维护"与"无头清理"这类动作 ,
    只能是编排方在拿到业务对象的结果之后 , 再来向本组件要写 .
    原话 : "mapper 不可以 被 repo 和 version 持有 , 也不可以被临时注入" .

    **它是操作数据的抽象工具 , 不是业务决策者** :
    它只回答"数据在数据库里是什么样 , 怎么写进去 , 怎么读出来" ,
    不回答"这份数据该不该存在 , 该由谁持有 , 该在什么状态下存在" .
    原话 : "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
            version的创建必须通过versionEngine进行" .

    **它管引用表与 chunk 行 , 不管 chunk 字节本身** :
    表1 ( chunkHash-versionId ) 、表2 ( chunkHash-intnlFileId ) 与 chunk 行
    都以 repoId 分区 , 它们的增删归本组件 ——
    因为"某个版本需要哪些 chunk" 与 "某块内容还在不在" 是同一次写入里的数据 .
    字节的写入与读出归 **ChunkManager** .
    "什么成了无头" 归 **Repo** 的判定 .
    **chunk 身份缓存根本不存在** :
    本阶段不做内存去重 , 也不做跨版本身份投票 ——
    同一块内容被多个文件各写一次 , 由库侧的 insert-or-ignore 裁决 ;
    故没有任何一份"身份缓存"需要谁来持有或刷新 .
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
    1. **产出 Repo 与 Version 的实例** : 分配 id 与存储结构 , 并把实例交出 .
    2. 装载 : 启动时装载全部 repo ; 还原前装载单个 version .
    3. 写回 : 落库 , 维持运行时对象与数据库的一致性 .
    4. 事务边界 : 把一次备份的多次写入包进一个事务 .
    5. 路径状态列 ( pathStatus ) 与自动备份设置的读写 .
    6. **两张 chunk 引用表与 chunk 行的增删归本组件** :
       随 save(Version) 写入 , 由 saveForCleanHeadLessChunk 剔除 ,
       由 removeVersion / removeRepo 按范围清除 .
       **但 chunk 字节的写入与读出归 ChunkManager** ——
       本组件不开那个口子 .
    7. **按用例分开的装载与写回** :
       装载 getVersionIdentity / getVersionMetaInfo / getVersionForRestore /
       getRepoForCleanChunk / getRepoForMaintainPathStatus ;
       写回 save(Version) / save(Repo) / saveForCleanHeadLessChunk / saveForMaintPthSts .
       名字即声明了这一次要付多少内存 , 也声明了要动哪一部分数据 .
    边界 :
    1. 只管可被字段化的部分 ( repoId , versionId , 文件夹结构 , 文件与文件夹的 metaData ,
       chunk 哈希与引用 , pathStatus , 自动备份间隔等 ) .
       **但 chunk 字节是例外** : 它已改存数据库 ,
       故"行"随本组件 , "字节的进出"归 ChunkManager .
    2. 不管理目标路径文件和历史版本文件 — 那是 Repo 与 Version 运行时对象的职责 .
    3. 不执行备份 , 不维护路径状态 , 不持有 autoBackUpSwitch .
    4. 不负责系统日志 .
    5. **删除是本组件的动作 , 不在业务对象身上** :
       删一个版本 → removeVersion(versionId) ; 删一个 repo → removeRepo(repoId) .
       两者都**直接删除行** , 不经"打标记再由写回扫描"那一道 ;
       业务对象因此不必被载入内存 , 也不必带一个待删除标记 ——
       删东西本来就不需要先把东西读出来 .
       **两者的删除范围有意不同** , 见各自的接口职能 :
       删版本不碰 chunk 字节与历史身份标记 ;
       删 repo 则连它们一并清掉 .
    6. **repo 的元数据与 pathStatus 是两笔不同的写** , 走两个接口 :
       一 , 元数据 ( targetPath , generateTime , versionIds ) → save(Repo) ;
       二 , 路径状态 ( pathStatus 一列 ) → saveForMaintPthSts(Repo) .
       之所以分开 , 是因为二者是**两条不同的不变量** ,
       各有自己的触发时机 ; 若共用一个接口 , 两次写回就会互相覆盖 ,
       后写的那一次把前一次顺手抹掉 .
       在库里它们是否同一行 , 是实现的事 ( 目前由 schema 决定 , 尚未定 ) ;
       接口上必须先分开 , 否则两类写入无法各自演化 .
       原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
               因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
               竞争写入下 的一致性问题" .
    7. **本组件负责 Version 实例的完整生命周期** :
       一 , **创建** ( generateVersion ) : 在数据库中建立一条 Version 记录 ,
           预分配其 versionId , 写入该 Repo 的备份目标路径 , 并交出对应的实例 ;
       二 , **装载** : 按用例显式分作三个载入接口 ( getVersionIdentity /
           getVersionMetaInfo / getVersionForRestore ) , 装多装少由接口名声明 ;
       三 , **写回** ( save ) : 把内存中 Version 的全部状态写回数据库 ( 需 CONTENT 档 ) ,
           随后该实例的内存生命周期即告结束 ;
           **save 只写不删** : 删除归 removeVersion(versionId) .
       原话 : "versionEngine这个组件没有存在的必要 ,
               我认为在最新的设计和我们的一致性讨论下 ,
               version 实例 的生命周期 由 mapper进行负责即可" .
       **本组件不决定 Version 的状态** :
       一个 Version 该不该被备份 , 该不该被还原 , 该不该被删 ,
       那些是 Version 自身的事 .
*/
/* 一致性 :
    **本组件是全系统持久化一致性的最终落点** , 它的一举一动都落在竞写的射程之内 .
    一 , **它以一个事务边界 , 换取"库里只有完整的 Version"这条不变量** :
        一次备份要写很多东西 ( 版本元信息 , 若干文件 , 若干 chunk 引用 ,
        以及**若干 chunk 的字节本身** ) ,
        若分多次调用 , 中途失败就会留下半成品 ;
        而半成品版本 , 恰恰是"幽灵Version" .
        故本组件提供 withinTransaction ,
        把一次备份的全部写入包进一个事务 :
        提交 , 库里便是一个完整的版本 ; 回滚 , 库里便不曾有过它 .
        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
        **chunk 字节改存数据库之后 , 事务覆盖的范围也不再是"数据库一侧"** :
        原先 chunk 在文件系统上 , 事务管不着 ,
        故那次备份只能靠"**先落 chunk 文件 , 后落引用关系**"这条次序去容忍失败 ,
        失败时最多留下几个无人引用的 chunk 文件 , 靠一次全量清除回收 .
        **现在 chunk 字节与引用行在同一个事务里** ,
        所以那条次序不再是为了"容忍失败"而存在 ——
        它只是同一事务内的书写顺序 , 失败即整体回滚 ,
        库里既不会有"引用在而字节不在" , 也不会有"字节在而引用不在" .
        原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
                我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    二 , **它不提供乐观锁 , 也不提供悲观锁** :
        它只如实执行单条语句 , 不做并发裁决 ;
        那些裁决留在上层 —— 因为只有上层知道"这次改动该跟什么互斥" .
    三 , **删除与写回落上同一批行 , 是另一处并发点** :
        一个 repo 正被 removeRepo 清掉 , 同时另一次写回正往同一批行里写 ,
        二者会互相覆盖 ; 故那一段必须在一个事务里 , 且与并发写回互斥 .
        本阶段不处理 , 属后续待办 .
    四 , **chunk 相关行按 repoId 分区** —— 那是 ChunkManager 的事 , 此处不袭 :
        本组件只在级联清除时按 repoId 一并删掉它们 ,
        因为那一删必须与 repo 行的删除同生共死 .
        原话 : "每个Repo只能和管理维护 自身的 chunk仓库 , 无法察觉到其他repo的chunk仓库 ,
                所以在设计数据库的时 , 应当把 repoId作为 主键" .
    五 , **本组件现在负责 Version 的生命周期 , 这带来一条新的竞写** :
        "加载一个版本"与"删除同一个版本"可能并发 .
        加载侧会读出一个正在被删除的版本的半截数据 ;
        删除侧若先落库 , 随后的写回还会把已删的版本又写回来 .
        故这两件事必须互斥 ;
        裁决的那把锁属于门锁机制 ( 以 repoId 为粒度 , 由 OperationLayer 取还 ) ,
        **它尚未接入** .
        本组件只负责数据的进出 , 不负责决定何时该进出 .
*/
public interface Mapper {

    /* 职责实现 :
        装配一个 Repo 实例 .
    */
    /* 接口释意 :
        输入 Repo 装配所需的全部数据 : 身份 , 目标 ,
        创建时刻 , 名下版本 id 列表 , 路径可达状态 , 以及持久化通道 .
        **目标路径允许为 null** : 它不是一个"可选参数" ,
        而是"这个 repo 此刻有没有被初始化"这一事实的载体 ——
        targetPath 为 null 即未初始化 ( 由 generateRepo 造出的那种 ) ;
        非 null 即已初始化 ( 从库里装载回来的那种 ) .
    */
    /* 接口职责 :
        **这是 Repo 的唯一实例化入口** .
        Repo 的构造器是包级私有的 , 故本静态方法之外 ,
        任何地方都造不出一个 Repo ;
        造它的人必须先持有一个 Mapper , 这便把"谁有权创建 Repo"这件事收敛到一处 .
        本方法不读库 , 不写库 , 只做装配 ;
        真正的读写由本组件的实例方法完成 .
        **它不接收 chunk 侧的任何数据** :
        那些不是 Repo 的影射数据 .
        原话 : "repo和version都必须通过mapper组件来实例化" .
    */
    /* 一致性 :
        竞写 : 无 . 本方法只做一次对象装配 , 不触及任何共享数据 ;
               装配所用的数据由调用方 ( Mapper 的实现 ) 在此前读出 ,
               故数据本身的新鲜度由那一侧的读负责 .
        原子性 : 不涉及 .
    */
    static Repo newRepo(Long repoId, Path targetPath, Instant generateTime,
            List<Long> versionIds, PathStatus pathStatus) {
        return new Repo(repoId, targetPath, generateTime, versionIds, pathStatus);
    }

    /* 职责实现 :
        装配一个**附带两张 chunk 引用表**的 Repo 投影 —— 专供用例六 .
    */
    /* 接口释意 :
        在 newRepo 的入参之外 , 再输入表1 ( 按版本分组的 chunkHash 集合 )
        与表2 ( 现存的身份行哈希集合 ) .
    */
    /* 接口职责 :
        **它是 getRepoForCleanChunk 的装配口** , 与 newRepo 同一条思路 :
        Repo 的构造器与装载方法是包级私有的 , 故只有本包的静态工厂能造出带表的 Repo ;
        而工厂本身是**接口上的 public static** , 于是任何包里的 Mapper 实现都调得到 ——
        构造器藏起来是边界 , 装配口也藏起来 , 包外的实现就写不出来 .
        **它只是把两张表递进去** : 不做查询 , 不做判断 .
    */
    /* 一致性 :
        竞写 : 两张表是调用方读到的快照 , 本方法不校验它是否最新 .
        原子性 : 纯内存装配 .
    */
    static Repo newRepoForCleanChunk(Long repoId, Path targetPath, Instant generateTime,
            List<Long> versionIds, PathStatus pathStatus,
            java.util.Map<Long, java.util.Set<String>> chunkRefByVersion,
            java.util.Set<String> chunkIdentityHashes) {
        Repo repo = new Repo(repoId, targetPath, generateTime, versionIds, pathStatus);
        repo.attachChunkRefTables(chunkRefByVersion, chunkIdentityHashes);
        return repo;
    }

    /* 职责实现 :
        装配一个空壳 Version 实例 .
    */
    /* 接口释意 :
        输入所属 repoId , versionId , 产生时间 , 以及该版本的备份目标根路径 .
    */
    /* 接口职责 :
        **这是 Version 的唯一实例化入口** , 理由同 newRepo .
        交出的是一个空壳 : 其文件夹结构与文件尚未产生 ,
        要待备份动作填充 .
    */
    /* 一致性 :
        竞写 : 无 . 本方法只做一次对象装配 , 不触及任何共享数据 .
        原子性 : 不涉及 .
    */
    static Version newVersion(Long repoId, Long versionId, Instant generateTime, Path targetPath) {
        return new Version(repoId, versionId, generateTime, targetPath);
    }

    /* 职责实现 :
        装配一个**刚生成、等待备份**的 Version 实例 ( GENERATED 档 ) .
    */
    /* 接口释意 :
        在身份之外 , 再输入仓库级的历史身份识别表 ( 可为空表 ) .
    */
    /* 接口职责 :
        **它是 generateVersion 的装配口** , 与 newVersion 同理 :
        构造器是包级私有的 , 故只有本包能造 ;
        而本工厂是接口上的 public static , 包外的 Mapper 实现因此也造得出来 .
        它只把数据递进去 , 不做查询 .
    */
    /* 一致性 :
        竞写 : 输入是一份快照 , 本方法不校验它是否最新 .
        原子性 : 纯内存装配 .
    */
    static Version newVersionForGenerate(Long repoId, Long versionId, Instant generateTime,
            Path targetPath, java.util.Map<String, java.util.Set<Long>> identityVerification) {
        return new Version(repoId, versionId, generateTime, targetPath, identityVerification);
    }

    /* 职责实现 :
        装配一个已持有元信息的 Version 实例 .
    */
    /* 接口释意 :
        输入所属 repoId , versionId , 产生时间 , 备份目标根路径 ,
        文件夹结构 , 文件列表 , 以及**这份实例装到了哪一档** .
    */
    /* 接口职责 :
        **这是 Version 的唯一实例化入口** , 理由同 newRepo .
        装到哪一档由调用方 ( 即上面那几个 getVersion* ) 显式指定 ,
        它决定 getFiles() / restoreTo 之类需要更多数据的动作能否通过 .
    */
    /* 一致性 :
        竞写 : 无 . 本方法只做一次对象装配 , 不触及任何共享数据 .
        原子性 : 不涉及 .
    */
    static Version newVersion(Long repoId, Long versionId, Instant generateTime,
            Path targetPath, FolderStructure folderStructure, List<File> files,
            Version.LoadScope loadedScope) {
        return new Version(repoId, versionId, generateTime, targetPath, folderStructure, files,
                loadedScope);
    }

    /* 职责实现 :
        创建一个 repo : 分配 repoId 与其创建时刻 , 并交出对应的 Repo 实例 .
    */
    /* 接口释意 :
        **无输入** —— 本方法不收备份目标路径 .
    */
    /* 接口职责 :
        这是 Repo 实例的**唯一产出入口** ;
        Repo 的构造器是包级私有的 , 故外部无从绕过本方法自行造出一个 Repo .
        **它交出的是一个"只有基本数据和 id"的未初始化实例** :
        targetPath 为 null , 故 RepoType 也为 null ;
        名下没有版本 , 状态为初始值 .
        **它不落行** : 只是把身份 ( id ) 与创建时刻定下来 ;
        真正把这一行写进库的 , 是同一次事务里的 save(repo) ——
        而 targetPath 由 repo.init(Path) 填入 .
        故本方法之后 , 调用方必须依次完成：
            repo.init(targetPath);
            mapper.save(repo);
        原话 : "在repo和version创建时候 , 先提供接口在数据库中创建对象(实际上就是分配Id和相应的存储结构)" .
    */
    /* 一致性 :
        竞写 : 存在 . 两个来源同时创建同一个 repo 时 ,
               repoId 的唯一性由数据库约束保证 , 重复创建只会得到同一个 id .
        原子性 : 分配 id 是一条语句 , 它本身是原子的 ;
               但"分配 id 与落行"之间有一步 init ,
               故这三步必须由调用方放进同一个事务 ( 见 OperationLayer.generateRepo ) .
    */
    Repo generateRepo();

    /* 职责实现 :
        装载全部 repo : 在软件启动时把持久化的 repo 读成内存里的实例 .
    */
    /* 接口释意 :
        无输入 , 输出全部 repo 的实例 .
    */
    /* 接口职责 :
        这是 Repo 实例的第二个产出入口 : 已存在的 repo 从库里读回 ,
        同样是**经由本组件**才拿得到 .
    */
    /* 一致性 :
        竞写 : 存在 . 装载期间可能有并发增删 ;
               装载出来的是一份时刻快照 , 之后可能即已陈旧 .
        原子性 : 单次查询是原子的 .
    */
    List<Repo> loadRepos();

    /* 职责实现 :
        装载一个 repo , **并同时装载它的两张 chunk 引用表** —— 专供清理无头 chunk .
    */
    /* 接口释意 :
        输入 repoId ; 交出一个附带表1 与 chunk 仓库清单的 Repo 实例 .
    */
    /* 接口职责 :
        **名字声明了装载多少** : "ForCleanChunk" —— 付两张大表的内存 ,
        换来"这个哈希还有人要么"这个问题能在内存里回答 .
        这是全系统**唯一**装载这两张表的入口 ;
        其它入口 ( loadRepos ) 交出的 Repo , 两张表为 null , 无从误判 .
        **只装载两样** , 不多不少 :
        一 , **表1 ( chunkHash-versionId )** —— chunk 存活与否的唯一权威 ;
        二 , **chunk 仓库的 chunkHash 清单** —— "仓库里有哪些 chunk 文件" .
        两者相减即得无头 , 故清理不需要第三样东西 ;
        **表2 不装载** : 它只在"剔行"时才被用到 , 而那一步是本组件的 saveForCleanHeadLessChunk .
        交出的实例仍是空壳式的假持有 : 它只拿去比对 , 不留副本 .
        原话 : "repo 这里 需要加载 chunkHash-versionId 版本chunk引用表
                和 chunk仓库的 chunkHashList ( 相当于看仓库里面有哪些chunk文件 )" .
    */
    /* 一致性 :
        竞写 : 两张表是**读取那一刻的快照** ; 期间若有备份写入 , 它不知道 .
               故本方法与随后的清理必须与备份互斥 , 由门锁负责 .
        原子性 : 三次读取 ( repo 行 , 表1 , 表2 ) 应在同一事务里取 ,
                 否则可能读到"表1 已含新版引用 , 而 repo 行还没有那个版本"的错位 .
                 本阶段不划 .
    */
    Repo getRepoForCleanChunk(Long repoId) throws SQLException;

    /* 职责实现 :
        写回一个 repo : 把内存中 repo 的状态落库 ( 亦见 save(Version) ) .
    */
    /* 接口释意 :
        输入要写回的 repo 实例 .
    */
    /* 接口职责 :
        把该 repo 的当前内存状态写回数据库 ( 新增或更新那一行 ) :
        一 , 目标路径 ;
        二 , 创建时刻 ;
        三 , 名下各 version 的 id 列表 .
        **它只写 , 不删** : 删除归 removeRepo(repoId) ;
        无头 chunk 的剔除归 saveForCleanHeadLessChunk(repo) .
        三件事各占一个接口 , 是因为它们改的是三样不同的东西 :
        本方法动的是 repo 那一行 , removeRepo 动的是整棵子树 ,
        而 saveForCleanHeadLessChunk 动的是两张 chunk 引用表 + chunk 行 .
    */
    /* 一致性 :
        竞写 : **存在** . 自动维护者与用户手动触发 , 两个来源会同时写这一行 .
        原子性 : 单行写入是原子的 .
    */
    void save(Repo repo);

    /* 职责实现 :
        创建一个 version : 在数据库中建立一条 Version 记录 , 并交出对应的 Version 实例 .
    */
    /* 接口释意 :
        输入所属 repoId .
    */
    /* 接口职责 :
        这是 Version 实例的**唯一产出入口** ;
        Version 的构造器是包级私有的 , 故外部无从绕过本方法自行造出一个 Version .
        本方法分配 versionId , 并把所属 repo 的备份目标路径写入该版本 ,
        使版本自诞生起就确定了自己备份的是哪棵树 .
        交出的实例是一个空壳 : 其文件夹结构与文件尚未产生 ,
        要待备份动作填充 .
        **并且它顺带做一次声明式装载** ( 这是本方法存在的第二件事 ) :
        一 , **本版本的 chunk 引用清单** : 一个空的可增长列表 ,
            备份途中把切出的 chunkHash 累积进去 ( 见 Version.initBackUp ) ;
        二 , **仓库级的历史身份识别表** ( chunkHash -> 历史上命中过它的 intnlFileId 集合 ) :
            它是"文件历史身份识别"的唯一依据 , 少了它就无法跨版本认出一个演进的同一文件 .
        原话 : "version对象应该有 List<chunkHash> 和 Map<chunkHash,Set<intnlFileId>> identityVerification
                以及 chunkManager 的字段 , 只是在mapper特别的声明式加载下 才进行 加载 进入实例化内部 .
                mapper.generateVersion就应该加载这部分数据 ."
        **为什么这两样归它装** :
        它们只有"正在生成一个新版本"时才有意义 ——
        历史版本被载入时 ( getVersion* ) 装的是"这一版自己有什么" ,
        与"备份时该认出哪个旧身份"是两件事 .
        **装载完成时实例处于 GENERATED 档** : 只有 chunk 侧的数据 , 没有结构也没有文件 .
        原话 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分" .
    */
    /* 一致性 :
        竞写 : 存在 . 版本 id 的唯一性由数据库约束保证 .
        原子性 : 建记录与分配 id 在同一条语句内 , 是原子的 ;
               该记录必定诞生于一次备份的事务之内 :
               提交 , 它便是一个完整的版本 ; 回滚 , 它不曾存在过 .
    */
    Version generateVersion(Long repoId);

    /* 职责实现 :
        **显式载入之一 : 只载身份** .
    */
    /* 接口释意 :
        **只输入 versionId** —— 不收 repoId .
    */
    /* 接口职责 :
        **versionId 是全库唯一的** : 它由数据库的单一序列分配 ,
        故凭它一个就能定位那一行 , 不必再要 repoId ;
        该行自己带着 repoId , 载回来的实例因此仍知道自己的归属 .
        交出一个只装到 **IDENTITY** 档的 Version :
        versionId , repoId , generateTime , targetPath —— 仅此而已 ,
        不带文件夹结构 , 也不带任何 File .
        它用于三类场合 :
        一 , **列版本** : 一个 repo 名下可能有成百上千个版本 ,
            列表只要身份 , 谁也不需要为此把它们的内容载进内存 ;
        二 , **判存在** ;
        三 , **删除前确认目标** : 删一个版本只需要认准"删哪一个" ,
            连它的内容都不必读出来 .
        **它存在的全部理由是省内存** :
        与 getVersionForRestore 相比 , 它连一条 File 记录都不碰 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
               ( 与"删除同一个版本"并发时 , 可能读到正要被删的那一行 ;
                 删除侧若先落库 , 随后的写回还会把已删的版本又写回来 . )
        原子性 : 单次查询是原子的 .
    */
    Version getVersionIdentity(Long versionId);

    /* 职责实现 :
        **显式载入之二 : 载元信息 , 但不载 chunk 顺序表** .
    */
    /* 接口释意 :
        **只输入 versionId** , 理由同 getVersionIdentity .
    */
    /* 接口职责 :
        交出装到 **META_INFO** 档的 Version :
        带上文件夹结构 , 以及全部 File 的元信息
        ( 相对路径 / 大小 / 修改时间 / 权限 / 属主属组 / 文件身份 ) ,
        **但每个 File 的 chunk 顺序表是空的** .
        它用于**呈现一个版本的内容** :
        要回答"这个版本里有哪些目录 , 哪些文件 , 各有多大" ,
        却不需要为回答这些问题去装载 chunk 顺序表 ——
        那一份才是真正占内存的大头 ( 大文件可以切成上千块 ) .
        **不可拿它去还原** : 没有 chunk 顺序表就拼不回内容 ,
        restoreTo 会因档位不足当场失败 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 单次查询是原子的 ; 文件夹结构与文件是两次读 ,
               严格一致需把二者放进同一个事务 .
    */
    Version getVersionMetaInfo(Long versionId);

    /* 职责实现 :
        **显式载入之三 : 载全部 , 供还原使用** .
    */
    /* 接口释意 :
        **只输入 versionId** , 理由同 getVersionIdentity .
    */
    /* 接口职责 :
        交出装到 **CONTENT** 档的 Version :
        文件夹结构 , 全部 File 的元信息 , 以及每个文件的 chunk 顺序表与内部身份 .
        这是唯一能交给 Version.restoreTo 的档位 ——
        还原要靠 chunk 顺序表把内容逐块拼回去 .
        **它是最贵的一次载入** , 故只有还原这一个用例用它 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 多次查询 ; 若要与"删版本"互斥 , 须由上层编排 .
    */
    Version getVersionForRestore(Long versionId);

    /* 职责实现 :
        **终结一次生成的版本 : 把备份产生的新数据落库** .
    */
    /* 接口释意 :
        输入一个刚跑完 initBackUp 的 version 实例 ( 它必然已装满内容 ) .
    */
    /* 接口职责 :
        把该 version 的当前内存状态写回数据库 :
        一 , 该版本的文件夹结构 ;
        二 , 全部文件的基本信息 ( 相对路径 , 大小 , 修改时间 , 权限 , 属主属组 ) ;
        三 , 每个文件的历史身份 ( fileId 与 intnlFileId ) ;
        四 , 每个文件的 chunk 哈希顺序表 .
        **并写入两张引用表** :
        一 , 表1 ( chunkHash-versionId ) : **直接读 version.getChunkHashes()** ——
            那是备份过程中各线程共同填满的并发集合 , 已去重 , 故不必再并一遍 ;
        二 , 表2 ( chunkHash-intnlFileId ) : 由各文件的 chunkHashList 与其 intnlFileId 逐对得到 .
        **两样的来源不同 , 是因为它们的粒度不同** :
        表1 只问"这个版本要不要这块" , 与哪个文件无关 , 故一条集合足够 ;
        表2 要问"这块属于哪个内部身份" , 那是逐文件的判断 , 故必须读 File .
        原话 : "后面 mapper.finishGenerateVersion(version) 向数据库写入新增的
                chunkHash-versionId 引用时候 , 就可以通过直接读 set 实现" .
        **重复交给数据库** : 同一对 ( chunkHash , 身份 ) 重复写入无副作用 ,
        故上游不做内存去重 .
        **并终结该实例的内存生命** : 此后它不再被任何人持有 , 随即可以被回收 .
        原话 : "操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
        原话 : "mapper.finishGenerateVersion(version) 将 version 产生的新数据 :
                versionId-chunkHash版本chunk引用表 , chunkHash-intnlFileId身份识别标识
                ( 直接写入 , 去重让数据库自己解决 ) 写入数据库" .
        **为什么叫 finish 而不叫 save** :
        本方法只服务于"生成一个新版本"这条唯一的路 ——
        它写完 , 那个版本就完整了 ;
        它不是通用的"把任意载入的版本写回" ( 那样会与生成走同一个口子 ,
        两种写入就说不清各自保证什么 ) .
        **它只写 , 不删** : 删除归 removeVersion(versionId) .
    */
    /* 一致性 :
        竞写 : **存在** . 同一个 version 被两次写回 , 后者覆盖前者 , 无害 ;
               但写回与"删除该版本"并发 ,
               若删除先落库 , 写回会把已删的版本又写回来 , 故二者必须互斥 .
        原子性 : **一次版本落库 , 应当是一个事务** :
               它要写文件夹结构 , 写全部文件 , 写身份 ;
               中途失败会留下"文件夹结构已写 , 文件没写"的版本 ,
               而该版本看起来是完整的 , 还原时才会发现文件缺失 .
               故这一批写必须同生共死 .
    */
    void finishGenerateVersion(Version version);

    /* 职责实现 :
        **删掉一个版本的全部数据** .
    */
    /* 接口释意 :
        输入 versionId —— 它全库唯一 , 故不必再给 repoId .
    */
    /* 接口职责 :
        把该版本在库里的东西**直接删掉** , 范围恰好是这几样 :
        一 , **version 行自身** ( repoId , versionId , generateTime , targetPath ) ;
        二 , **表1 中属于它的行** ( versionId-chunkHash , 即版本 chunk 引用标记 ) ;
        三 , **它的全部 file 记录** ;
        四 , **它的 folderStructure 记录** ;
        五 , **并把该 versionId 从所属 repo 行的"版本 id 列表"里去掉** .
           这一条最容易漏 : 那一列存着"这个 repo 名下有哪些版本" ,
           漏删它 , loadRepos 之后就会把一个已删除的版本 id 又交回来 ——
           库里的行没了 , 内存投影却还说它在 .
        **不删的 , 也是有意不删的两样** :
        一 , **chunk 字节行** —— 它可能还被别的版本引用着 ,
            一个版本无从判断"还有没有人要它" ;
        二 , **表2 的身份标记** ( chunkHash-intnlFileId ) ——
            那是跨版本的历史文件身份 , 比某一个版本的寿命长 .
        这两样由 removeRepo 在删整个仓库时一并清理 ,
        或由无头 chunk 的清理单独收掉 .
        **它不要求先载入版本** : 删除只需要 id ,
        这也正是它比"读出对象、打标记、再写回"省内存的地方 .
        本阶段不处理并发与原子性 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 四组删除**应当同生共死** ;
                 分四次独立提交 , 中途失败会留下"文件行没了 , 版本行还在"的半截状态 .
    */
    void removeVersion(Long versionId);

    /* 职责实现 :
        **删掉一个 repo 的全部数据** .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        把该 repo 在库里的一切**全部清掉** , 一件不留 :
        一 , **其名下全部 version 的数据** :
            各 version 行 , 各 version 的 file 记录 , folderStructure 记录 ,
            以及表1 中属于它们的行 ;
        二 , **表2 的身份标记** ( chunkHash-intnlFileId ) ; 
        三 , **chunk 字节行** ( 本仓库的全部 chunk 内容 ) ;
        四 , **自动备份设置** ;
        五 , **repo 的 pathStatus 列** ;
        六 , **repo 行自身** .
        **它比 removeVersion 多出 5 ~ 3 那几样 , 因为口径不同** :
        删一个版本 , 其余的版本还要活着 , 故 chunk 与身份标记不能动 ;
        删整个仓库 , 则没有任何东西还需要它们 ——
        此时留着任何一个字节都是纯粹的垃圾 .
        **它不要求先载入 repo , 更不需要逐个载入 version** :
        全部按 repoId 一次性清掉 , 故"假持有"的设计在这里得到兑现 .
        本阶段不处理并发与原子性 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 六组删除**应当同生共死** ;
                 中途失败会留下一个删了一半的仓库 ,
                 那比"什么都没删"更难收拾 .
    */
    void removeRepo(Long repoId);

    /* 职责实现 :
        **用例六 的落库一步** : 把 Repo 扫出的无头 chunk , 从两张表与 chunk 仓库里剔掉 .
    */
    /* 接口释意 :
        输入一个刚跑过 cleanHeadlessChunk 的 Repo —— 它的 headlessChunkHashList 就是待剔清单 .
    */
    /* 接口职责 :
        对清单里的每个 chunkHash , 一并剔掉 :
        一 , **表2 ( chunkHash-intnlFileId )** 的对应行 —— 文件历史身份 ;
        二 , **chunk 仓库里的那块内容本身** .
        **为什么由本组件做** :
        Repo 写不了库 ; ChunkManager 只看得到 chunk 内容 , 看不到 表2 .
        而"把某个哈希从两张表里同时剔掉"正好落在持久化的职责内 .
        原话 : "mapper 的 实例->持久化 接口 负责 将 这部分 chunkHash列
                从 chunkHash-intnlFileId 和 chunk文件 中 剔除掉" .
        **它不动表1** : 表1 是"谁还引用着"的权威 , 而无头按定义就不在表1 里 ,
        故表1 无可剔 .
        **剔完必须销账** : 调用 Repo.markHeadlessChunksPersisted() ,
        否则同一个 Repo 再 save 一次会重复剔 .
        **清单为空时什么也不做** : 那正是"扫过 , 但没有无头"的正常结果 .
    */
    /* 一致性 :
        竞写 : 与备份并发时 , 可能剔掉刚被新版本引用的块 .
               本阶段不处理 , 由门锁负责 ( 清理与备份不交错 ) .
        原子性 : **整批剔除应在一个事务内** :
                 表2 的行与 chunk 行同生共死 , 否则会留下
                 "身份没了但内容还在"或"内容没了但身份还指着"的半截状态 .
                 本阶段不划 .
    */
    void saveForCleanHeadLessChunk(Repo repo) throws SQLException;

    /* 职责实现 :
        把一批写入包进一个事务 .
    */
    /* 接口释意 :
        输入要在事务中执行的写入动作 ; 输出该动作的返回值 .
    */
    /* 接口职责 :
        使一批写入成为一次全有或全无的改动 ;
        提交 , 库里便是一个完整的版本 ; 回滚 , 库里便不曾有过它 .
        **它要能带回一个值** : 事务内常要造出对象再交出去
        ( 例如 generateRepo → init → save 这条流程 , 调用方要拿到那个 repo ) ,
        故动作以 Supplier 表达 , 而不是 Runnable .
    */
    /* 一致性 :
        竞写 : 存在 . 事务只管数据库一侧 , 管不着文件系统 .
        原子性 : **事务内是原子的** ;
               事务外的动作 ( 开门锁 ) 不在其保护之下 .
    */
    <T> T withinTransaction(Supplier<T> action) throws SQLException;

    /* 职责实现 :
        装载一个 repo 的**最小身份** : 只够回答"它备份的是哪一棵树" .
    */
    /* 接口释意 :
        输入 repoId ; 交出一个只带基本字段的 Repo .
    */
    /* 接口职责 :
        **名字声明了装载多少** : 只装 repo 自身那一行的基本数据 ( targetPath 等 ) ,
        **连名下版本 id 的完整引用都不装** ——
        备份一个版本不需要知道别的版本有哪些 .
        原话 : "该实例化方法 只加载 其 targetPath 等基本数据 ,
                甚至不需要加载 verionId的全部引用" .
        **它是用例二 的前置校验** : 备份前先确认"这个仓库存在且已 init" ,
        而不是拿着一个不存在的 id 去建版本 .
    */
    /* 一致性 :
        竞写 : 读到的是读取那一刻的行 ; 期间可能已被别人改过 . 本阶段不处理 .
        原子性 : 单次查询是原子的 .
    */
    Repo getRepoForMaintainPath(Long repoId) throws SQLException;

    /* 职责实现 :
        装载一个 repo , **只带 targetPath 与 pathStatus 两个字段** —— 专供用例七 .
    */
    /* 接口释意 :
        输入 repoId ; 交出一个足以做"路径可达性检查"的 Repo .
    */
    /* 接口职责 :
        **名字声明了装载多少** : "ForMaintainPathStatus" ——
        只付两个字段的内存 , 不碰版本列表 , 更不碰 chunk 的任何东西 .
        原话 : "repo这里只要加载 targetPath 和 pathStatus 两个 字段 即可" .
        这也是全系统**唯一**会让 Repo 带着路径状态回到调用方手里的入口 .
    */
    /* 一致性 :
        竞写 : 读到的 pathStatus 是读取那一刻的记录 ; 期间可能已被别人改过 .
               本阶段不处理 .
        原子性 : 单次查询是原子的 .
    */
    Repo getRepoForMaintainPathStatus(Long repoId) throws SQLException;

    /* 职责实现 :
        **用例七 的落库一步** : 把 Repo 重新探测所得的 pathStatus 写回库 .
    */
    /* 接口释意 :
        输入一个刚跑过 maintPathStatus 的 Repo .
    */
    /* 接口职责 :
        只写**一列** : repo 行的 pathStatus .
        它不写版本列表 , 不写 chunk 任何东西 ——
        本用例只动了路径状态这一样 , 故也只落这一样 .
        原话 : "mapper.saveForMaintPthSts(repo)" .
        **它由编排方在探测之后调用** , 而不是由 Repo 内部调用 :
        Repo 不认识持久化 .
        **变化为 UNCHANGED 时仍会写一次** :
        按给定流程 , 三步总是一起走完 ; 若要省这一笔 ,
        应在编排方判断 change != UNCHANGED 之后再调本接口 —— 那是性能取舍 , 不属本接口职责 .
    */
    /* 一致性 :
        竞写 : **存在** . 自动维护者与用户手动触发 , 两个来源会同时写这一列 .
               本阶段不处理 . 两边写的都是各自刚探测到的事实 ,
               故最坏结果是"后写者覆盖先写者" , 不会产生幻觉值 .
        原子性 : 单列写入是原子的 .
    */
    void saveForMaintPthSts(Repo repo) throws SQLException;

    /* 职责实现 :
        读出某个 repo 的自动备份设置 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        读出该 repo 的自动备份间隔与时刻 ; 不存在时返回 null .
    */
    /* 一致性 :
        竞写 : 存在 . 自动备份器与用户都可能改这一行 .
        原子性 : 单次查询是原子的 .
    */
    AutoBackupState loadAutoBackupState(Long repoId);

    /* 职责实现 :
        写回某个 repo 的自动备份设置 .
    */
    /* 接口释意 :
        输入要写回的自动备份状态 .
    */
    /* 接口职责 :
        供 autoBackUper 储存每个 repo 的自动备份间隔时间 , 并维持其刷新一致性 .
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
        列出某个 repo 名下的全部 versionId .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供上层查知该 repo 下有哪些历史版本 .
    */
    /* 一致性 :
        竞写 : 存在 . 读取期间可能有并发增删 .
        原子性 : 单次查询是原子的 .
    */
    List<Long> listVersionIds(Long repoId);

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
    record AutoBackupState(Long repoId, Duration interval,
                           Instant lastBackupTime, Instant nextBackupTime) {
    }
}
