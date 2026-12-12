package com.lsla.lslanoe.Domain.repository.Version.VersionMetaInfo;

import com.lsla.lslanoe.Domain.repository.Version.util.ChunkBoundaryDetector;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkRefWriter;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkFiles;

import java.io.IOException;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.Set;

/* 组件释意 :
    File 是 Repo 的某个特定 Version 下的众多文件中的**单个**文件在内存中的实例投影 .
    它是 Version 的子组件 : 一个 Version 由一棵 FolderStructure 与若干个 File 共同构成 ,
    二者合起来构成"一个历史版本的全貌" , 使该 Version 具备还原的能力 .
    它同时是**备份动作的执行单元** : Version 扫描出文件后 , 每个 File 各自完成
    "扫描自身元数据 -> 切分 -> 投票定身份 -> 维护 chunk 仓库与引用"这一整套动作 .
    之所以把备份下沉到 File , 是因为切分与投票在本质上只能以单个文件为单位进行 ,
    且切分过程必须逐块串行 , 无法在文件之间并行 .
    **切分与投票是 File 自身的机制** , 故以本类的静态方法承载 :
    二者都是"一个文件如何完成自己的备份"的组成部分 ,
    与"缓存怎么刷新" , "chunk 文件怎么存"互不相干 .
    依据 : "切分和投票的机制可以做成File的静态函数方法" ;
           "chunkRepository ... 其职责紧密依附于其影射的数据 , 而不管 chunk的切分 和 投票" ;
           "chunkCacheInRAM 持有的是 缓存 , 包括 chunk版本引用关系 chunkHash - versionId
            和 chunk与文件引用关系chunkHash-intnlFileId" .
*/
/* 影射的数据 :
    一 , 该文件在备份时刻的原文件属性
        即这个文件本身是什么样 : 字节数 , 最后修改时间 , POSIX 权限位 , 属主与属组 .
        原话 : "fileMetaDatas : a list . every Node 'fileMetaData' contains the meta data of each file in target folder ." .

    二 , 该文件在备份中产生的还原依据
        即这个文件的内容与位置 : 相对于备份目标根的相对路径 , 以及被切分后的 chunk 哈希顺序表 .
        还原时依此把 chunk 拼回原文件 , 并把文件放回正确的位置 .
        原话 : "chunkOdrList : a list . chunkHash in it , it's order just the file chunk order . for restore the file" ;
               "fileVersionInfos alse restore thie file's relative path of the folder , so can we put the file in the right place" .

    三 , 本软件赋予该文件的身份
        即这个文件在本软件眼中的身份 : 文件身份 , 内部身份 , 以及所属版本的 id .
        原话 : "sfcFileId : auto create" ; "intnlFileId : NULL keep just now" ; "versionId : = folder versionId" .

    四 , 备份所需的协作对象
        **本类不持有任何 chunk 部件** .
        备份期间所需的三样外部资源 , 以**参数**形式临时借入 ,
        本类自身不留存 :
        一 , **chunk 仓库路径** —— 新 chunk 字节的落盘处 ;
        二 , **身份识别缓存快照** —— 投票的唯一依据 , 不可变 , 各文件并发只读 ;
        三 , **本次备份内的去重集合** —— 并发切出同一块时 , 由认领到者负责写盘 .
        另有**引用登记的出口** ( ChunkRefWriter ) , 把表1 与表2 的登记交出去 .
        它们全部随本次备份消亡 , 备份一结束 , 便不再与本文件有关 .
        切分与投票则是本类自身的静态方法 , 无须向外部借 .
        依据 : "file 影射的数据 是 其影射的历史版本的文件的 基本信息 , 和真实匹配的身份 ,
                以及chunk仓库的写入权限 , 其本质上不应该 持有 真正的缓存" .
        **"chunk 仓库的写入权限"在此理解为行为上的权限 , 而非字段上的持有** :
        写入能力由参数在期间临时授予 , 备份一结束便随之收回 .
        原话 : "file。initBackUp()时写入chunk文件仓库 得依靠将这个组件的 引用层层传入 到file 里面作为临时引用 ,
                然后才能写 , 并且去重也得依靠这个组件" ;
               "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
*/
/* 拥有的状态 :
    一 , 初始化是否完成 . 初始化完成意味着本文件的内部身份已经确定 , 此后本对象不再接受身份的再次变更 .
        它由 initBackUp() 确立 . 它是一个状态变更 , 而非单纯的数据赋值 .
    二 , 本文件本次备份的 chunk 哈希顺序表 . 该表在 initBackUp() 逐块切分的过程中累积而成 ,
        initBackUp() 结束前它处于不断增长的状态 .
    三 , 投票过程中各候选身份所得的票数 . 它是 initBackUp() 内部的过程状态 , initBackUp() 结束后即失去意义 .
*/
/* 职责和边界 :
    职责 :
    1. 为 Version 的还原提供单个文件所需的全部信息 : 原文件属性 , 相对路径 , chunk 顺序表 , 文件身份 .
    2. 完成自身的备份 : 扫描自身元数据 , 切分自身内容 , 投票得出内部身份 ,
       维护本 Repo 的 chunk 仓库与 chunk 引用关系 .
    3. 把自身的内容输出到指定的路径下 . 这是它参与"整体 Version 还原"的方式 ,
       由 Version 依次调用本类的输出接口来完成整个版本的还原 .
    边界 :
    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 , 被 Version 调用 .
    2. 本类持有对 chunk 的引用 , 输出时依 chunk 哈希顺序表从 chunk 仓库读出内容并写出 .
       **chunk 仓库路径由调用方以参数传入** , 本类只是经由静态工具 ChunkFiles 行事 ,
       自身不留存该路径 , 也不知道 chunk 仓库在磁盘上的位置 .
       原话 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" ;
              "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
    3. 本类的输出能力不依赖 Version 的文件夹结构是否已经输出 .
       outPutFileToFolder 依赖 , outPutFileToPath 不依赖 .
    4. 本类不认识 Repo . 备份所需的资源经由 initBackUp() 的参数借入 ,
       由 Version 在备份期间转交 .
    5. **本类不持有真正的 chunk 缓存** , 只在 initBackUp() 执行期间经参数读入**缓存快照**用于投票 .
       原话 : "file ... 其本质上不应该 持有 真正的缓存 ,
               只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache" .
       这既出于职责边界 , 也出于正确性 : 若各文件在 initBackUp() 内各自改写缓存 ,
       则一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
       故投票所依据的始终是备份开始前定格的**那份**身份快照 ,
       而真正的刷新被推迟到备份提交之后 , 由 Repo 统一完成 .
       **快照是不可变的 , 故可被各 File 并发只读** , 投票结果不受线程调度影响 .
       原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
               直到本次备份结束后才统一由Version层更新缓存" .
    6. **本类不持有任何跨备份存活的去重凭据** . 判断"某块是否本次新出现"并裁决"由谁写盘" ,
       一律经由临时借入的**去重集合**完成 :
       该集合维护一个"无畏并发同时新增写"的集合 ,
       备份期间多个 File 并发切出同一块时 , 只有认领到它的那一个负责写盘 .
       原话 : "并且去重也得依靠这个组件" ;
              "多个file并发执行的情况下 , 判断该chunk是不是新增的 , 其实需要一个快速的支持多线程写安全的缓存 ,
               其刷新速度必须足够快 , 几乎就像是哈希表一样" ;
              "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
       原话 : "并且维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" ;
       该局部临时缓存由本次备份的调用方持有 , 它随本次备份存在 , 而非跨备份存活 .
    7. 本类不分配版本 id . 版本 id 由 Mapper 分配 , 经 Version 传入 .
    8. **本类不自行删除与销毁** . 其生命周期完全与 Version 绑定 ,
       随 Version 的卸载或删除一并结束 .
       原话 : "file 不进行自身的删除和销毁 , 其生命周期完全和version进行绑定" .
*/
/* 一致性 :
    **本类是备份动作的执行单元 , 也是并发最密的地方** ,
    因为一个版本里的多个文件会被并行地备份 .
    一 , **单个文件内部 , 切分必然是串行的** :
        切分要顺序读文件 , 块与块之间有前后依赖 ,
        故一个文件只由一个线程处理 , 不会被两个线程同时切 .
    二 , **文件之间是并行的 , 而并行之所以安全 , 靠三件事** :
        一 , 各 File 在备份期间**只读**那份身份快照 , 不改写它 ;
            快照在备份开始前定格 , 故投票结果不受线程调度影响 ;
        二 , 各 File 就"谁写这块 chunk"的争夺 ,
            被去重集合的原子认领裁决 ,
            只有认领到者负责写盘 , 其余的丢弃 ;
        三 , 各 File 的 chunk 哈希顺序表 , 各自独立 , 互不干扰 .
        原话 : "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" ;
               "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
                直到本次备份结束后才统一由Version层更新缓存" .
    三 , **本类的状态写入 , 只在初始化期间发生** :
        内部身份一旦确立 , 再次设置被视为无效 ,
        故"某个文件被两个线程同时初始化"也不会让它的身份摇摆 .
    四 , **本类写 chunk 仓库 , 但不写数据库** :
        备份期间新切出的 chunk 由本类直接写入 chunk 仓库 ,
        以"临时文件 + 原子改名"落盘 ;
        而两张引用表的登记则经由 ChunkRefWriter 交出去 ,
        本类自己不触碰数据库 .
        **次序不可颠倒** : 先写 chunk 文件 , 后登记引用 ;
        反了就会产生**悬挂引用** —— 表里还指着某个 chunk , 文件却没写全 ;
        还原时会读出错内容 , 且极难察觉 .
        宁可反过来 : 文件写了而引用没落 , 最坏只是留下无人引用的 chunk 文件 ,
        靠一次全量清除即可回收 ; 反过来则是永久损坏 .
        **备份失败时 , 磁盘上可能留下已写入的 chunk 文件** :
        它们因事务回滚而没有引用 , 是可回收的垃圾 , 不是损坏 .
    五 , **还原期间 , 本类只读** :
        它只从 chunk 仓库读字节 , 往输出目录写文件 , 不改写任何共享状态 .
        故多个文件并行还原 , 彼此不干扰 ;
        但它们写的是不同的目标路径 , 这一点由 Version 的编排保证 .
    六 , **本类的字段 , 只有 chunk 哈希顺序表是运行期增长的** :
        它在 initBackUp 的切分过程中逐块累积 ,
        故该字段的可见性需要留意 :
        它由**单个线程独占写入** ( 见上文第一条 ) ,
        而读取发生在切分结束之后 , 中间隔着一次同线程的写入 ,
        故不存在可见性问题 ;
        若将来改为多线程切分同一文件 , 就必须为它加上并发保护 .
*/
public class File {

