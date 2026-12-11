package com.lsla.lslanoe.Domain.Repo.version;

import com.lsla.lslanoe.Domain.Repo.Enum.VersionState;
import com.lsla.lslanoe.Domain.Repo.chunk.ChunkBackupSession;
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
*/
/* 持有的数据 :
    持有其所对应的历史下的 文件结构 , 文件的基本数据metaData , 并且持有每个文件切片后的chunk顺序表,因此具有将其还原的能力 ,
    但因为同一个Repo下的不同Version共用Repo所持有的chunk仓库(ChunkRepository才是chunk仓库的持有者), 所有Version的还原得借助Repo .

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
    7. **本类不持有 chunk 部件** . 备份期间所需的切分器 , chunk 仓库 , 内存缓存 ,
       会话去重集与身份判定器 , 一律经由备份会话短暂借用 .
    8. **本类不自行创建 Version** . 它的创建必须经由 VersionEngine ,
       因为 Version 的生命周期由 VersionEngine 统一管理 .
    9. **本类不自行删除自己** . 它的销毁随 VersionEngine 的卸载与删除一并发生 .
*/

public class Version {

    /* 本版本所属的 Repo 的 id . 版本语义上是 Repo 的一部分 , 故需要持有归属 . */
    private final Long repoId;

    /* 本版本的 id . 由 Repository 分配 . */
    private final Long versionId;

    /* 本版本的产生时间 . 第一域查看版本具体信息要显示该字段 . */
    private final Instant generateTime;

    /* 本版本的文件夹结构 . 还原时据此重建目录结构与各目录的原文件属性 . */
    private FolderStructure folderStructure;

    /* 本版本内每个文件的内存投影 . 还原时据此重建每个文件 . */
    private List<File> files = List.of();

    /* 本版本是否已经被初始化并填充过数据 . 未初始化的版本不得参与还原 . */
    private boolean initialized;

    /* 本版本当前的状态 . 即未初始化 , 已加载可写 , 已加载只读 .
       只读状态禁止一切写入 , 以确保还原与查看这类场合不会改动元信息 . */
    private VersionState state = VersionState.UNINITIALIZED;

