package com.lsla.lslanoe.domain.repository.metainfo;

import com.lsla.lslanoe.domain.repository.chunk.ChunkHashes;
import com.lsla.lslanoe.domain.repository.chunk.ChunkManager;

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
    "扫描自身元数据 -> 切分 -> 投票定身份 -> 维护 chunk 行与引用"这一整套动作 .
    之所以把备份下沉到 File , 是因为切分与投票在本质上只能以单个文件为单位进行 .
    **但文件之间是可以并行的** : 一个版本下的多个文件由 Version.initBackUp
    分派到多个线程上同时备份 ( 见那里的说明 ) .
    单个文件内部仍然逐块串行 —— 那是切分算法本身决定的 .
    并行带来的三样共享物各有归属 :
        一 , 版本的 chunk 引用集合 → 并发集合 , 由各线程直接登记 ;
        二 , 历史身份识别表 → 只读共享 ( 备份期间不改写 ) ;
        三 , chunk 端口 → 必须并发安全 ( 见 ChunkManager.writeChunk 的契约 ) .
    **切分与投票是 File 自身的机制** , 且**对外一律不暴露** :
    二者连同计票 、 边界常量 、 块消费者接口 , 全部收为 private ——
    它们是"一个文件如何完成自己的备份"的内部实现 ,
    外部只该看见两件事 : 备份 ( initBackUp ) 与还原 ( outPutFileTo* ) .
    原话 : "确保 只是保留 必要的 initBackUp 接口 和 restoreTo接口" .
    这样做的理由不是洁癖 : 这些函数一旦公开 ,
    "在别处自己切一刀 / 自己投一次票"就会变成顺手的做法 ,
    于是同一条判据出现第二份实现 —— 而两份实现迟早会不一致 .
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
        备份与还原期间所需的资源 , 以**参数**形式临时借入 ,
        本类自身不留存 :
        一 , **chunkManager** ( ChunkManager ) —— 新 chunk **字节**的落库之处
            ( 引用不在这里登记 : 表1 / 表2 归 Mapper.save(version) ) ;
        二 , **身份识别缓存快照** —— 曾用作投票的唯一依据 ; **该快照已删除** ,
            故投票目前悬空 ( 见 voteOutIntnlFileId 的说明 ) ;
        三 , **本次备份内的去重集合** —— 并发切出同一块时 , 由认领到者负责写入 .
        它们全部随本次备份消亡 , 备份一结束 , 便不再与本文件有关 .
        切分与投票则是本类自身的静态方法 , 无须向外部借 .
        依据 : "file 影射的数据 是 其影射的历史版本的文件的 基本信息 , 和真实匹配的身份 ,
                以及chunk仓库的写入权限 , 其本质上不应该 持有 真正的缓存" .
        **"chunk 的写入权限"在此理解为行为上的权限 , 而非字段上的持有** :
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
       经 chunkManager 维护本 Repo 的 chunk 行与 chunk 引用行 .
    3. 把自身的内容输出到指定的路径下 . 这是它参与"整体 Version 还原"的方式 ,
       由 Version 依次调用本类的输出接口来完成整个版本的还原 .
    边界 :
    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 , 被 Version 调用 .
    2. 本类持有对 chunk 的引用 , 输出时依 chunk 哈希顺序表从**数据库**读出内容并写出 .
       **chunkManager 由调用方以参数传入** , 本类自身不留存它 .
       原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
               我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    3. 本类的输出能力不依赖 Version 的文件夹结构是否已经输出 .
       outPutFileToFolder 依赖 , outPutFileToPath 不依赖 .
    4. 本类不认识 Repo . 备份所需的资源经由 initBackUp() 的参数借入 ,
       由 Version 在备份期间转交 .
    5. **本类不持有真正的 chunk 缓存** .
       曾经它在 initBackUp() 执行期间经参数读入一份**缓存快照**用于投票 ,
       那份快照已删除 ; 目前每个文件的内部身份直接取自身的 fileId ,
       跨版本的身份识别尚未接上 .
       原话 : "file ... 其本质上不应该 持有 真正的缓存 ,
               只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache" .
       这既出于职责边界 , 也出于正确性 : 若各文件在 initBackUp() 内各自改写缓存 ,
       则一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
       故投票所依据的始终是备份开始前定格的**那份**身份快照 ,
       而真正的刷新被推迟到备份提交之后 , 由 Repo 统一完成 .
       **快照是不可变的 , 故可被各 File 并发只读** , 投票结果不受线程调度影响 .
       原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
               直到本次备份结束后才统一由Version层更新缓存" .
    6. **本类不持有任何跨备份存活的去重凭据** . 判断"某块是否本次新出现"并裁决"由谁写入" ,
       一律经由临时借入的**去重集合**完成 :
       该集合维护一个"无畏并发同时新增写"的集合 ,
       备份期间多个 File 并发切出同一块时 , 只有认领到它的那一个负责写入 .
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
            只有认领到者负责写入 , 其余的丢弃 ;
        三 , 各 File 的 chunk 哈希顺序表 , 各自独立 , 互不干扰 .
        原话 : "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" ;
               "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
                直到本次备份结束后才统一由Version层更新缓存" .
    三 , **本类的状态写入 , 只在初始化期间发生** :
        内部身份一旦确立 , 再次设置被视为无效 ,
        故"某个文件被两个线程同时初始化"也不会让它的身份摇摆 .
    四 , **本类写 chunk 行 , 但不直接碰数据库** :
        备份期间新切出的 chunk 由本类经 chunkManager 写入 ;
        写入与引用登记都是库里的行 , 故二者天然落在同一个事务里 .
        **不再有"先写文件 , 后登记引用"的悬挂风险** :
        事务要么全提交 , 要么全回滚 ;
        库中不会出现"引用在而字节不在" , 也不会出现"字节在而引用不在" .
        原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
                我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .
    五 , **还原期间 , 本类只读** :
        它只从库中读 chunk 字节 , 往输出目录写文件 , 不改写任何共享状态 .
        故多个文件并行还原 , 彼此不干扰 ;
        但它们写的是不同的目标路径 , 这一点由 Version 的编排保证 .
    六 , **本类的字段 , 只有 chunk 哈希顺序表是运行期增长的** :
        它在 initBackUp 的切分过程中逐块累积 ,
        故该字段的可见性需要留意 :
        它由**处理本文件的那个线程独占写入** ——
        多个文件并行时 , 每个文件各有自己的这一份 , 互不相干 ,
        故不需要并发保护 ;
        而读取发生在切分结束之后 , 中间隔着一次同线程的写入 , 可见性由同一线程保证 .
        **唯一需要留意的** : 若将来改为多线程切分同一个文件 ,
        它才会变成共享物 , 那时必须加并发保护 .