    /* 默认最小块大小 : 64KB . 内容定义切分中 , 单块不得小于此值 . */
    public static final int DEFAULT_MIN_CHUNK_SIZE = 64 * 1024;

    /* 默认最大块大小 : 1MB . 内容定义切分中 , 单块不得大于此值 . */
    public static final int DEFAULT_MAX_CHUNK_SIZE = 1024 * 1024;

    /* 默认目标块大小 : 256KB . 实际块长由内容决定 , 但期望落在此值附近 . */
    public static final int DEFAULT_TARGET_CHUNK_SIZE = 256 * 1024;

    /* 阈值 : 命中数占比严格大于此值 , 才判定为已有文件的演进 . 原话 : "> 50 %" . */
    private static final double EVOLUTION_THRESHOLD = 0.5;

    /* 该文件相对于备份目标根的相对路径 . 还原时据此把文件放回正确的位置 . */
    private final Path relativePath;

    /* 该文件在备份时刻的字节数 . */
    private final long size;

    /* 该文件在备份时刻的最后修改时间 . 还原时据此恢复 . */
    private final Instant lastModifiedTime;

    /* 该文件的 POSIX 权限位 . 还原时据此恢复 , 使还原结果保持原有的可执行性 . 不支持 POSIX 时为空集 . */
    private final Set<PosixFilePermission> permissions;

