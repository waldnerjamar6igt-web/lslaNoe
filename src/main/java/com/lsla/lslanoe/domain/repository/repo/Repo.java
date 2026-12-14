package com.lsla.lslanoe.domain.repository.repo;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;

/* 组件释意 :
    Repo 是"一个被备份的目标"在内存中的**完整投影** .
    它把自己名下的一切都映射在内存里 : 身份 , 目标 , 名下的版本 ,
    以及目标路径当前是否可达 .
    它是核心业务对象 : 业务语义落在它身上 , 而不是落在它依赖的组件身上 .

    **它的实例只由 Mapper 产出** :
    Mapper 是本包的装配点 —— id 的分配 , 存储结构的建立 ,
    要装多少数据 , 全在 Mapper 内部完成 , 然后交给本类的构造器 .
    本类的构造器是包级私有的 , 故包外无从绕过 Mapper 造出一个 Repo .
    **但它不持有 Mapper** : 装配给它的只是数据 , 不是那个通道本身 .
    原话 : "repo不可在内部管理其他对象的生命周期 ,
            其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了 ,
            不需要其内部自行管理和管理其组件的生命周期" ;
           "repo和version都必须通过mapper组件来实例化" .

    **它不管理任何其他组件的生命周期** :
    它不创建 , 不销毁 , 也不替别的组件决定生死 ;
    它只管理自己的投影数据 ; 要落库的那一笔 , 由编排方拿去交给 Mapper .
    备份 , 还原 , 删除某一版本 , 三件事归 Version 自己 ;
    本类不为它们编排 , 也不替它们保管 .
    原话 : "首先repo 现在的职责 就是 进行 删除特定版本 , 还原特定版本 ,
            以及新产生备份都直接 交给 Version 自己处理" ;
           "repo不可在内部管理其他对象的生命周期" .
*/
/* 影射的数据 :
    一 , **身份与目标**
        即本 Repo 是谁 , 它守护的是哪个路径 , 那个路径是个目录还是个文件 ,
        它是什么时候被创建的 .
        原话 : "其真正持有的数据 就是 所有的versionId引用 , 和 repoId , targetPath , generateTime" ;
               "一个 Repo 指向本机的一个路径 ; 该路径只能是一个文件或一个文件夹" .

    二 , **名下各 version 的 id 引用**
        即本 repo 下有哪些历史版本 .
        它是**假持有** : 持有的是 id , 不是 Version 实例 ;
        因此它在内存中只占极小的空间 , 却完整地影射整个备份仓库 .
        **它不是权威** : 备份成功后版本数会增加 , 而本对象不会自动知道自己多了哪一个 ;
        权威始终在数据库 , 需要最新者时应当重新读取 .
        原话 : "其真实影射的数据几乎是空壳 , 影射的数据 是 各个版本的引用 versionId ,
                和 repoId , targetPath , generateTime" .

    三 , **路径可达状态** ( PathStatus )
        即上一次检查时 , 目标路径是通是断 .
        **它是一份记录 , 不是实时事实** : 想知道现在还通不通 ,
        应当经 maintPathStatus() 再探一次 .
        本对象只写这份记录 , 不落库 ; 落库归 mapper.saveForMaintPthSts(repo) .

    四 , **两张 chunk 侧的临时台账** ( 平时为 null , 只供用例六 )
        一 , 表1 : 按版本分组的 chunkHash 集合 ( 谁还引用着 ) ;
        二 , chunk 仓库清单 : 实际存着哪些 chunkHash .
        两者与本次扫出的 headlessChunkHashList 都只在清理无头 chunk 时存在 ,
        其余任何方法都忽视它们 —— 见下面"不影射"一节 .

    **本对象不影射 chunk 身份缓存** :
    chunk 哈希与内部文件身份的对应关系 ( 表2 ) 不属于本对象 ——
    它归 Mapper 的持久化接口 ( save(version) 写 , saveForCleanHeadLessChunk 剔 ) .
    **也不影射 chunk 字节** : 字节的读写归 ChunkManager .
    本对象在 chunk 侧只做一件事 : 拿 表1 与仓库清单比对 , 得出无头的哈希 ,
    记进自己的台账 , 然后交出去 —— 一个字节都不碰 .
    备份开始前由编排方取一份不可变快照 , 交给 Version , 与本对象无关 ;
    本对象不提供"取快照" 或 "刷新缓存" 的接口 ——
    那是一致性与竞写问题 , 不是业务对象的职责 .
*/
/* 拥有的状态 :
    一 , **pathStatus** ( PathStatus ) .
        上一次检查时目标路径是通是断 . 一份记录 , 不是实时事实 .
        **本对象只写它 , 不落库 , 也不为它取锁** :
        落库归编排方随后调用的 mapper.saveForMaintPthSts(repo) ;
        竞写 ( 自动维护者与用户手动触发撞在一起 ) 留到门锁机制落地时再解决 .
        原话 : "将Status还给repo吧" ;
               "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
        **原先还有的 revision 与 lastCheckedAt 已删除** :
        它们的存在前提是"本对象自己落库" , 而那个前提已经取消 .
        若日后重做乐观锁 , 再决定把它们放回哪一层 .
    二 , **三份只为用例六存在的临时数据** :
        表1 ( 按版本分组的 chunkHash ) , chunk 仓库清单 , 以及扫出的
        headlessChunkHashList ( 平时为 null ) .
        **它们不是业务状态** , 而是一次判定的输入与输出 ;
        其余任何方法都不读它们 , 清账之后回到 null .
    三 , **targetPath 与 repoType** : init 之后才存在 , 一经写入不再改变 .
*/
/* 职责和边界 :
    1. **本类的职责限于三件事** :
        一 , **完成 Repo 的初始化创建** ( init 认下备份目标 ; 创建阶段不进行备份 ) ;
        二 , **维护自身记录的路径可达状态** ( maintPathStatus ) ;
        三 , **判定无头 chunk** ( cleanHeadlessChunk ) .
       **三件事都只改内存 , 都不落库** :
       写下任何一笔的都是编排方 , 经 Mapper 上对应的持久化接口 .
       本对象**不持有 Mapper** —— 它不认识持久化 .
       原话 : "mapper 不可以 被 repo 和 version 持有 , 也不可以被临时注入" ;
              "状态维护 不应该由于 repo 内部 调用 mapper 实现" .
       **它不负责删除自己** : 删 repo 是 Mapper.removeRepo(repoId) 的事 ,
       经用例 removeRepo 驱动 —— 删除不需要先把对象读出来 ,
       故本对象身上不挂删除动作 , 也不带"待删除"标记 .
       原话 : "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了 ,
               其现在只负责 完成Repo初始化创建(创建阶段不进行备份) ,
               和 维护自身状态(.miantainSelfStatus() . )" .
    2. **备份 , 还原 , 删版本三件事全部归 Version 自己** :
       本 Repo 不提供这三个入口 , 也不替别人管理别人的生命周期 .
       原话 : "首先repo 现在的职责 就是 进行 删除特定版本 , 还原特定版本 ,
               以及新产生备份都直接 交给 Version 自己处理" .
    3. **本 Repo 只做无头 chunk 的判定 , 不动 chunk 文件仓库** :
       chunk 字节的读写归 ChunkManager ;
       两张引用表与 chunk 行的**增删**归 Mapper 的持久化接口 ;
       本 Repo 只拿表1 与仓库清单比对 , 把无头哈希记进 headlessChunkHashList ,
       交由 Mapper.saveForCleanHeadLessChunk 去剔 —— 它自己不删任何一个字节 .
       原话 : "repo 本身 持有 一个 headlessChunkHashList , 平时 其 为 null ,
               其他方法都忽视这个数据" .
       "这个仓库整体现在对不对" 是 chunk 侧的职责 , 不是某个 repo 投影的职责 .
       原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
               我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    4. **本 Repo 不分配 repoId 与 versionId** , 那由 Mapper 负责 .
    5. **本 Repo 不负责删除** :
       删除归用例 ( Mapper.removeRepo ) , 归本对象的是"活着的时候维护自己" .
    6. **本 Repo 不替 Mapper 决定数据的去留** :
       它只读不删 ; 数据的去留由 Mapper 的 remove* 按 id 直接执行 .
    7. **本 Repo 不持有任何其他组件** : 连 Mapper 也不持有 .
       它不持有 Version 实例 , 不持有 chunk 组件 , 不持有任何引擎 ,
       也不持有持久化通道 —— 交给它的是数据 , 不是组件 .
       原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
                不需要用什么 engine和 manager帮助其管理其数据" .
*/
/* 一致性 :
    **本对象不持有任何锁 , 也不承担任何竞写** ——
    它曾经拿着一把状态锁 , 守着"内存状态与库中状态行始终同源" ,
    那套机制已随"Repo 不落库"一并删除 .
    如今它只做三件纯内存的事 , 各自的竞写归属如下 :
        一 , **init** : 写自身字段 , 只在一个 repo 刚被造出时发生 ,
             此刻该实例尚未被别人看见 , 不存在竞写 .
        二 , **maintPathStatus** : 探测 + 一次 volatile 赋值 .
             两个来源 ( 自动维护者与用户手动触发 ) 会撞上 ,
             **本对象不解决它** ; 应交由门锁机制 ( 尚未接入 ) 在调用方那一层串起来 .
             本阶段的最坏结果是"后写者覆盖先写者" ,
             而两者写的都是自己刚探测到的事实 , 不会产生幻觉值 .
        三 , **cleanHeadlessChunk** : 纯内存比对 + 填一份台账 .
             它与备份的竞写才是要紧的那一处 ——
             若备份正在登记新引用 , 扫出来的结论可能已经过时 ;
             同样应交由门锁 , 同样尚未接入 .
    **落库不在本对象** : 三件事都只改内存 ,
    写库由编排方在拿到结果之后调 Mapper 上对应的接口 ,
    故"内存与库同源"这条不变量 , 现在由调用方按
    "先改内存 → 再落库"的次序去维持 ; 落库失败时库里留着旧结论 .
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

    /* 要备份的目标本体路径 .
       **targetPath 是否为 null , 就是"本 Repo 是否已完成初始化"这件事本身** :
       由 generateRepo 造出来的实例 , 它是 null ;
       一经 init(Path) 填入 , 便不再改变 ( 二次 init 会被拒 ) .
       从库里装载回来的实例 , 它直接就是库里那一列 , 故天然已初始化 . */
    private Path targetPath;

    /* 本 Repo 的目标形态 . 目录型与文件型在扫描方式与还原输出形态上不同 .
       它由 targetPath 的实际形态推得 , 故未初始化时为 null . */
    private RepoType repoType;

    /* 本 Repo 的创建时刻 . 第一域查看 repo 具体信息要显示该字段 . */
    private final Instant generateTime;

    /* 本 Repo 记录的**路径可达状态** —— 是"上一次检查的结论" , 不是实时事实 .
       **它由本对象自己持有** , 且**本对象只写它、不写库** :
       落库归 Mapper.saveForMaintPthSts(repo) , 由编排方在那之后调用 .
       原话 : "状态维护 不应该由于 repo 内部 调用 mapper 实现" .
       以 volatile 存放 , 故读取无需加锁 : 读到的必是一个完整的值 ,
       只是可能稍旧 ; 而"稍旧"对"能不能备份"这个判断而言是可以接受的 .
       原话 : "将Status还给repo吧" .
    */
    private volatile PathStatus pathStatus;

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

    /* 表1 : chunkHash-versionId 版本 chunk 引用表 .
       **只在"清理无头 chunk"这一用例里被装载** , 其余场合为 null :
       它是 void 恰好与"本 Repo 影射的是各版本的 id 引用 , 而非内容"相合 ,
       而清理无头恰恰是唯一需要反查"谁还被引用着"的场合 .
       键是 versionId , 值是那一版引用到的 chunkHash 集合 —— 保持表的本相 ,
       因为清理要问的"这个哈希还有人要么"是一个跨版本的问题 ,
       按版本分开存 , 才看得出"删掉这一版之后它是不是就没人要了" . */
    private Map<Long, Set<String>> chunkRefByVersion;

    /* chunk 仓库里现存哪些 chunk —— "仓库里有哪些 chunk 文件"的清单 .
       **与表1 同时装载 , 同时为 null** :
       清理要的是两样对立的事实 , 一边是"谁还被引用着" ( 表1 ) ,
       另一边是"实际存着哪些" ( 本清单 ) ; 两者相减 , 才得无头 .
       **它不是字节 , 只是哈希清单** : 清理只靠哈希比对 , 不必读一个字节 .
    */
    private Set<String> chunkStoreHashes;

    /* 本组件持有的**无头 chunk 哈希清单** .
       **平时为 null** , 其它任何方法都忽视它 ——
       它是专门为 cleanHeadlessChunk 这一个接口准备的容器 .
       若干时刻 :
         null            —— 从未清理过 ( 常态 ) ;
         非 null 且为空   —— 清理过 , 一个无头也没有 ;
         非 null 且非空   —— 本轮扫出的无头 , 等着 Mapper 把它从库里剔掉 .
       **它为什么是状态而不是返回值** :
       扫出无头之后 , 真正把它们从两张表与 chunk 仓库里剔掉的是 Mapper 的持久化接口 ——
       本组件写不了库 , 于是只能把"扫到了什么"留在身上 , 交给那一步去兑现 .
       原话 : "repo 本身 持有 一个 headlessChunkHashList<chunkHash> , 平时 其 为 null ,
               其他方法都忽视这个数据 , 这个数据是专门给 cleanHeadlessChunk 这个接口 做的" .
    */
    private Set<String> headlessChunkHashList;

    /* 职责实现 :
        装配一个 Repo 投影 .
    */
    /* 接口释意 :
        输入 repoId , 目标本体路径 ( **可为 null** ) , 创建时刻 ,
        名下各 version 的 id 列表 , 以及路径可达状态 .
    */
    /* 接口职责 :
        把本 Repo 的身份固定下来 ; 目标若已给出 , 则一并固定 .
        **targetPath 为 null 是合法的 , 那是"尚未初始化"的实例** :
        它由 generateRepo 造出 , 随后必须经 init(Path) 填入目标 ,
        再由 mapper.save(repo) 落行 .
        从库里装载回来的实例则直接带上那一列 , 故天然已初始化 .
        目标形态由目标路径的实际形态推得 ,
        因为一个路径要么是目录要么是文件 , 不存在第三种情形 .
        **构造器是包级私有的** : 本类的实例只经由 Mapper 产出 ,
        故包外代码无法自行造出一个 Repo .
        **本构造器不做任何 IO , 也不收任何 chunk 侧的数据** :
        状态由 Mapper 读好之后递进来 , 本对象只在内存中安放它 .
        **它也不收 Mapper** : 本对象不认识持久化 ,
        写下任何东西都是编排方在拿到结果之后去做的事 .
        **本对象不是 chunk 缓存的持有者** :
        chunk 身份快照是备份动作的输入 , 由备份的编排方在开始前取一次 ,
        与本对象无关 .
        原话 : "repo不可在内部管理其他对象的生命周期 ,
                其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了" .
    */
    Repo(Long repoId, Path targetPath, Instant generateTime,
            List<Long> versionIds, PathStatus pathStatus) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
        this.versionIds = versionIds == null ? List.of() : List.copyOf(versionIds);
        this.pathStatus = Objects.requireNonNull(pathStatus, "pathStatus");
        /* 装载路径可以带目标 ( 来自库 ) , 也可以不带 ( generateRepo 造出的空壳 ) . */
        this.targetPath = targetPath;
        this.repoType = repoTypeOf(targetPath);
    }

    /* 职责实现 :
        实现 Repo 承诺的 初始化 : 填入备份目标本体路径 .
    */
    /* 接口释意 :
        输入要守护的备份目标本体路径 .
    */
    /* 接口职责 :
        **这是"一个 repo 认下自己的备份目标"的唯一动作** .
        三件事 , 且只有这三件 :
        一 , **拒绝二次初始化** : targetPath 一经填写便不可改变 ;
        二 , **校验目标真实可达** : 路径必须既存在、又可读 ——
            只看存在是不够的 , 一个目录可以存在却对它没有读权限 ,
            那样备份会在扫描途中失败 , 而状态却始终说正常 ;
            不可达时直接抛出 BackupPathUnreachableException , 不留下半个实例 ;
        三 , **填入目标并推得形态** .
        **"targetPath 不为 null" 即是"已初始化"** :
        本对象不另设布尔状态位 , 因为那会与字段本身构成两个答案 .
        **一个已初始化的实例不会再走本接口** :
        从库里装载回来的 repo 直接带着目标 , 故装载路径不经过本接口 ,
        也就不会因"此刻目标恰好不可达"而拒绝装载 ——
        那正是状态维护要发现、而不是要拒绝的事 .
    */
    /* 一致性 :
        竞写 : **不涉及** ( 本阶段不处理竞写 ) .
               本接口由创建用例在事务内、对象尚未外泄时调用一次 ,
               故不存在两个来源同时初始化同一个实例的路径 .
        原子性 : 纯内存赋值 ; 校验失败时一个字段也不改 .
    */
    public void init(Path targetPath) {
        Objects.requireNonNull(targetPath, "targetPath");
        if (this.targetPath != null) {
            throw new IllegalStateException(
                    "repo 已初始化 , targetPath 一经填写不可改变: repo " + repoId
                            + " , 现有 " + this.targetPath + " , 试图改为 " + targetPath);
        }
        if (!(java.nio.file.Files.exists(targetPath) && java.nio.file.Files.isReadable(targetPath))) {
            throw new BackupPathUnreachableException(repoId,
                    "备份目标路径不可达 ( 不存在或不可读 ) : " + targetPath);
        }
        this.targetPath = targetPath;
        this.repoType = repoTypeOf(targetPath);
    }

    /* 职责实现 :
        由目标路径推得本 Repo 的形态 ; targetPath 为 null 时给出 null .
    */
    /* 接口释意 :
        输入目标路径 ( 可为 null ) .
    */
    /* 接口职责 :
        一个路径要么是目录 , 要么是文件 , 不存在第三种情形 ;
        本方法就是这条事实的唯一落点 , 构造与 init 都经它 .
    */
    private static RepoType repoTypeOf(Path targetPath) {
        if (targetPath == null) {
            return null;
        }
        return java.nio.file.Files.isDirectory(targetPath) ? RepoType.DIRECTORY : RepoType.FILE;
    }

    /* 职责实现 :
        判定本 Repo 还原时的输出根目录 .
    */
    /* 接口释意 :
        输入使用者指定的还原位置 .
    */
    /* 接口职责 :
        **目录型 Repo 输出 <指定位置>/<原目录名> , 内含该目录树 ;
        文件型 Repo 输出 <指定位置>/<原文件名> , 即该文件本身 .**
        这是本 Repo 自身形态 ( RepoType ) 的推论 ,
        故判定归本对象 , 而还原的实际动作归 Version .
        **两种形态得到的是同一个东西 : "还原根"** ;
        目录型时 Version 会在它下面建目录树 ,
        单文件型时 Version 直接把它本身写成那个文件 .
        **形态知识只在本对象这里** : Version 不知道 RepoType ,
        它只依自身元信息 ( 文件夹结构是否为 null ) 反推 .
        **但目前没有任何用例调用本方法** :
        用例三 restoreVersionTo 是直接把调用方给的路径交给 Version.restoreTo 的 ,
        故"自动追回原本的目录名 / 文件名"这条规则**当前并未生效** ——
        还原根就是调用方给的那个路径 .
        该方法保留下来是因为它的判定本身正确 ,
        是否接入 ( 以及接入后对既有还原测试的影响 ) 尚待决定 .
        **不要照这段描述去理解当前行为** : 以用例三的实现为准 .
    */
    public Path resolveOutputRoot(Path path) {
        Path target = requireInitialized("resolveOutputRoot");
        Path fileName = target.getFileName();
        String name = fileName == null ? "" : fileName.toString();
        return path.resolve(name);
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

    /* 职责实现 :
        交出本 Repo 记录的路径可达状态 .
    */
    /* 接口释意 :
        无输入 ; 输出上一次检查所得的 PathStatus .
    */
    /* 接口职责 :
        供备份动作作为前置条件 , 供查询引擎展示状态 .
        **它给出的是"记录" , 不是"现在"** :
        想知道现在还通不通 , 应当去 maintPathStatus() 再探一次 .
    */
    /* 一致性 :
        竞写 : 存在 , 但只有"稍旧"的风险 . 本读取不加锁 ,
               读到的是一个完整值 , 可能是上一轮检查的结果 .
        原子性 : 单个引用的读取天然是原子的 .
    */
    public PathStatus getPathStatus() {
        return pathStatus;
    }

    /* 未初始化时为 null —— 那是"还没有目标 , 故还没有形态"的正常答案 . */
    public RepoType getRepoType() {
        return repoType;
    }

    /* 职责实现 :
        取得"已初始化"这一前提 , 未初始化即报错 .
    */
    /* 接口释意 :
        输入调用方动作的名字 , 仅用于错误信息 .
    */
    /* 接口职责 :
        凡是依赖 targetPath 的动作 ( 算还原根 , 维护状态 ) ,
        在未初始化的实例上都无意义 ; 与其抛一个 NPE ,
        不如明确说"这个 repo 还没被 init" .
    */
    private Path requireInitialized(String action) {
        if (targetPath == null) {
            throw new IllegalStateException(
                    action + " 需要已初始化的 repo , 但 repo " + repoId + " 尚未 init(targetPath)");
        }
        return targetPath;
    }
    /* 职责实现 :
        **用例七 : 维护本 repo 记录的路径可达状态** .
    */
    /* 接口释意 :
        无输入 ; 输出本次检查带来的**变化方向** ( 未变 / 刚失效 / 刚恢复 ) .
    */
    /* 接口职责 :
        三件事 , 且只有这三件 :
        一 , **探测** : 用系统工具问一次"这个路径现在还通吗" ;
        二 , **比对** : 把探测到的与自身记录的 pathStatus 比一比 ;
        三 , **记下** : 把新结论写进自己的 pathStatus , 并交出变化方向 .
        **判定要问两件事 , 不是一件** :
        一 , **它还在不在** ;
        二 , **我们还能不能读它** .
        原话 : "检查repo所影射的备份目标路径是否可以达到 ,
                是否有权限对文件进行读取操作" .
        **只查存在是不够的** : 一个目录可以存在 , 却对它没有读权限 ;
        此时若报"可达" , 备份便会在扫描途中失败 ,
        而状态却始终说正常 , 于是这个 repo 会被反复地备份 , 反复地失败 ,
        却始终没人知道它出了事 .
        **它不落库** : 本对象不认识持久化 ,
        写完这一笔的是编排方随后的 mapper.saveForMaintPthSts(repo) .
        原话 : "状态维护 不应该由于 repo 内部 调用 mapper 实现" .
        它也因此**不取锁** : 临界区里只剩一次探测与一次赋值 ,
        而"落库与内存一致"这条不变量已不在本对象手里 .
        竞写问题留到自动维护者落地时再议 .
    */
    /* 一致性 :
        竞写 : 存在 —— 自动维护者与用户手动触发会同时探同一个路径 .
               本阶段不处理 ( 本对象不取锁 ) ;
               由于它只是"探测 + 赋值" , 最坏结果是后写者覆盖先写者 ,
               而两者写的都是各自刚探测到的事实 , 不会产生幻觉值 .
        原子性 : 单次 volatile 赋值是原子的 .
                 它与随后的落库不是原子的 , 顺序应为
                 "先探测并赋值 → 再落库" , 失败时库里留着上一次的结论 .
    */
    public PathStatusChange maintPathStatus() {
        Path target = requireInitialized("maintainRepoPathStatus");

        PathStatus probedNow = java.nio.file.Files.exists(target)
                && java.nio.file.Files.isReadable(target)
                        ? PathStatus.REACHABLE
                        : PathStatus.UNREACHABLE;

        PathStatus recordedBefore = this.pathStatus;
        this.pathStatus = probedNow;

        if (recordedBefore == probedNow) {
            return PathStatusChange.UNCHANGED;
        }
        return probedNow == PathStatus.UNREACHABLE
                ? PathStatusChange.BECAME_UNREACHABLE
                : PathStatusChange.RECOVERED_REACHABLE;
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
        装载两张 chunk 引用表 , 供"清理无头 chunk"判定使用 .
    */
    /* 接口释意 :
        输入表1 ( 按版本分组的 chunkHash 集合 ) 与 chunk 仓库的 chunkHash 清单 .
    */
    /* 接口职责 :
        **包级私有** : 它只由 Mapper 的装配路径 ( Mapper.newRepoForCleanChunk ) 调用 ,
        外部无从给一个 Repo 硬塞两张表 —— 与"实例只由 Mapper 产出"同一条边界 .
        这是"用例显式加载"的落点 : 借装配方法的名字 , 一眼就知道付了多少内存 .
        **它不校验 , 不推断** : 交进来什么就是什么 .
    */
    /* 一致性 :
        竞写 : 与备份并发时 , 这两张表可能已不是最新 —— 由调用方的门锁负责 .
        原子性 : 单次赋值 .
    */
    void attachChunkRefTables(Map<Long, Set<String>> chunkRefByVersion,
            Set<String> chunkStoreHashes) {
        this.chunkRefByVersion = chunkRefByVersion == null ? null : new LinkedHashMap<>(chunkRefByVersion);
        this.chunkStoreHashes = chunkStoreHashes == null ? null : new LinkedHashSet<>(chunkStoreHashes);
    }

    /* 职责实现 :
        **用例六 : 扫出本 repo 的无头 chunk** , 记进 headlessChunkHashList .
    */
    /* 接口释意 :
        无输入 ; 输出本轮扫出多少个无头块 .
    */
    /* 接口职责 :
        **它只扫 , 不删** —— 这是它与上一版最大的不同 :
        一 , **比对** : 表1 里的 chunkHash ( 有人要的 ) 对 chunk 仓库清单里的 chunkHash
             ( 实际存着的 ) ; 前者没有而后者有的 , 就是无头 ;
        二 , **记账** : 把扫出的这些哈希记进 headlessChunkHashList ;
        三 , **交差** : 真正把它们从 表2 与 chunk 仓库里剔掉的是
            Mapper.saveForCleanHeadLessChunk(repo) —— 本组件写不了库 .
        **它不接收任何协作者** :
        既不要 chunkManager , 也不要 mapper . 无头判定需要的两样事实
        ( 表1 与仓库清单 ) 在装载时就已备齐 , 故这里不必再问谁要东西 .
        原话 : "mapper 不可以 被 repo 和 version 持有 , 也不可以被临时注入 ."
        **为什么"扫"与"删"分在两处** :
        删要同时动 表2 与 chunk 仓库 , 那是持久化的事 ;
        而"哪些该删"是业务判断 , 落在本组件 .
        判断留在业务对象 , 删除留给持久化 , 两边才各自说得清 .
    */
    /* 一致性 :
        竞写 : 与备份并发时 , 可能把刚写下、引用尚未落库的块判成无头 .
               本阶段不处理 , 由门锁负责 .
        原子性 : 扫描本身是纯内存比对 , 原子的 ;
                 但"扫出"与随后的"剔掉"不是 , 台账留在本对象身上 ,
                 中间失败只会留下"扫出来了但没删" , 下一次扫描会重来 .
    */
    public int cleanHeadlessChunk() {
        Map<Long, Set<String>> refTable = requireChunkRefTablesLoaded("清理无头 chunk");

        Set<String> live = new LinkedHashSet<>();
        refTable.values().forEach(live::addAll);

        Set<String> headless = new LinkedHashSet<>();
        for (String chunkHash : chunkStoreHashes) {
            if (!live.contains(chunkHash)) {
                headless.add(chunkHash);
            }
        }

        this.headlessChunkHashList = headless;
        return headless.size();
    }

    /* 职责实现 :
        交出本次扫出的无头 chunk 哈希清单 .
    */
    /* 接口释意 :
        无输入 ; 输出只读视图 . 从未清理过时为**空集合** .
    */
    /* 接口职责 :
        **必须是 public** : 本方法是 Repo 与 Mapper 的装配契约 ——
        Mapper.saveForCleanHeadLessChunk 要拿它去剔行 ,
        而 Mapper 的真实实现未必住在本包 .
        把构造器藏起来是边界 , 把契约也藏起来就是残废 .
    */
    public Set<String> headlessChunkHashList() {
        return headlessChunkHashList == null
                ? Set.of()
                : Collections.unmodifiableSet(headlessChunkHashList);
    }

    /* 职责实现 :
        告知本对象 : 那批无头块已经从库里剔掉了 , 可以销账 .
    */
    /* 接口职责 :
        只由 Mapper.saveForCleanHeadLessChunk 在剔完之后调用 ——
        否则同一个 Repo 被再 save 一次 , 会重复发同一批删除 .
        销账之后回到 null ( 常态 ) .
    */
    public void markHeadlessChunksPersisted() {
        this.headlessChunkHashList = null;
    }

    /* 职责实现 :
        校验表1 与 chunk 仓库清单确实已被装载 .
    */
    /* 接口职责 :
        与 Version.requireScope 同一条思路 : 让误用**当场炸** ,
        而不是安静地拿 null 当"没有无头块" , 交出一个"清理了 0 块"的假成功 .
        更危险的是反过来的误读 : 空表与"全部块都是无头"在代码里长得一模一样 .
    */
    private Map<Long, Set<String>> requireChunkRefTablesLoaded(String action) {
        if (chunkRefByVersion == null || chunkStoreHashes == null) {
            throw new IllegalStateException(action + " 需要先装载表1 与 chunk 仓库清单 : "
                    + "本 Repo 不是由 Mapper.getRepoForCleanChunk 装载的 . "
                    + "若放任它在空表上比对 , 会把全部 chunk 都判成无头 .");
        }
        return chunkRefByVersion;
    }
}
