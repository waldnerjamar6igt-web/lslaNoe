package com.lsla.lslanoe.Domain.Repo.version;

import com.lsla.lslanoe.Domain.Repo.Enum.VersionState;
import com.lsla.lslanoe.Domain.Repo.chunk.FileRef;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    因为对于性能的考虑 , 将其从Repo中分离 . 在语义和思维逻辑上是Repo的一部分 .
    Version 是 其上级repo 在 备份其影射的目标 产生的历史版本 在内存中的单例影射 . 本质上较重 .
    它是 **VersionEngine 的子组件** : Version 的创建 , 加载 , 只读加载与卸载 ,
    全部由 VersionEngine 统一管理 , 本类不自行决定自己何时被造出 , 何时被销毁 .
    原话 : "Version这个对象的 生命周期比较复杂 , 我认为需要 组建来管理Version的生命周期 ,
            包括 创建 , 懒加载 , 只读加载(此时Version不允许写操作) , 和 卸载" .
    **它同时是"目标树扫描"这件事的归属者** :
    扫描由本类的静态方法 scanTargetTree 承担 , 它产出本版本的文件夹结构
    与全部未初始化的 File .
    之所以收在本类而非另立组件 , 是因为扫描的产物正是"一个版本的全貌" ,
    而"版本的全貌"是本类的固有物 ;
    且扫描结果只依赖目标树与 versionId , 不依赖任何实例状态 , 故它是静态方法 .
*/
/* 持有的数据 :
    持有其所对应的历史下的 文件结构 , 文件的基本数据metaData , 并且持有每个文件切片后的chunk顺序表,因此具有将其还原的能力 ,
    但因为同一个Repo下的不同Version共用同一个chunk仓库(Repo与Version各自持有它的路径) , 所有Version的还原得借助Repo .

    五 , 它的两条工作路径
        即**备份目标根路径** ( 它备份的是哪棵树 ) , 与**chunk 仓库路径** ( chunk 存在哪 ) .
        这两条路径在版本创建时便已确定 , 随版本一同落库 ;
        备份所需的全部信息 , 版本自己都持有 ,
        故 initBackUp() 不必接收任何参数 .
        依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分 ,
                所以 version.initBackUp() 这个接口 不需要传入参数" .

    一 , 自身的身份与产生时刻
        即本版本是谁的 , 它是哪一版 , 它是什么时候产生的 .

    二 , 该历史版本的全貌
        即这个版本里有哪些目录 , 每个目录什么样 , 有哪些文件 , 每个文件什么样 ,
        以及每个文件的内容被切成了哪些 chunk .
        承载它的两个子组件是 FolderStructure 与 File .

    关于 lazyLoad : 元信息的**权威副本在数据库** . Version 实例在未加载时是空壳(只有 id 与归属) ,
    经加载之后 , 内存中才持有上述文件夹结构与文件 , 且还原只依赖内存中的这份数据 .
    用户原话 : "metaData 应该是 在 不加载的时候 只是在 DB里面 , 加载的时候 同时在DB和 内存里面 ,
    还原依靠的是内存中的Version的 metaData , 文件结构 和 chunkHash顺序表" .
*/
/* 拥有的状态 :
    一 , 初始化是否完成 . 未初始化的版本不得参与还原 .
        它由备份填充或从数据库加载时确立 .
    二 , 当前状态 . 即未初始化 , 已加载可写 , 已加载只读 .
        状态迁移由 VersionEngine 驱动 , 本类只依据它决定放行哪些写入 .
*/
/* 职责和边界 :
    配合Repo所有的chunk文件 , 利用Version 自身的数据 , 将 repo的历史形态 还原到 指定路径下 .

    边界 :
    1. 只使用内存中已加载的元信息完成还原 , 还原过程中不回查数据库 .
    2. 只读自己的 chunk 仓库 , 只写输出目录 , 不触碰备份目标路径 .
    3. **备份与还原由其所有者 Repo 调用** .
       原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
              versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
              然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
       故本类的 initBackUp 与 restoreTo 是 public , 由 Repo 直接调用 ;
       但外部不得绕过 Repo 直接使用本类做任何事 .
    4. 构造器对外可见 , 是因为持久化层与 VersionEngine 需要据此产出
       "已分配 id 但未初始化"或"已持有元信息"的实例 ;
       但外部不得绕过 Repo 直接使用本类做任何事 .
    5. 输出的实质动作由子组件完成 : 目录结构由 FolderStructure 输出 , 文件由 File 输出 ,
       本类只负责编排它们的先后次序 .
    6. **本类只读内存缓存 , 绝对不改写它** .
       原话 : "我认为Version 和 file 这两个组件 的 职责 应该 改一下 ,
              就是他们都只能读缓存 , 绝对不应该让他们改写缓存" .
       故本类的 initBackUp 只**产出**汇总结果 , 由调用方转交 chunk 仓库组件统一落库 .
    7. **本类不持有 chunk 部件** . 备份期间所需的内存缓存 , 会话去重集 ,
       一律经由备份会话短暂借用 ;
       切分与投票是 File 自身的机制 , 不经本类转交 .
       **但本类持有 chunk 仓库路径** : 它把这条路径传给各 File ,
       使各 File 得以把新 chunk 写入仓库 . 本类自身不对 chunk 文件作直接写操作 .
    8. **本类不自行创建 Version** . 它的创建必须经由 VersionEngine ,
       因为 Version 的生命周期由 VersionEngine 统一管理 .
    9. **本类不自行删除自己** . 它的销毁随 VersionEngine 的卸载与删除一并发生 .
    10. **扫描由本类的静态方法承担** , 产出本版本的文件夹结构与全部未初始化的 File .
        扫描只读目标树 , 不写任何东西 ; 它不切分文件 , 不写 chunk 仓库 , 不改写缓存 ,
        不触碰数据库 . 这些是各 File 自身的职责 .
    11. **本类不写数据库** :
        本包 ( version ) 根本不导入任何持久化相关的类型 ,
        数据库的访问路径对本包不存在 , 而非"存在但不使用" .
        备份产生的数据由 VersionEngine 在卸载时持久化 ,
        备份过程中的 chunk 引用由 chunk 仓库组件统一落库 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 versionEngine.unLoadVersion(repoId) 实现" .
*/