    /* 该文件在备份时刻的属主用户名 . 不支持属主的系统上为 null . */
    private final String owner;

    /* 该文件在备份时刻的属组组名 . 不支持属组的系统上为 null . */
    private final String group;

    /* 该文件被切分后的 chunk 哈希顺序表 . 顺序即文件内 chunk 的先后顺序 . 还原时依此把 chunk 拼回原文件 .
       它在 initBackUp() 的切分过程中逐块累积 , 故为可变结构 ; 对外只读 . */
    private final List<String> chunkHashList = new ArrayList<>();

    /* 该文件的身份 . 由 FileIdGenerator 依"当前时刻 + 相对路径"生成 , 无需协调即可唯一 . */
    private final Long fileId;

    /* 该文件的内部身份 . 用于识别它是不是某个已有文件的演进版本 . 首次备份时为 null , 由投票机制确定 . */
    private Long intnlFileId;

    /* 该文件所属的版本 id . */
    private final Long versionId;

    /* 该文件所属的 Repo 的 id . 它与 versionId 同类 , 二者共同标定本文件的归属 .
       备份期间 , 本文件经由参数与 chunk 机制打交道 ;
       chunk 仓库路径是本 repo 专属的 , 故本文件无须持有一个自己的 chunk 仓库访问器 .
       原话 : "每个Repo只能和管理维护 自身的 chunk仓库 ,
               无法察觉其他repo的chunk仓库" . */
    private final Long repoId;

