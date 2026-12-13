package com.lsla.lslanoe.Domain.repository;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.concurrent.locks.ReentrantLock;

/* 组件释意 :
    Repo 是"一个被备份的目标"在内存中的**完整投影** .
    它把自己名下的一切都映射在内存里 : 身份 , 目标 , 名下的版本 ,
    以及目标路径当前是否可达 .
    它是核心业务对象 : 业务语义落在它身上 , 而不是落在它依赖的组件身上 .

    **它的实例只由 Mapper 产出** :
    Mapper 是本包的装配点 —— id 的分配 , 存储结构的建立 ,
    状态行的读取 , 全在 Mapper 内部完成 ,
    然后连同已装配好的协作对象一起 , 交给本类的构造器 .
    本类的构造器是包级私有的 , 故包外无从绕过 Mapper 造出一个 Repo .
    原话 : "repo不可在内部管理其他对象的生命周期 ,
            其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了 ,
            不需要其内部自行管理和管理其组件的生命周期" ;
           "repo和version都必须通过mapper组件来实例化" .

    **它不管理任何其他组件的生命周期** :
    它不创建 , 不销毁 , 也不替别的组件决定生死 ;
    它只管理自己的投影数据 , 并把该写的数据交给 Mapper 落库 .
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

    三 , **路径可达状态**
        即目标路径当前是通是断 . 它由本对象自己持有 ,
        但那把守它的锁同样在本对象手里 .

    **本对象不影射 chunk 身份缓存** :
    chunk 哈希与内部文件身份的对应关系 ( 表2 ) 属于 chunk 侧 ,
    是备份动作的输入 , 而非本对象的影射数据 .
    备份开始前由编排方取一份不可变快照 , 交给 Version , 与本对象无关 ;
    本对象不提供"取快照" 或 "刷新缓存" 的接口 ——
    那是一致性与竞写问题 , 不是业务对象的职责 .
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
    四 , **待删除标记** . 那是"伪删除"的凭据 , 详见 removeSelf .
*/
/* 职责和边界 :
    1. **本类的职责限于三件事** :
        一 , **完成 Repo 的初始化创建** ( 由 Mapper 装配时完成 , 创建阶段不进行备份 ) ;
        二 , **维护自身状态** ( maintainSelfStatus / tryMaintainSelfStatus ) ;
        三 , **伪删除自身** ( removeSelf ) .
       原话 : "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了 ,
               其现在只负责 完成Repo初始化创建(创建阶段不进行备份) ,
               和 维护自身状态(.miantainSelfStatus() . ) ; 以及伪删除自身" .
    2. **备份 , 还原 , 删版本三件事全部归 Version 自己** :
       本 Repo 不提供这三个入口 , 也不替别人管理别人的生命周期 .
       原话 : "首先repo 现在的职责 就是 进行 删除特定版本 , 还原特定版本 ,
               以及新产生备份都直接 交给 Version 自己处理" .
    3. **本 Repo 不动 chunk 文件仓库** :
       它的字节行与两张引用表 , 以及无头 chunk 的清理 , 全部归 ChunkManager ;
       本 Repo 既不自实现 , 也不提供任何 chunk 增删接口 .
       原先挂在本对象上的 cleanHeadlessChunk 已移走 ——
       "这个仓库整体现在对不对" 是 chunk 侧的职责 , 不是某个 repo 投影的职责 .
       原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
               我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    4. **本 Repo 不分配 repoId 与 versionId** , 那由 Mapper 负责 .
    5. **本 Repo 删除自身时 , 也不亲自删 chunk 行** :
       它只置下待删除标记 , 由 Mapper 的写回在级联清除里连同 chunk 行一并清掉 .
    6. **本 Repo 不替 Mapper 决定数据的去留** :
       删除时它只置下标记 , 由 Mapper 的一次写回扫描该标记并执行级联清除 ;
       它不直接去删引用表里的行 .
       原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
               这个接口内部会扫描这个标记 , 如果 isRemoved=true , 那么它就会将整个repo的全部数据删除掉" .
    7. **本 Repo 不持有任何其他组件** : 唯一的引用是 Mapper , 且只用于数据读写 .
       它不持有 Version 实例 , 不持有 chunk 组件 , 也不持有任何引擎 .
       原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
                不需要用什么 engine和 manager帮助其管理其数据" .
*/
/* 一致性 :
    **本组件曾是多把锁的持有者 , 如今只剩一把** .
    一 , **状态锁** ( 一把独立的 ReentrantLock ) :
        守着"内存中的状态 , 与数据库中该 repo 的状态行 , 永远是同一份 ,
        且每一次落库都按变化的先后次序发生" .
        原话 : "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
    二 , **落库次序** :
        状态检查坚持"先落库 , 后改内存" :
        落库失败 , 内存里的状态原封不动 , 二者仍同源 ;
        若反过来 , 落库失败时内存已经被改了 ,
        就会出现"内存说路径异常 , 库里说路径正常"的分裂 , 那才是真正的脏 .
    三 , **它不管 chunk 缓存的一致性** :
        本对象不持有 chunk 身份镜像 , 也不提供快照或刷新接口 .
        "备份期间身份分布必须定格" 这件事 ,
        由编排方在备份开始前取一次不可变快照来保证 ,
        而不是由业务对象背在身上 .
        原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
                直到本次备份结束后才统一由Version层更新缓存" .
    四 , **无头 chunk 的清理竞写已不归本对象** :
        它随 cleanHeadlessChunk 一并移交 ChunkManager ;
        chunk 字节与引用同在库里 , 事务覆盖得住 , 故那道最危险的闸门已坦平 .
        本对象不再对"什么时候扫 chunk"有任何发言权 .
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

    /* 守"状态与落库一致"这条不变量的锁 .
       它只管状态这一件事 ,
       备份锁已随备份窗口一同删除 , 故这把锁是本对象仅剩的一把 . */
    private final ReentrantLock statusLock = new ReentrantLock();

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

    /* 持久化抽象层 . 本 Repo 借它读写自身与自身历史 Version 在数据库中的数据 .
       它**不持有任何运行时状态** : 它只是一个数据通道 ,
       Version 实例的创建 , 装载 , 卸载 , 都由它按需完成 ,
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

    /* 职责实现 :
        装配一个 Repo 投影 .
    */
    /* 接口释意 :
        输入 repoId , 目标本体路径 ( **可为 null** ) , 创建时刻 ,
        名下各 version 的 id 列表 , 路径可达状态 , 以及持久化抽象层 .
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
        **本对象不是 chunk 缓存的持有者** :
        chunk 身份快照是备份动作的输入 , 由备份的编排方在开始前取一次 ,
        与本对象无关 .
        原话 : "repo不可在内部管理其他对象的生命周期 ,
                其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了" .
    */
    Repo(Long repoId, Path targetPath, Instant generateTime,
            List<Long> versionIds, Mapper.RepoStatusState status, Mapper mapper) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
        this.versionIds = versionIds == null ? List.of() : List.copyOf(versionIds);
        this.mapper = Objects.requireNonNull(mapper, "mapper");
        Objects.requireNonNull(status, "status");
        this.abnormal = status.abnormal();
        this.statusRevision = status.revision();
        this.lastCheckedAt = status.lastCheckedAt();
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
        **两种形态得到的是同一个东西 : "还原根"** ,
        把它原封不动交给 Version.restoreTo 即可 :
        目录型时 Version 会在它下面建目录树 ;
        单文件型时 Version 直接把它本身写成那个文件 .
        故调用方只需算一次输出根 , 不必自己分形态编排 .
        **形态知识只在本对象这里** : Version 不知道 RepoType ,
        它只依自身元信息 ( 文件夹结构是否为 null ) 反推 ,
        二者在"还原根"这一点上交汇 , 故不需要额外参数 .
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
        Path target = requireInitialized("maintainSelfStatus");
        boolean reachableNow = java.nio.file.Files.exists(target)
                && java.nio.file.Files.isReadable(target);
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
        实现Repo承诺的 删除 自身 , 彻底停止 对于影射的仓库的维护 , 并且删除Version数据的操作
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        删除本 Repo 的全部数据 , 使其不再被维护 .
        **本接口是"伪实现"** :
        它不亲自去删除任何一行数据 , 而是先在自己身上打一个待删除的标记 ,
        再由一次持久化写回 , 让持久化层扫描到这个标记 , 真正清除本 repo 的全部数据 .
        原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
                这个接口内部会扫描这个标记 , 如果 isRemoved=true , 那么它就会将整个repo的全部数据删除掉" .
        **它不调用任何一个 Version** :
        本对象对 version 是**假持有** —— 持有的是 versionId 集合 , 而非 Version 实例 ;
        它若要逐个删除 , 就得先把每个 Version 加载进内存 , 那既昂贵 , 又违背"假持有"的设计 .
        真正的级联清除 , 由持久化层依据 repoId 一次性完成 :
        其全部 version 的元信息 , 其全部 chunk 的行 ( 引用与**字节** ) ,
        其全部自动备份设置 , 以及其自身的记录 .
        原话 : "repo.removeSelf()不需要调用任何version" .
        **改存数据库之后 , 本接口只剩一步** :
        chunk 字节也是库里的行 , 故不存在"先清引用 , 再删文件"的第二步 ;
        一次级联清除就把引用与字节一并带走 ,
        中间不会出现任何悬挂态 .
        原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
                我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    */
    public void removeSelf() {
        /* 一 , 打标记 . 本对象自此进入待删除状态 . */
        this.isRemoved = true;

        /* 二 , 触发一次持久化写回 . 持久化层扫描到标记 , 便真正清除本 repo 的全部数据 :
           其名下全部 version 的元信息 , 其全部 chunk 的行 ( 引用与字节 ) ,
           其全部自动备份设置 , 以及其自身的记录 .
           **本对象不替持久化层删那些行** , 它只置标记与请求写回 . */
        mapper.save(this);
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

}