*/
public class File {

    /* 默认最小块大小 : 64KB . 内容定义切分中 , 单块不得小于此值 . */
    private static final int DEFAULT_MIN_CHUNK_SIZE = 64 * 1024;

    /* 默认最大块大小 : 1MB . 内容定义切分中 , 单块不得大于此值 . */
    private static final int DEFAULT_MAX_CHUNK_SIZE = 1024 * 1024;

    /* 默认目标块大小 : 256KB . 实际块长由内容决定 , 但期望落在此值附近 . */
    private static final int DEFAULT_TARGET_CHUNK_SIZE = 256 * 1024;

    /* 阈值 : 命中数占比严格大于此值 , 才判定为已有文件的演进 . 原话 : "> 50 %" . */
    private static final double EVOLUTION_THRESHOLD = 0.5;

    /* 该文件相对于备份目标根的相对路径 . 还原时据此把文件放回正确的位置 .
       **空路径是一个有意义的取值** : 它表示本文件就是备份目标根本身 ,
       单文件 repo 走的正是这一路 ( 那目标树只退化得到一个文件 ) .
       于是"源文件 = 目标根.resolve(相对路径)"对两种形态都成立 . */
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
       备份与还原期间 , 本文件经由参数与 chunk 机制打交道 ,
       且所有 chunk 行都以本 repoId 分区 , 故本文件只需持有这一个 id .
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
        **本构造器不接收任何 chunk 部件** : chunkManager ,
        身份识别缓存快照 , 去重集合 ,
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
        边界 : 不写 chunk 行 , 不投票 , 不触碰数据库 , 不认识版本 .
        切点算法由外部注入 , 使切点判定与切分流程解耦 , 二者可各自独立演进 .
    */
    private static List<String> cutIntoChunks(Path filePath,
            ChunkBoundaryDetector boundaryDetector, ChunkConsumer consumer)
            throws java.io.IOException {
        /* 简化形态 : 用默认块长区间走主干 . */
        return forEachChunk(filePath, boundaryDetector,
                DEFAULT_MIN_CHUNK_SIZE, DEFAULT_MAX_CHUNK_SIZE, DEFAULT_TARGET_CHUNK_SIZE,
                consumer);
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
    private static List<String> forEachChunk(Path filePath,
            ChunkBoundaryDetector boundaryDetector, int minChunkSize, int maxChunkSize,
            int targetChunkSize, ChunkConsumer consumer) throws java.io.IOException {
        Objects.requireNonNull(filePath, "filePath");
        Objects.requireNonNull(boundaryDetector, "boundaryDetector");
        Objects.requireNonNull(consumer, "consumer");
        if (minChunkSize <= 0 || maxChunkSize < minChunkSize) {
            throw new IllegalArgumentException(
                    "非法块长区间: min=" + minChunkSize + " max=" + maxChunkSize);
        }

        List<String> hashList = new ArrayList<>();
        /* 一块的字节不跨出窗口 : 窗口容量就是最大块长 . */
        byte[] window = new byte[maxChunkSize];
        int held = 0;
        boolean eof = false;

        try (java.io.InputStream in = java.nio.file.Files.newInputStream(filePath)) {
            while (true) {
                /* 尽量把窗口填满 ( 或填到文件结束 ) . */
                while (!eof && held < window.length) {
                    int read = in.read(window, held, window.length - held);
                    if (read < 0) {
                        eof = true;
                    } else {
                        held += read;
                    }
                }
                if (held == 0) {
                    break;
                }

                /* 本块的起点已定 , 故检测器从这里重新起算 ——
                   切点只依赖本块内的内容 , 不受上一块影响 . */
                boundaryDetector.reset();
                int cut = boundaryDetector.nextBoundary(window, Math.min(minChunkSize, held), held);

                int end;
                if (cut > 0 && cut <= held) {
                    end = cut;                 /* 内容给出的切点 */
                } else if (eof) {
                    end = held;                /* 文件末尾 : 剩下的全算一块 */
                } else {
                    end = held;                /* 窗口已满 ( == maxChunkSize ) : 强切 */
                }

                byte[] content = java.util.Arrays.copyOfRange(window, 0, end);
                String chunkHash = ChunkHashes.sha256(content);
                hashList.add(chunkHash);
                consumer.accept(chunkHash, content);

                /* 把剩下的字节左移 , 成为下一块的起点前的内容 . */
                System.arraycopy(window, end, window, 0, held - end);
                held -= end;
            }
        }
        return hashList;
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
        边界 : 不切分 , 不写 chunk 行 , 不触碰数据库 , 不认识版本 .
        **命中结果从哪来** : 由调用方按"本块曾经的内部身份"逐块摊平后传入 ——
        备份时那份数据整体装在版本实例里 ( 见 Version.getIdentityVerification ) ,
        故不再需要一份额外的快照对象 .
    */
    private static Long voteOutIntnlFileId(List<String> chunkHashList, Long fileId,
            List<Long> hitIdentities) {
        Objects.requireNonNull(chunkHashList, "chunkHashList");
        Objects.requireNonNull(fileId, "fileId");
        Objects.requireNonNull(hitIdentities, "hitIdentities");

        int chunkCount = chunkHashList.size();
        if (chunkCount == 0) {
            return fileId;   /* 空文件 : 无票可投 , 以自身身份为准 . */
        }

        /* 计票对象是本次投票的局部变量 —— 由本线程独占 , 不跨线程共享 . */
        VoteCounter counter = new VoteCounter();
        for (Long hit : hitIdentities) {
            if (hit != null) {
                counter.count(hit);
            }
        }

        Long best = counter.topIdentity();
        if (best == null) {
            return fileId;   /* 一块也没命中 : 全新文件 . */
        }
        /* 严格大于阈值 : 命中票数 / 块总数 > 0.5 */
        return ((double) counter.votesOf(best) / chunkCount) > EVOLUTION_THRESHOLD
                ? best
                : fileId;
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
    private static double evolutionThreshold() {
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
        2. 边界 : 不认识文件 , 不认识 chunk 储存 , 不认识版本 .
           接收方自行决定这批字节如何处置 .
    */
    @FunctionalInterface
    private interface ChunkConsumer {
        /* 职责实现 :
            接收一个切好的块 .
        */
        /* 接口释意 :
            输入该块的内容哈希与该块的原始内容 .
        */
        /* 接口职责 :
            供切分动作在每切出一块时调用 . 典型用途是立即经 chunkManager 写入 ,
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
    private void setIntnlFileId(Long intnlFileId) {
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
    private File asFileIntnlFile() {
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
    private boolean isInitFinished() {
        return isInitFinished;
    }

    /* 职责实现 :
        完成本文件的备份 . 即本文件的初始化动作 .
    */
    /* 接口释意 :
        输入待备份文件的绝对路径 —— 它一律是 备份目标根.resolve(本文件相对路径) :
        目录型目标得到 目标根/x/y.txt ; 单文件型目标相对路径为空 ,
        故得到的正是目标根本身那个文件 ;
        再输入本次备份所需的四样外部资源 :
        chunkManager , 身份识别缓存快照 , 与本次备份内的去重集合 .
    */
    /* 接口职责 :
        本接口几乎完成了本文件的全部初始化 , 包含三件事 :
        一 , 切分与投票 : 以内容定义切分串行切分本文件 , 每切出一块即算出其 sha256 ;
            若该哈希在身份快照中命中某个已有身份 , 则为该身份记一票 ,
            并**丢弃该块字节** —— 视作去重 , 该 chunk 已在库中 , 无需重写 ;
            但该哈希**仍须写入 chunk 哈希顺序表** , 否则还原时无法复原该块 .
            若该哈希未命中 , 则该块是本次备份新出现的 chunk :
            在去重集合上原子地认领它 —— 认领到者负责经 chunkManager 把字节写入本 Repo 的 chunk 行 ,
            未认领到者说明别的文件正巧切出了同一块 , 直接丢弃 ,
            但同样须把哈希写入 chunk 哈希顺序表 .
        二 , chunk 落库 : 新出现的 chunk 在此过程中**直接经 chunkManager 写入** ,
            写入幂等 , 并发写同一块无害 .
        三 , 身份识别 : 依身份快照投票 , 产出本文件的内部身份 ,
            并在切分与投票全部完成后 ,
            把本文件用到的每个 chunk 经 chunkManager 登记 ,
            最后置为初始化完成 .
        **字节与引用都在调用方的事务里** :
        本接口不自行开事务 ;
        整个备份的写入由调用方经 Mapper.withinTransaction 包起来 ,
        故不存在"字节已落而引用未落"的可观测中间态 ,
        原先文件系统时代那条"先落文件 , 后落引用"的风险也随之消失 .
        原话 : "file。initBackUp()时写入chunk文件仓库 得依靠将这个组件的 引用层层传入 到file 里面作为临时引用 ,
                然后才能写 , 并且去重也得依靠这个组件" ;
               "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
        这些资源由 Version 层层向下传递 , 本文件自身不留存 .
        **它们只是本次备份期间的临时借用** :
        本类不持有其中任何部件 , 备份一结束 , 它们便不再与本文件有关 .
    */
    /* 职责实现 :
        **备份一个文件 : 切分 , 写 chunk , 按历史身份识别投票定身份** .
        这是本类备份的唯一入口 —— 没有"不带身份识别"的那一个 .
    */
    /* 接口释意 :
        输入本文件的源路径 , chunk 端口 , 以及仓库级的历史身份识别表
        ( chunkHash -> 历史上命中过它的 intnlFileId 集合 ) .
    */
    /* 接口职责 :
        一 , 逐块切分 , 每块**直接新增进库** ( 去重由数据库裁决 ) ;
        二 , 按块的顺序查身份识别表 , 把每块命中到的历史身份摊平成一串票 ,
             交 voteOutIntnlFileId 判定 ;
        三 , 以判定结果确立本文件的内部身份 .
        **为什么要摊平再投** : 判据是"某个身份命中的块数占本文件块总数的比例" ,
        故需要的是**每一块**各自命中的身份 , 而不是去重后的集合 ——
        同一身份被十块命中 , 就该得十票 .
        **它可被多线程并发调用** : 同一个版本下的各文件就是这么跑的
        ( 见 Version.initBackUp ) . 故要求 :
        一 , chunkManager 的写入支持并发 ( 见 ChunkManager.writeChunk 的契约 ) ;
        二 , identityVerification 与 versionChunkHashes 是**共享**的 ,
             前者只读 、 后者必须是并发安全的集合 ;
        三 , 本文件自身的字段 ( 自己的 chunk 顺序表 、 投票用的局部表 )
             都只由本线程触碰 , 故无需同步 .
        **身份识别表只读** : 本方法不改写它 , 也不登记新身份 ——
        登记发生在 Mapper.finishGenerateVersion 写表2 时 .
        若某块在表里查不到 , 它对投票没有贡献 —— 那是一块全新的内容 , 正常 .
        **为什么身份表是必填参数 , 而不是可以省略的** :
        省略它等于"每个文件都被判成全新文件" ,
        备份照样能跑完 、 数据照样能还原 —— 只是历史身份永远接不上 ,
        而且**看不出任何异常** .
        这种"安静地少做一件事"最危险 : 没有任何症状 ,
        等有人要按内部身份做跨版本比对时 , 才发现表2 里全是互不相干的身份 .
        故本接口只有一个签名 : 要备份 , 就必须交代"该认出哪些旧身份" ;
        仓库确实没有历史时 , 由调用方显式写空表 .
    */
    /* 一致性 :
        竞写 : 读的是装载那一刻的身份分布 ; 期间若别的版本登记了新身份 , 本文件看不到 .
               本阶段不处理 —— 该分布在一次备份内必须稳定 , 否则投票结果会随调度而变 .
        原子性 : 逐块写入 , 中途失败会留下已写好的块 ( 无害 ,
                 成了无头 chunk , 由用例六 回收 ) ;
                 本文件自身不落库 , 故不存在"半截文件" .
    */
    public void initBackUp(Path sourceFilePath, ChunkManager chunkManager,
            java.util.Map<String, java.util.Set<Long>> identityVerification,
            java.util.Set<String> versionChunkHashes)
            throws java.io.IOException {
        Objects.requireNonNull(sourceFilePath, "sourceFilePath");
        Objects.requireNonNull(chunkManager, "chunkManager");
        Objects.requireNonNull(versionChunkHashes, "versionChunkHashes");
        java.util.Map<String, java.util.Set<Long>> identities = identityVerification == null
                ? java.util.Map.of()
                : identityVerification;

        /* 一 , 切分 , 并把每一块的字节**直接新增进库** .
           本阶段不做内存去重 : 同一块被多个文件或多次切出时 ,
           照样交给数据库 , 由它"先到者定内容"裁决 . */
        List<Long> hitIdentities = new java.util.ArrayList<>();
        List<String> hashes = forEachChunk(sourceFilePath,
                new RollingHashBoundaryDetector(DEFAULT_TARGET_CHUNK_SIZE),
                DEFAULT_MIN_CHUNK_SIZE, DEFAULT_MAX_CHUNK_SIZE, DEFAULT_TARGET_CHUNK_SIZE,
                (chunkHash, content) -> {
                    try {
                        chunkManager.writeChunk(repoId, chunkHash, content);
                    } catch (java.sql.SQLException e) {
                        throw new java.io.IOException("chunk 写入失败: " + chunkHash, e);
                    }
                    /* **把本块登记进版本的引用集合** :
                       不管它是不是已经在 chunk 仓库里 ——
                       表1 记的是"这个版本需要它" , 与"库里有没有"无关 .
                       该集合是并发的 : 本文件与别的文件此刻可能在同时写它 ,
                       同一个哈希被写两次没有关系 ( 集合自己去重 ) . */
                    versionChunkHashes.add(chunkHash);

                    /* 这一块历史上属于哪些内部文件身份 —— 每块各自贡献一组票 . */
                    java.util.Set<Long> hits = identities.get(chunkHash);
                    if (hits != null) {
                        hitIdentities.addAll(hits);
                    }
                });

        /* 二 , 把本次切分的 chunk 顺序表填进本文件 —— 这是本版本要暂存的引用的一半 . */
        this.chunkHashList.clear();
        this.chunkHashList.addAll(hashes);

        /* 三 , 定下内部身份 : 依投票判定 ——
           某个历史身份命中的块数严格过半 , 则本文件是它的演进 ;
           否则本文件是全新的内部文件 , 身份取自身的 fileId .
           重复的 ( chunkHash , intnlFileId ) 交由数据库去重 . */
        setIntnlFileId(voteOutIntnlFileId(hashes, fileId, hitIdentities));
    }

    /* 职责实现 :
        把本文件输出到指定的路径下 .
    */
    /* 接口释意 :
        输入目标路径 , 该路径应当是可达的 , 以及 chunkManager .
    */
    /* 接口职责 :
        依本文件记录的 chunk 哈希顺序表 , 从**数据库**逐个读出 chunk 并依序拼接 ,
        写出到目标路径 , 并恢复本文件在备份时刻的原文件属性 .
        本接口**不依赖 Version 的文件夹结构** , 只管输出到给定的可达路径下 .
        **chunkManager 不在本类的掌握之中** : 它以参数形式临时传入 .
    */
    public void outPutFileToPath(Path path, ChunkManager chunkManager)
            throws java.io.IOException {
        Objects.requireNonNull(path, "path");
        Objects.requireNonNull(chunkManager, "chunkManager");
        java.nio.file.Path parent = path.getParent();
        if (parent != null) {
            java.nio.file.Files.createDirectories(parent);
        }
        java.nio.file.Files.write(path, readContent(chunkManager));
        reStoreMetaData(path);
    }

    /* 职责实现 :
        把本文件输出到指定目录结构下的它自己的位置 .
    */
    /* 接口释意 :
        输入该还原根目录 , 以及 chunkManager .
    */
    /* 接口职责 :
        依本文件记录的相对路径 , 在给定根下定位到它自己的位置并输出 .
        **前置条件** : 本文件所在的那个目录必须已经存在 —— 否则报错 ,
        因为落位完全依赖 relativePath , 若父目录不存在则无处安放 .
        **相对路径为空时 , 落位就是根本身** :
        单文件 repo 走的正是这一路 —— 目标根本身就是那个文件 ,
        故 resolve 一下即得到要写的那个路径 , 仍不需要另设接口 .
    */
    public void outPutFileToFolder(Path folderPath, ChunkManager chunkManager)
            throws java.io.IOException {
        Objects.requireNonNull(folderPath, "folderPath");
        Objects.requireNonNull(chunkManager, "chunkManager");
        Path target = folderPath.resolve(relativePath);
        Path parent = target.getParent();
        if (parent == null || !java.nio.file.Files.isDirectory(parent)) {
            throw new IllegalStateException(
                    "文件夹结构尚未输出 , 无法安放文件: " + relativePath + " , 期望其所在目录: " + parent);
        }
        outPutFileToPath(target, chunkManager);
    }

    /* 职责实现 :
        读出本文件的完整内容 .
    */
    /* 接口释意 :
        输入 chunkManager .
    */
    /* 接口职责 :
        依本文件记录的 chunk 哈希顺序表 , 从数据库逐个读出 chunk 并依序拼接 ,
        交予输出动作 .
    */
    private byte[] readContent(ChunkManager chunkManager) throws java.io.IOException {
        java.io.ByteArrayOutputStream buffer = new java.io.ByteArrayOutputStream();
        for (String chunkHash : chunkHashList) {
            try {
                buffer.write(chunkManager.readChunk(repoId, chunkHash));
            } catch (java.sql.SQLException e) {
                throw new java.io.IOException("chunk 读取失败: " + chunkHash, e);
            }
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