public class Version {

    /* 本版本所属的 Repo 的 id . 版本语义上是 Repo 的一部分 , 故需要持有归属 . */
    private final Long repoId;

    /* 本版本的 id . 由 Repository 分配 . */
    private final Long versionId;

    /* 本版本的产生时间 . 第一域查看版本具体信息要显示该字段 . */
    private final Instant generateTime;

    /* 本版本的备份目标根路径 . 备份时据此扫描目标树 , 还原时不用 .
       它在 Version 创建时就被写入 , 因为一个版本所备份的内容 ,
       自其诞生起就是确定的 , 不该等到备份那一刻才去查 .
       依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
               同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分" . */
    private final Path targetPath;

    /* 本 Repo 的 chunk 仓库路径 . 本版本在备份时借它写入新 chunk ,
       在还原时借它读回 chunk 内容 .
       **Version 持有它 , 但本类自身不对 chunk 文件作任何直接写操作** :
       备份时的写入由各 File 完成 , 还原时的读取由各 File 完成 ;
       Version 只是把这条路径往下传 .
       依据 : "version持有这个路径 , 其可以对其进行写入操作 ,
               关键就是 file.initBackUp接口 应该传入 chunk文件路径 ,
               这样才能让file 新增chunk . 但是version目前本体 应该还不需要对 chunk文件进行直接写操作" . */
    private final Path chunkRepoPath;

    /* 本版本的文件夹结构 . 还原时据此重建目录结构与各目录的原文件属性 . */
    private FolderStructure folderStructure;

    /* 本版本内每个文件的内存投影 . 还原时据此重建每个文件 . */
    private List<File> files = List.of();

    /* 本版本是否已经被初始化并填充过数据 . 未初始化的版本不得参与还原 . */
    private boolean initialized;

    /* 本版本当前的状态 . 即未初始化 , 已初始化 .
       未初始化的版本可以被备份 , 但不可被还原 ;
       已初始化的版本可以被还原 , 但不可被重复备份 . */
    private VersionState state = VersionState.UNINITIALIZED;