    /* 职责实现 :
        构造一个空壳版本对象 . 用于"已分配 id 但尚未初始化"的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 .
    */
    /* 接口职责 :
        建立版本的身份信息 . 文件夹结构与文件在此尚不存在 ,
        它们在备份填充或从数据库加载时才有 .
    */
    public Version(Long repoId, Long versionId, Instant generateTime) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
    }

    /* 职责实现 :
        构造一个已持有元信息的版本对象 . 用于从数据库加载的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 , 文件夹结构 , 文件列表 .
    */
    /* 接口职责 :
        使本版本一经构造即持有还原所需的全部元信息 , 自此处于已初始化状态 ,
        可以直接参与还原 . 元信息的组装收在本类内部 , 使调用方只需提供数据而无须触碰本类的内部状态 .
    */
    public Version(Long repoId, Long versionId, Instant generateTime,
            FolderStructure folderStructure, List<File> files) {
        this(repoId, versionId, generateTime);
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
        this.initialized = true;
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
        状态变更 : 置本版本为可写状态 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        供 VersionEngine 在懒加载一个版本时调用 , 表示该版本可以在内存中被写入 .
        备份等会产生变更的场合走此状态 .
    */
    void markLoaded() {
        this.state = VersionState.LOADED;
    }

    /* 职责实现 :
        状态变更 : 置本版本为只读状态 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        供 VersionEngine 在只读加载一个版本时调用 , 表示该版本只可读取 , 不得写入 .
        还原与查看这类不应产生变更的场合走此状态 .
    */
    void markReadOnly() {
        this.state = VersionState.READ_ONLY;
    }

    /* 职责实现 :
        检查本版本当前是否允许写入 .
    */
    /* 接口释意 :
        无输入 , 输出是否允许写入 .
    */
    /* 接口职责 :
        供本类的各写入动作在动作开始前自查 .
        未初始化或处于只读状态时 , 均不允许写入 .
    */
    private boolean isWritable() {
        return state == VersionState.LOADED;
    }

    /* 职责实现 :
        状态变更 : 标记本版本已被初始化 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        由 Repo.backUp() 在开始填充数据前调用 , 表示本版本自此持有还原所需的全部元信息 .
    */
    void markInitialized() {
        if (!isWritable()) {
            throw new IllegalStateException(
                    "version 当前状态不允许标记初始化: " + versionId + " , 状态: " + state);
        }
        this.initialized = true;
    }

    /* 职责实现 :
        状态变更 : 填充本版本的文件夹结构与文件 .
    */
    /* 接口释意 :
        输入文件夹结构与文件列表 .
    */
    /* 接口职责 :
        由 Repo.backUp() 在扫描与切分完成后调用 , 使本版本具备还原能力 .
    */
    void fill(FolderStructure folderStructure, List<File> files) {
        if (!isWritable()) {
            throw new IllegalStateException(
                    "version 当前状态不允许填充: " + versionId + " , 状态: " + state);
        }
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
        this.initialized = true;
    }

    /* 职责实现 :
        完成本版本的备份 , 并产出本次备份的汇总结果 .
    */
    /* 接口释意 :
        输入待备份的目标根路径 , 以及本次备份的 chunk 会话 .
        输出本次备份的汇总结果 .
    */
    /* 接口职责 :
        本接口完成"一个版本从无到有"的全过程 , 它是备份的关键动作 .
        它把此前分散在 Version 之上的初始化编排收纳进来 , 使"备份"这一动作
        在调用者看来是**一个 Version 完成它自己的备份** , 而非调用者代它编排若干步骤 .
        其内部包含三部分 :
        一 , **扫描** : 遍历目标树 , 产出本版本的文件夹结构与全部 File .
                此时的 File 均未初始化 : 它们已持有相对路径与文件身份 ,
                但没有 chunk 哈希顺序表 , 也没有内部身份 .
        二 , **逐文件备份** : 多线程地调用各 File 的 init() , 使每个文件各自完成
                切分 , 投票 , chunk 仓库维护与身份识别 .
                文件之间可以并行 , 因为单个文件内部的切分必然是串行的 ;
                而并行之所以安全 , 是因为各 File 在此期间**只读**内存缓存 , 不改写它 ,
                且各 File 就"谁写这块 chunk"凭据的争夺被会话去重集原子地裁决 ,
                不依赖线程调度 .
                投票所依据的始终是上一次备份留下的身份快照 , 结果不受线程调度影响 .
        **会话去重集由 chunk 会话携带 , 其生命周期等于本次 version 整体备份操作** :
        备份结束 , 它连同其内容一并被丢弃 , 绝不跨版本留存 .
        原话 : "必须得在version并发file备份的时候就开始维护一个chunkHash
                支持多线程查写安全的哈希无序集" ;
               "维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" .
        **本接口不改写 chunk 缓存 , 也不写 chunk 的引用关系** :
        那属于缓存与引用关系的维护 , 归 chunk 仓库组件承担 .
        本接口只**产出**汇总结果 , 交由调用方转交 chunk 仓库组件统一落库 .
        汇总结果含三部分 :
        一 , 本版本全部文件各自用到的 chunk 哈希顺序表 , 与其内部身份 ;
        二 , 本版本全部文件的 chunk 哈希顺序表**去重**后的集合 ;
        三 , 本版本的 versionId .
        去重后的集合供 chunk 仓库组件登记"这些 chunk 属于本版本"时使用 ;
        若不先去重 , 同一个 chunk 被本版本的多个文件共用时会重复登记 .
        本接口只可在**可写**状态下调用 ; 处于只读状态的版本调用本接口将被拒绝 .
        本接口只可在本版本尚未初始化时调用 , 重复调用视作无效 .
    */
    public BackUpSummary initBackUp(Path targetRootPath, ChunkBackupSession session)
            throws java.io.IOException {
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
        输入还原输出目录 , 以及本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        整体还原的编排 : 第一步输出本版本的文件夹结构 ;
        第二步逐个输出本版本内的文件 , 文件依其相对路径在已输出的文件夹结构中定位 ;
        第三步在全部文件写入完毕之后 , 恢复各文件夹的属性 .
        chunk 仓库路径交给各 File , 由它们自行依 chunk 哈希顺序表读出内容并写出 .
        **本接口为 public , 但只能经由其所有者 Repo 调用** :
        chunk 仓库路径由 Repo 依 ChunkRepository 的所有权取得 ,
        外部不得绕过 Repo 直接使用本类做任何事 .
        原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
                versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
                然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
    */
    public void restoreTo(Path targetPath, Path chunkRepoPath) throws java.io.IOException {
        Objects.requireNonNull(targetPath, "targetPath");
        Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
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
    */
    void removeSelf() {
        this.folderStructure = null;
        this.files = List.of();
        this.initialized = false;
    }

}