    /* 本文件的初始化是否完成 . 完成后不再接受身份的再次变更 . */
    private boolean isInitFinished;

    /* 职责实现 :
        构造一个文件的内存投影 .
    */
    /* 接口释意 :
        输入该文件的相对路径 , 原文件属性 , chunk 哈希顺序表 , 文件身份 id ,
        所属版本 id 与所属 repo id .
    */
    /* 接口职责 :
        建立本文件的还原依据 . 内部身份此时尚未确定 , 待 initBackUp() 中的投票机制确立 .
        **本构造器不接收任何 chunk 部件** : chunk 仓库路径 ,
        身份识别缓存快照 , 去重集合 , 与引用登记的出口 ,
        都是在 initBackUp() 执行期间**临时借入**的 ,
        本文件自身不留存它们的任何引用 .
        依据 : "file 影射的数据 是 其影射的历史版本的文件的 基本信息 , 和真实匹配的身份 ,
                以及chunk仓库的写入权限" .
        **两种构造场合** :
        一 , **扫描产出** : 由 Version 的静态扫描方法调用 ,
            此时 chunk 哈希顺序表为空 , 文件尚未初始化 ;
        二 , **从数据库加载** : 此时 chunk 哈希顺序表已有内容 ,
            文件已经完成过备份 .
        二者的差别只体现在 chunk 哈希顺序表上 , 故共用本构造器 .
    */
    public File(Path relativePath, long size, Instant lastModifiedTime,
            Set<PosixFilePermission> permissions, String owner, String group,
            List<String> chunkHashList, Long fileId, Long versionId, Long repoId) {
        this.relativePath = Objects.requireNonNull(relativePath, "relativePath");
        this.size = size;
        this.lastModifiedTime = Objects.requireNonNull(lastModifiedTime, "lastModifiedTime");
        this.permissions = permissions == null ? Set.of() : Set.copyOf(permissions);
        this.owner = owner;
        this.group = group;
        this.chunkHashList.addAll(chunkHashList == null ? List.of() : chunkHashList);
        this.fileId = Objects.requireNonNull(fileId, "fileId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
        this.repoId = Objects.requireNonNull(repoId, "repoId");
    }

    public Path getRelativePath() {
        return relativePath;
    }

    public long getSize() {
        return size;
    }

    public Instant getLastModifiedTime() {
        return lastModifiedTime;
    }

    /* 职责实现 :
        暴露该文件的 POSIX 权限位 .
    */
    /* 接口释意 :
        无输入 , 输出权限位集合的只读视图 .
    */
    /* 接口职责 :
        供 Version 在还原时恢复权限 , 使还原出的文件保持原有的可执行位与读写权限 .
    */
    public Set<PosixFilePermission> getPermissions() {
        return permissions;
    }

    public String getOwner() {
        return owner;
    }

    public String getGroup() {
        return group;
    }

    /* 职责实现 :
        暴露本文件被切分后的 chunk 哈希顺序表 .
    */
    /* 接口释意 :
        无输入 , 输出 chunk 哈希顺序表的只读视图 .
    */
    /* 接口职责 :
        供 Version 依此顺序把 chunk 拼回原文件 .
    */
    public List<String> getChunkHashList() {
        return Collections.unmodifiableList(chunkHashList);
    }

    /* 职责实现 :
        暴露本文件对 chunk 的引用 . 它是 chunk 哈希顺序表的另一种表述 ,
        说明本文件所持有的 chunk 即这些哈希所指向的那些 chunk .
    */
    /* 接口释意 :
        无输入 , 输出本文件引用的 chunk 哈希集合 .
    */
    /* 接口职责 :
        供 chunk 引用登记使用 .
    */
    public List<String> getChunkRefs() {
        return Collections.unmodifiableList(chunkHashList);
    }

    public Long getFileId() {
        return fileId;
    }

    public Long getIntnlFileId() {
        return intnlFileId;
    }

    public Long getVersionId() {
        return versionId;
    }

    public Long getRepoId() {
        return repoId;
    }

    /* 职责实现 :
        切分一个文件 , 逐块交出其内容哈希与块内容 . 这是 File 的切分机制 .
    */
    /* 接口释意 :
        输入待切分文件的路径 , 以及边界检测器 ;
        再输入每一块切出后被调用的回调 .
        输出该文件的 chunk 哈希顺序表 .
    */
    /* 接口职责 :
        **本方法是静态的** : 切分是"如何把一个文件变成若干块"的纯计算 ,
        不依赖任何 File 实例的状态 , 也不依赖任何 Repo .
        切分是逐块串行进行的 , 故单次调用只处理一个文件 ;
        但不同文件之间可以并行 , 各文件各自调用本方法 .
        切分采用**内容定义切分 ( CDC )** : 切点由内容自身的特征决定 ,
        而非按固定字节偏移 . 这是跨版本去重能够成立的前提 :
        若按固定长度切 , 则在文件开头插入几个字节 ,
        其后所有块的边界都会整体错位 , 同一份内容在不同备份中会切出完全不同的块 ,
        去重随之失效 .
        切分参数 ( 最小块长 , 最大块长 , 目标块长 ) 以区间而非单一值表达 ,
        这正是内容定义切分与定长切分的根本差别 :
        定长切分只有"块大小"一个数 , 内容定义切分则是"块大小的目标区间" ,
        实际块长由内容决定 , 落在该区间之内 .
        文件只读一遍 , 内存占用与单块大小同阶 , 与文件总长无关 .
        回调抛出的异常应向上传递 , 由调用方决定是否中断本次切分 .
        边界 : 不写 chunk 仓库 , 不投票 , 不触碰数据库 , 不认识版本 .
        切点算法由外部注入 , 使切点判定与切分流程解耦 , 二者可各自独立演进 .
    */
    public static List<String> cutIntoChunks(Path filePath,
            ChunkBoundaryDetector boundaryDetector, ChunkConsumer consumer)
            throws java.io.IOException {
        throw new UnsupportedOperationException("切分实现待补");
    }

    /* 职责实现 :
        以回调方式逐块交出切分结果 , 使块内容不被整体驻留 .
    */
    /* 接口释意 :
        输入待切分文件的路径 , 边界检测器 , 最小块长 , 最大块长 , 目标块长 ,
        以及每一块切出后被调用的回调 .
        输出该文件的 chunk 哈希顺序表 .
    */
    /* 接口职责 :
        这是切分机制的主干 . cutIntoChunks 是它的简化形态 ,
        适用于文件整体可驻留内存的场合 ;
        大文件的切分应走本方法 , 由回调逐块接收 , 内存占用与单块大小同阶 ,
        与文件总长无关 .
        读取文件 , 依内容定义切分逐块切出 ,
        每切出一块即刻以"内容哈希 + 块内容"调用回调 , 并把该块的哈希按顺序累积 ,
        全部切完后交出该文件的 chunk 哈希顺序表 .
        回调抛出的异常应向上传递 , 由调用方决定是否中断本次切分 .
    */
    public static List<String> forEachChunk(Path filePath,
            ChunkBoundaryDetector boundaryDetector, int minChunkSize, int maxChunkSize,
            int targetChunkSize, ChunkConsumer consumer) throws java.io.IOException {
        throw new UnsupportedOperationException("流式切分实现待补");
    }

    /* 职责实现 :
        投票判定一个文件应沿用哪个内部身份 . 这是 File 的投票机制 .
    */
    /* 接口释意 :
        输入本次切分的 chunk 哈希顺序表 , 本文件自身的 fileId ,
        以及各块 chunk 各自命中的内部文件身份 ;
        输出该文件应归属的内部文件身份 id .
    */
    /* 接口职责 :
        **本方法是静态的** : 投票的输入是"本文件切出了哪些 chunk"与
        "这些 chunk 各自命中了哪些身份" , 两者都不依赖某个 File 实例 .
        判据 : 统计各身份所得的票数 , 若最高票者占 chunk 总数的比例
        **严格大于** 50 % , 则本文件是该身份文件的演进 , 沿用该身份 ;
        否则本文件是全新文件 , 其内部身份取自身的 fileId .
        原话 : "get the intnlFileId / if the intnlFileId ocred most frquently count /
                versionFile's chunk count > 50 % , we thk this version file is evolved form that intnlFile .
                else auto create a intnlFile" .
        严格大于而非大于等于 , 依原话 "> 50 %" .
        chunk 总数为 0 ( 空文件 ) 时无票可投 , 直接取自身的 fileId .
        **计票在本方法内部完成** : 计票用的 VoteCounter 是本次投票的局部对象 ,
        由调用线程独占 , 不跨线程共享 .
        **本方法只读命中结果 , 绝不改写任何东西** :
        命中结果反映的是本次备份开始之前的身份分布 , 在本次备份期间必须保持不变 ,
        否则一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
        原话 : "file,initBackUp的 真实身份识别投票 需要 用到 这个 缓存快照" ;
               "提供一个hitCache(chunkHash)接口 , 返回 List<intnlFileId>" .
        边界 : 不切分 , 不写 chunk 仓库 , 不触碰数据库 , 不认识版本 .
    */
    public static Long voteOutIntnlFileId(List<String> chunkHashList, Long fileId,
            List<Long> hitIdentities) {
        throw new UnsupportedOperationException("投票实现待补");
    }

    /* 职责实现 :
        取得投票判定所用的阈值 .
    */
    /* 接口释意 :
        无输入 , 输出阈值 .
    */
    /* 接口职责 :
        供调用方了解判定口径 . 阈值为 0.5 , 即票数占比须严格大于它 .
    */
    public static double evolutionThreshold() {
        return EVOLUTION_THRESHOLD;
    }

    /* 组件释意 :
        单块切分结果的消费者 .
        以回调形式承载"块已切出 , 请接收"这一动作 .
    */
    /* 影射的数据 :
        无 . 只承载一个动作 .
    */
    /* 拥有的状态 :
        无 .
    */
    /* 职责和边界 :
        1. 接收一块的内容哈希与原始内容 .
        2. 边界 : 不认识文件 , 不认识 chunk 仓库 , 不认识版本 .
           接收方自行决定这批字节如何处置 .
    */
    @FunctionalInterface
    interface ChunkConsumer {
        /* 职责实现 :
            接收一个切好的块 .
        */
        /* 接口释意 :
            输入该块的内容哈希与该块的原始内容 .
        */
        /* 接口职责 :
            供切分动作在每切出一块时调用 . 典型用途是立即写入 chunk 仓库 ,
            使块内容不被长时间驻留 .
        */
        void accept(String chunkHash, byte[] content) throws IOException;
    }

    /* 职责实现 :
        状态变更 : 确立本文件的内部身份 , 并使初始化完成 .
    */
    /* 接口释意 :
        输入内部文件身份 id .
    */
    /* 接口职责 :
        由投票机制回填 . 该 id 表明本文件是某个已有内部文件身份的演进版本 ,
        借此跨版本识别出"同一个文件的不同次备份" .
        初始化完成之后 , 本接口的再次调用被视作无效 , 不改变任何数据 , 也不抛异常 .
    */
    void setIntnlFileId(Long intnlFileId) {
        if (isInitFinished) {
            return;
        }
        this.intnlFileId = intnlFileId;
        this.isInitFinished = true;
    }

    /* 职责实现 :
        实现原话中的 asFileIntnlFile() : 让 intnlFileId 取 fileId , 并使初始化完成 .
    */
    /* 接口释意 :
        无输入 , 返回内部身份等于文件身份的本文件 .
    */
    /* 接口职责 :
        为尚未拥有内部身份的文件确立初始身份 , 使其可以参与后续的 chunk 引用登记 .
        适用于该文件首次进入备份 , 或为空文件(无 chunk 可供投票)的情形 .
        初始化完成之后 , 本接口的再次调用被视作无效 , 不改变任何数据 , 也不抛异常 .
    */
    public File asFileIntnlFile() {
        if (isInitFinished) {
            return this;
        }
        this.intnlFileId = fileId;
        this.isInitFinished = true;
        return this;
    }

    /* 职责实现 :
        暴露本文件的初始化是否完成 .
    */
    /* 接口释意 :
        无输入 , 输出是否已完成初始化 .
    */
    /* 接口职责 :
        供 Version 判断本文件的内部身份是否已经确定 , 从而是否可以登记 chunk 引用 .
    */
    public boolean isInitFinished() {
        return isInitFinished;
    }

    /* 职责实现 :
        完成本文件的备份 . 即本文件的初始化动作 .
    */
    /* 接口释意 :
        输入待备份文件的绝对路径 . 该路径是本文件相对路径在目标根下的还原位置 ,
        即本文件自身的源文件位置 ;
        再输入本次备份所需的四样外部资源 :
        chunk 仓库路径 , 身份识别缓存快照 , 本次备份内的去重集合 ,
        与引用登记的出口 .
    */
    /* 接口职责 :
        本接口几乎完成了本文件的全部初始化 , 包含三件事 :
        一 , 切分与投票 : 以内容定义切分串行切分本文件 , 每切出一块即算出其 sha256 ;
            若该哈希在身份快照中命中某个已有身份 , 则为该身份记一票 ,
            并**丢弃该块字节** —— 视作去重 , 该块已在 chunk 仓库中 , 无需重写 ;
            但该哈希**仍须写入 chunk 哈希顺序表** , 否则还原时无法复原该块 .
            若该哈希未命中 , 则该块是本次备份新出现的 chunk :
            在去重集合上原子地认领它 —— 认领到者负责把字节写入本 Repo 的 chunk 仓库 ,
            未认领到者说明别的文件正巧切出了同一块 , 直接丢弃 ,
            但同样须把哈希写入 chunk 哈希顺序表 .
        二 , chunk 仓库维护 : 新出现的 chunk 在此过程中**直接写入**本 Repo 的 chunk 仓库 ,
            以"临时文件 + 原子改名"落盘 ,
            使读者要么看不到该 chunk , 要么看到完整的一份 .
        三 , 身份识别 : 依身份快照投票 , 产出本文件的内部身份 ,
            并在切分与投票全部完成后 ,
            把本文件用到的每个 chunk 经引用登记出口登记 ,
            最后置为初始化完成 .
        **次序不可颠倒** : 先写 chunk 文件 , 后登记引用 .
        反了就会产生**悬挂引用** —— 表里还指着某个 chunk , 文件却没写全 ;
        还原时会读出错内容 , 且极难察觉 .
        宁可反过来 : 文件写了而引用没落 , 最坏只是留下无人引用的 chunk 文件 ,
        靠一次全量清除即可回收 ; 反过来则是永久损坏 .
        原话 : "file。initBackUp()时写入chunk文件仓库 得依靠将这个组件的 引用层层传入 到file 里面作为临时引用 ,
                然后才能写 , 并且去重也得依靠这个组件" ;
               "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
        这些资源由 Version 层层向下传递 , 本文件自身不留存 .
        **它们只是本次备份期间的临时借用** :
        本类不持有其中任何部件 , 备份一结束 , 它们便不再与本文件有关 .
    */
    void initBackUp(Path sourceFilePath,
            Path chunkRepoPath,
            ChunkCacheSnapshot snapshot,
            java.util.Set<String> claimedHashes,
            ChunkRefWriter refWriter)
            throws java.io.IOException {
        throw new UnsupportedOperationException("文件备份初始化实现待补");
    }

    /* 职责实现 :
        把本文件输出到指定的路径下 .
    */
    /* 接口释意 :
        输入目标路径 , 该路径应当是可达的 , 以及本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        依本文件记录的 chunk 哈希顺序表 , 从 chunk 仓库逐个读出 chunk 并依序拼接 ,
        写出到目标路径 , 并恢复本文件在备份时刻的原文件属性 .
        本接口**不依赖 Version 的文件夹结构** , 只管输出到给定的可达路径下 .
        **chunk 仓库路径不在本类的掌握之中** : 它以参数形式临时传入 ,
        本类只是经由静态工具 ChunkFiles 把 chunk 字节读出来 .
    */
    public void outPutFileToPath(Path path, Path chunkRepoPath)
            throws java.io.IOException {
        Objects.requireNonNull(path, "path");
        Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        java.nio.file.Path parent = path.getParent();
        if (parent != null) {
            java.nio.file.Files.createDirectories(parent);
        }
        java.nio.file.Files.write(path, readContent(chunkRepoPath));
        reStoreMetaData(path);
    }

    /* 职责实现 :
        把本文件输出到指定目录结构下的它自己的位置 .
    */
    /* 接口释意 :
        输入该版本文件夹结构的输出根目录 , 以及本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        依本文件记录的相对路径 , 在给定的文件夹结构下定位到它自己的位置并输出 .
        **前置条件** : 该版本的文件夹结构必须已经被输出 , 且能够被找到 —— 否则报错 .
        因为本文件的落位完全依赖 relativePath , 若整体文件结构尚不存在 , 则无处安放 .
    */
    public void outPutFileToFolder(Path folderPath, Path chunkRepoPath)
            throws java.io.IOException {
        Objects.requireNonNull(folderPath, "folderPath");
        Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        Path target = folderPath.resolve(relativePath);
        Path parent = target.getParent();
        if (parent == null || !java.nio.file.Files.isDirectory(parent)) {
            throw new IllegalStateException(
                    "文件夹结构尚未输出 , 无法安放文件: " + relativePath + " , 期望其所在目录: " + parent);
        }
        outPutFileToPath(target, chunkRepoPath);
    }

    /* 职责实现 :
        读出本文件的完整内容 .
    */
    /* 接口释意 :
        输入本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        依本文件记录的 chunk 哈希顺序表 , 从 chunk 仓库逐个读出 chunk 并依序拼接 ,
        交予输出动作 .
        读取由静态工具 ChunkFiles 执行 : 本类不掌握 chunk 仓库路径 ,
        只把"该读哪一块"的要求交给它 .
    */
    private byte[] readContent(Path chunkRepoPath) throws java.io.IOException {
        java.io.ByteArrayOutputStream buffer = new java.io.ByteArrayOutputStream();
        for (String chunkHash : chunkHashList) {
            buffer.write(ChunkFiles.readChunk(chunkRepoPath, chunkHash));
        }
        return buffer.toByteArray();
    }

    /* 职责实现 :
        恢复本文件在备份时刻的原文件属性 .
    */
    /* 接口释意 :
        输入本文件在还原输出中的实际路径 .
    */
    /* 接口职责 :
        恢复最后修改时间与 POSIX 权限位 .
        权限位在不支持 POSIX 权限的系统上为空集 , 此时跳过 ;
        权限恢复失败时不影响还原的其余部分 .
    */
    private void reStoreMetaData(Path target) throws java.io.IOException {
        if (lastModifiedTime != null) {
            java.nio.file.Files.setLastModifiedTime(target,
                    java.nio.file.attribute.FileTime.from(lastModifiedTime));
        }
        if (!permissions.isEmpty()) {
            try {
                java.nio.file.Files.setPosixFilePermissions(target, permissions);
            } catch (java.io.IOException | UnsupportedOperationException e) {
                /* 权限恢复失败不影响还原的其余部分 . */
            }
        }
    }

}