    /* 职责实现 :
        构造一个空壳版本对象 . 用于"已分配 id 但尚未初始化"的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 ,
        本版本的备份目标根路径 , 以及本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        建立版本的身份信息与它的两个工作路径 .
        文件夹结构与文件在此尚不存在 , 它们在备份填充或从数据库加载时才有 .
        **目标根路径在构造时即已确定** : 它随版本的诞生一同落入数据库 ,
        版本备份的是哪个路径 , 自其诞生起就是确定的事实 ,
        不该等到备份那一刻才去查 .
        依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分" .
    */
    public Version(Long repoId, Long versionId, Instant generateTime,
            Path targetPath, Path chunkRepoPath) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
        this.targetPath = Objects.requireNonNull(targetPath, "targetPath");
        this.chunkRepoPath = Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
    }

    /* 职责实现 :
        构造一个已持有元信息的版本对象 . 用于从数据库加载的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 , 备份目标根路径 ,
        chunk 仓库路径 , 文件夹结构 , 文件列表 .
    */
    /* 接口职责 :
        使本版本一经构造即持有还原所需的全部元信息 , 自此处于已初始化状态 ,
        可以直接参与还原 . 元信息的组装收在本类内部 , 使调用方只需提供数据而无须触碰本类的内部状态 .
    */
    public Version(Long repoId, Long versionId, Instant generateTime,
            Path targetPath, Path chunkRepoPath,
            FolderStructure folderStructure, List<File> files) {
        this(repoId, versionId, generateTime, targetPath, chunkRepoPath);
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
        this.initialized = true;
        this.state = VersionState.INITIALIZED;
    }

    /* 职责实现 :
        取得本版本的备份目标根路径 .
    */
    /* 接口释意 :
        无输入 , 输出目标根路径 .
    */
    /* 接口职责 :
        供备份时扫描目标树 . 它随版本的诞生一同确定 ,
        是"这个版本备份的是哪棵树"的唯一依据 .
    */
    public Path getTargetPath() {
        return targetPath;
    }

    /* 职责实现 :
        取得本 Repo 的 chunk 仓库路径 .
    */
    /* 接口释意 :
        无输入 , 输出 chunk 仓库路径 .
    */
    /* 接口职责 :
        供备份时令各 File 写入新 chunk , 还原时令各 File 读回 chunk 内容 .
        本类自身不对 chunk 文件作直接写操作 , 只把这条路径往下传 .
    */
    public Path getChunkRepoPath() {
        return chunkRepoPath;
    }

    public Long getRepoId() {
        return repoId;
    }

    public Long getVersionId() {
        return versionId;
    }

    public Instant getGenerateTime() {
        return generateTime;
    }

    public FolderStructure getFolderStructure() {
        return folderStructure;
    }

    public List<File> getFiles() {
        return Collections.unmodifiableList(files);
    }

    public boolean isInitialized() {
        return initialized;
    }

    public VersionState getState() {
        return state;
    }

    /* 职责实现 :
        扫描备份目标树 , 产出本版本的文件夹结构与全部未初始化的 File .
    */
    /* 接口释意 :
        输入备份目标根路径 , 以及本版本的 versionId ;
        输出本次扫描的结果 .
    */
    /* 接口职责 :
        本方法是**静态**的 , 因为它不依赖本类的任何实例状态 :
        扫描的结果完全由"目标树长什么样"与"这批文件属于哪个版本"决定 ,
        与某个具体 Version 实例无关 . 它是一个纯函数 .
        它产出两样东西 :
        一 , **文件夹结构** : 目标目录树的投影 . 根节点代表目标根本身 ,
            它的相对路径为空 ; 其下各级子目录依相对路径定位 .
            **若备份目标是一个文件而非目录 , 则没有文件夹结构 , 该项为 null** .
        二 , **全部未初始化的 File** : 目标树中每一个常规文件的内存投影 .
            它们已持有相对路径 , 原文件属性 , 文件身份与所属版本 id ,
            但**尚未初始化** : chunk 哈希顺序表为空 , 内部身份为 null ,
            尚未完成切分与投票 . 切分与投票由各 File 自身的 initBackUp() 完成 .
        **相对路径的基准是备份目标根本身** :
        若目标为目录 /a/b/c , 则其中的 /a/b/c/x/y.txt 的相对路径是 x/y.txt ,
        不含目录名 c —— 目录名由还原时的输出根承担 .
        若目标为单个文件 /a/b/notes.txt , 则该文件的相对路径是 notes.txt .
        文件身份由 FileIdGenerator 依"当前时刻 + 相对路径"生成 , 无需协调即可唯一 ,
        故本方法无须向数据库取号 .
        **符号链接直接跳过** : 不跟随 , 也不入清单 . 跟随链接会使同一份内容
        以多条路径重复入账 , 且可能绕出目标根 , 破坏"备份范围 = 目标根"的约定 .
        **本方法只读目标树 , 不写任何东西** :
        它不切分文件 , 不写 chunk 仓库 , 不改写缓存 , 不触碰数据库 .
        本方法只负责"这个版本里有哪些目录 , 有哪些文件 , 它们各自是什么样" ,
        至于文件的内容如何切分入库 , 那是各 File 自身的职责 .
        失败场景 : 目标路径不可达 , 或遍历过程中遇到不可读的条目 , 抛出 IOException .
    */
    public static ScanResult scanTargetTree(Path targetRootPath, Long versionId)
            throws java.io.IOException {
        throw new UnsupportedOperationException("目标树扫描实现待补");
    }

    /* 组件释意 :
        一次目标树扫描的结果 .
    */
    /* 持有的数据 :
        一 , 扫描得到的文件夹结构 . 目标为单个文件时为 null .
        二 , 扫描得到的全部 File , 均处于未初始化状态 .
    */
    /* 拥有的状态 :
        无 . 不可变值对象 .
    */
    /* 职责和边界 :
        1. 只承载一次扫描的产出 , 供 Version 在备份开始时填充自身 .
        2. 边界 : 不触碰文件系统 , 不触碰数据库 , 不触碰 chunk 机制 .
           它只是数据的搬运 .
    */
    public record ScanResult(FolderStructure folderStructure, List<File> files) {
    }

    /* 职责实现 :
        检查本版本当前是否允许写入 .
    */
    /* 接口释意 :
        无输入 , 输出是否允许写入 .
    */
    /* 接口职责 :
        供本类的各写入动作在动作开始前自查 .
        只有尚未初始化的版本才允许写入 —— 已完成备份的版本 ,
        其元信息是既成事实 , 不可再改 .
    */
    private boolean isWritable() {
        return state == VersionState.UNINITIALIZED;
    }

    /* 职责实现 :
        状态变更 : 标记本版本已被初始化 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        在本版本完成备份时调用 , 表示本版本自此持有还原所需的全部元信息 ,
        状态由未初始化转为已初始化 .
        **本方法为 public , 但只能由 VersionEngine 调用** :
        VersionEngine 与本类分处两个包 ( Domain.Repo 与 Domain.Repo.version ) ,
        package-private 在这里无法覆盖到调用方 , 故以 public 加调用者约束的方式表达 .
        外部不得绕过 VersionEngine 自行改变本类的状态 .
    */
    public void markInitialized() {
        if (!isWritable()) {
            throw new IllegalStateException(
                    "version 当前状态不允许标记初始化: " + versionId + " , 状态: " + state);
        }
        this.initialized = true;
        this.state = VersionState.INITIALIZED;
    }

    /* 职责实现 :
        状态变更 : 填充本版本的文件夹结构与文件 .
    */
    /* 接口释意 :
        输入文件夹结构与文件列表 .
    */
    /* 接口职责 :
        在扫描与切分完成后调用 , 使本版本具备还原能力 .
        **本方法为 public , 但只能由 VersionEngine 调用** . 同 markInitialized .
    */
    public void fill(FolderStructure folderStructure, List<File> files) {
        if (!isWritable()) {
            throw new IllegalStateException(
                    "version 当前状态不允许填充: " + versionId + " , 状态: " + state);
        }
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
        this.initialized = true;
        this.state = VersionState.INITIALIZED;
    }

    /* 职责实现 :
        完成本版本的备份 , 并产出本次备份的汇总结果 .
    */
    /* 接口释意 :
        无输入 . 输出本次备份的汇总结果 .
    */
    /* 接口职责 :
        本接口完成"一个版本从无到有"的全过程 , 它是备份的关键动作 .
        它把此前分散在 Version 之上的初始化编排收纳进来 , 使"备份"这一动作
        在调用者看来是**一个 Version 完成它自己的备份** , 而非调用者代它编排若干步骤 .

        **本接口只做内存中的初始化 , 不写数据库** :
        它把本版本实例化出来 , 扫描目标树 , 令各 File 完成切分与投票 ,
        把新 chunk 写入 chunk 仓库 , 并产出待刷新的缓存数据 .
        本版本备份产生的一切数据 ( 文件夹结构 , 全部文件的基本信息 ,
        文件的历史身份 , chunk 哈希顺序表 ) 的**持久化 ,
        由 VersionEngine.unLoadVersion(repoId) 完成** .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 versionEngine.unLoadVersion(repoId) 实现" .
        之所以如此分工 : 本接口的产出是一批"尚未落库"的数据 ,
        若在此处就写库 , 那么一旦后续的缓存刷新失败 , 库里就留下一个
        与 chunk 仓库不一致的版本 ; 分开之后 , 卸载时才统一落库 ,
        内存与数据库的边界因而清晰 .

        其内部包含三部分 :
        一 , **扫描** : 调用本类的静态方法 scanTargetTree , 遍历目标树 ,
            产出本版本的文件夹结构与全部 File .
            此时的 File 均未初始化 : 它们已持有相对路径与文件身份 ,
            但没有 chunk 哈希顺序表 , 也没有内部身份 .
        二 , **建立备份会话** : 由 chunk 仓库组件开启一次备份会话 ,
            它承载本次备份所需的全部 chunk 协作对象 ,
            并**新建**会话去重集 ChunkDedupSet .
            会话的生命周期等于本次 version 整体备份操作 :
            备份结束 , 它连同其去重集一并被丢弃 , 绝不跨版本留存 .
            原话 : "必须得在version并发file备份的时候就开始维护一个chunkHash
                    支持多线程查写安全的哈希无序集" ;
                   "维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" .
        三 , **逐文件备份** : 多线程地调用各 File 的 initBackUp() , 使每个文件各自完成
                切分 , 投票 , chunk 仓库维护与身份识别 .
                文件之间可以并行 , 因为单个文件内部的切分必然是串行的 ;
                而并行之所以安全 , 是因为各 File 在此期间**只读**内存缓存 , 不改写它 ,
                且各 File 就"谁写这块 chunk"凭据的争夺被会话去重集原子地裁决 ,
                不依赖线程调度 .
                投票所依据的始终是上一次备份留下的身份快照 , 结果不受线程调度影响 .
        **本接口不改写 chunk 缓存 , 也不写 chunk 的引用关系** :
        那属于缓存与引用关系的维护 , 归 chunk 仓库组件承担 .
        本接口只**产出**汇总结果 , 交由调用方转交 chunk 仓库组件统一落库 .
        **本接口写入 chunk 仓库** : 备份过程中新出现的 chunk ,
        由各 File 写入本 Repo 的 chunk 文件仓库 . 这不是数据库写入 , 不违反上述分工 .
        汇总结果含三部分 :
        一 , 本版本全部文件各自用到的 chunk 哈希顺序表 , 与其内部身份 ;
        二 , 本版本全部文件的 chunk 哈希顺序表**去重**后的集合 ;
        三 , 本版本的 versionId .
        去重后的集合供 chunk 仓库组件登记"这些 chunk 属于本版本"时使用 ;
        若不先去重 , 同一个 chunk 被本版本的多个文件共用时会重复登记 .
        **本接口无参数** : 备份所需的全部信息 , 本版本自己都持有 :
        一 , **备份目标根路径** ( targetPath ) : 它在版本创建时即随其一同落库 ,
            因为一个版本备份的是哪棵树 , 自其诞生起就是确定的事实 ;
        二 , **chunk 仓库路径** ( chunkRepoPath ) : 它由本 Repo 的 chunk 仓库组件独占 ,
            在版本创建时注入 ;
        三 , **chunk 协作对象** : 备份会话由 chunk 仓库组件开启 ,
            本版本向它索取即可 , 无须由外部传入 .
        依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分 ,
                所以 version.initBackUp() 这个接口 不需要传入参数" .
        本接口只可在**尚未初始化**时调用 ; 已完成备份的版本调用本接口将被拒绝 .
    */
    public BackUpSummary initBackUp() throws java.io.IOException {
        if (!isWritable()) {
            throw new IllegalStateException(
                    "version 当前状态不允许备份: " + versionId + " , 状态: " + state);
        }
        if (initialized) {
            throw new IllegalStateException("version 已完成备份, 不可重复备份: " + versionId);
        }
        throw new UnsupportedOperationException("版本备份实现待补");
    }

    /* 组件释意 :
        一次备份的汇总结果 .
    */
    /* 持有的数据 :
        一 , 本版本全部文件各自用到的 chunk 哈希顺序表 , 与其内部身份 .
        二 , 本版本全部文件的 chunk 哈希顺序表去重后的集合 .
        三 , 本版本的 versionId .
    */
    /* 拥有的状态 :
        无 . 不可变值对象 .
    */
    /* 职责和边界 :
        1. 只承载一次备份的产出 , 供调用方转交 chunk 仓库组件统一落库 .
        2. 边界 : 不触碰数据库与内存缓存 . 它只是数据的搬运 ,
           真正改写缓存的动作由 chunk 仓库组件完成 .
    */
    public record BackUpSummary(List<FileRef> fileRefs, List<String> chunkHashList, Long versionId) {
    }


    /* 职责实现 :
        实现Version承诺的 将Version整体还原到指定路径下 .(需要Repo调用和协助)
    */
    /* 接口释意 :
        输入还原输出目录 .
    */
    /* 接口职责 :
        整体还原的编排 : 第一步输出本版本的文件夹结构 ;
        第二步逐个输出本版本内的文件 , 文件依其相对路径在已输出的文件夹结构中定位 ;
        第三步在全部文件写入完毕之后 , 恢复各文件夹的属性 .
        **chunk 仓库路径由本版本自己持有** , 交给各 File ,
        由它们自行依 chunk 哈希顺序表读出内容并写出 .
        故本接口无需再收这个参数 —— 版本自身知道 chunk 仓库在哪 .
        依据 : "version持有这个路径 , 其可以对其进行写入操作 ,
                关键就是 file.initBackUp接口 应该传入 chunk文件路径 ,
                这样才能让file 新增chunk" .
        **本接口为 public , 但只能经由其所有者 Repo 调用** :
        外部不得绕过 Repo 直接使用本类做任何事 .
        原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
                versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
                然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
    */
    public void restoreTo(Path targetPath) throws java.io.IOException {
        Objects.requireNonNull(targetPath, "targetPath");
        if (!initialized) {
            throw new IllegalStateException("version 尚未初始化, 不能还原: " + versionId);
        }
        if (state == VersionState.UNINITIALIZED) {
            throw new IllegalStateException("version 尚未装载, 不能还原: " + versionId);
        }
        java.nio.file.Files.createDirectories(targetPath);
        if (folderStructure != null) {
            folderStructure.outPutFolderStructureTo(targetPath);
        }
        for (File file : files) {
            file.outPutFileToFolder(targetPath, chunkRepoPath);
        }
        if (folderStructure != null) {
            folderStructure.outPutFolderMetaData(targetPath);
        }
    }

    /* 职责实现 :
        删除自身, 即删除历史 . (在Repo调用下)
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        清除本版本在内存中持有的元信息 , 并置为未初始化状态 .
        **本方法由 VersionEngine 在删除版本时调用** :
        Version 的生命周期归 VersionEngine 管 , 本类不自行决定自己的生死 .
        本类同样**不自行从数据库中删除自己的记录** ,
        那是持久化层的职责 ; 本方法只清内存 .
        本版本在数据库中的记录与 chunk 引用关系的清理由 Repository 与 chunk 支撑门面另行完成 .
        **本方法为 public , 但只能由 VersionEngine 调用** . 同 markLoaded .
    */
    public void removeSelf() {
        this.folderStructure = null;
        this.files = List.of();
        this.initialized = false;
    }

}
