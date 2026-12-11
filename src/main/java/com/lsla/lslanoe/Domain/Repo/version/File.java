package com.lsla.lslanoe.Domain.Repo.version;

import com.lsla.lslanoe.Domain.Repo.chunk.ChunkCacheInRAM;
import com.lsla.lslanoe.Domain.Repo.chunk.ChunkDedupSet;
import com.lsla.lslanoe.Domain.Repo.chunk.ChunkNaming;
import com.lsla.lslanoe.Domain.Repo.chunk.ChunkFileRepository;
import com.lsla.lslanoe.Domain.Repo.chunk.Chunker;
import com.lsla.lslanoe.Domain.Repo.chunk.IntnlFileIdVoter;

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
*/
/* 持有的数据 :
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
        即切分器 , chunk 仓库 , 身份判定器 .
        本类借它们完成切分 , 写块与投票 .
        **本类不持有真正的 chunk 缓存** . 缓存只在备份执行期间被短暂读入 ,
        备份一结束即不再为本类所持有 .
        原话 : "file 持有的数据 是 其影射的历史版本的文件的 基本信息 , 和真实匹配的身份 ,
                以及chunk仓库的写入权限 , 其本质上不应该 持有 真正的缓存 ,
                只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache" .
*/
/* 拥有的状态 :
    一 , 初始化是否完成 . 初始化完成意味着本文件的内部身份已经确定 , 此后本对象不再接受身份的再次变更 .
        它由 init() 确立 . 它是一个状态变更 , 而非单纯的数据赋值 .
    二 , 本文件本次备份的 chunk 哈希顺序表 . 该表在 init() 逐块切分的过程中累积而成 ,
        init() 结束前它处于不断增长的状态 .
    三 , 投票过程中各候选身份所得的票数 . 它是 init() 内部的过程状态 , init() 结束后即失去意义 .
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
       chunk 仓库本身由 Repo 持有 , 本类只是被告知它在哪里 .
    3. 本类的输出能力不依赖 Version 的文件夹结构是否已经输出 .
       outPutFileToFolder 依赖 , outPutFileToPath 不依赖 .
    4. 本类不认识 Repo . chunk 仓库与引用表组件均由 Version 注入 .
    5. **本类不持有真正的 chunk 缓存** , 只在 init() 执行期间短暂读入它用于投票 .
       原话 : "file ... 其本质上不应该 持有 真正的缓存 ,
               只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache" .
       这既出于职责边界 , 也出于正确性 : 若各文件在 init() 内各自改写缓存 ,
       则一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
       故投票所依据的始终是上一次备份留下的身份快照 ,
       而缓存的改写被推迟到全部文件 init() 结束之后 , 由 chunk 仓库统一完成 .
    6. **本类不持有跨备份存活的去重凭据** . 判断"某块是否本次新出现"所用的集合 ,
       由 version 整体备份操作持有 , 在备份期间短暂借给本类 ,
       备份结束即整体废弃 .
       原话 : "并且维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" .
    7. 本类不分配版本 id . 版本 id 由 Repository 分配 , 经 Version 传入 .
    8. **本类不自行删除与销毁** . 其生命周期完全与 Version 绑定 ,
       随 Version 的卸载或删除一并结束 .
       原话 : "file 不进行自身的删除和销毁 , 其生命周期完全和version进行绑定" .
*/
public class File {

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
       它在 init() 的切分过程中逐块累积 , 故为可变结构 ; 对外只读 . */
    private final List<String> chunkHashList = new ArrayList<>();

    /* 该文件的身份 . 由 FileIdGenerator 依"当前时刻 + 相对路径"生成 , 无需协调即可唯一 . */
    private final Long fileId;

    /* 该文件的内部身份 . 用于识别它是不是某个已有文件的演进版本 . 首次备份时为 null , 由投票机制确定 . */
    private Long intnlFileId;

    /* 该文件所属的版本 id . */
    private final Long versionId;

    /* 本文件的初始化是否完成 . 完成后不再接受身份的再次变更 . */
    private boolean isInitFinished;

    /* 切分器 . 用于把本文件切成 chunk . */
    private final Chunker chunker;

    /* 本 Repo 的 chunk 仓库 . 本文件切出的新 chunk 写入其中 .
       这是本文件对 chunk 仓库所持有的**唯一**权限 : 写入新 chunk . */
    private final ChunkFileRepository chunkFileRepository;

    /* 内部身份判定器 . 本文件在切分完毕后 , 由它依据票数判定应沿用哪个身份 . */
    private final IntnlFileIdVoter voter;

    /* 职责实现 :
        构造一个文件的内存投影 .
    */
    /* 接口释意 :
        输入该文件的相对路径 , 原文件属性 , chunk 哈希顺序表 , 文件身份 id 与所属版本 id ,
        以及备份所需的切分器 , chunk 仓库与身份判定器 .
    */
    /* 接口职责 :
        建立本文件的还原依据 . 内部身份此时尚未确定 , 待 init() 中的投票机制确立 .
        **本构造器不接收 chunk 缓存** : 缓存只在 init() 执行期间被短暂读入 ,
        本类不长期持有它 . 跨备份存活的去重凭据同样不由此传入 ,
        它由 version 整体备份操作持有 , 在 init() 期间短暂借用 .
    */
    public File(Path relativePath, long size, Instant lastModifiedTime,
            Set<PosixFilePermission> permissions, String owner, String group,
            List<String> chunkHashList, Long fileId, Long versionId,
            Chunker chunker, ChunkFileRepository chunkFileRepository,
            IntnlFileIdVoter voter) {
        this.relativePath = Objects.requireNonNull(relativePath, "relativePath");
        this.size = size;
        this.lastModifiedTime = Objects.requireNonNull(lastModifiedTime, "lastModifiedTime");
        this.permissions = permissions == null ? Set.of() : Set.copyOf(permissions);
        this.owner = owner;
        this.group = group;
        this.chunkHashList.addAll(chunkHashList);
        this.fileId = Objects.requireNonNull(fileId, "fileId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
        this.chunker = chunker;
        this.chunkFileRepository = chunkFileRepository;
        this.voter = voter;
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
        再输入本次备份操作所借用的 chunk 内存缓存与会话去重集 .
    */
    /* 接口职责 :
        本接口几乎完成了本文件的全部初始化 , 包含三件事 :
        一 , 切分与投票 : 以内容定义切分串行切分本文件 , 每切出一块即算出其 sha256 ;
            若该哈希在内存缓存中命中某个已有身份 , 则为该身份记一票 ,
            并**丢弃该块字节** —— 视作去重 , 该块已在 chunk 仓库中 , 无需重写 ;
            但该哈希**仍须写入 chunk 哈希顺序表** , 否则还原时无法复原该块 .
            若该哈希未命中 , 则该块是本次备份新出现的 chunk :
            借会话去重集原子地认领它 —— 认领到者负责把字节写入本 Repo 的 chunk 仓库 ,
            未认领到者说明别的文件正巧切出了同一块 , 直接丢弃字节 ,
            但同样须把哈希写入 chunk 哈希顺序表 .
        二 , chunk 仓库维护 : 新出现的 chunk 在此过程中被写入本 Repo 的 chunk 仓库 .
            chunk 仓库的维护只增不减 , 故各文件并行写入互不干扰 .
        三 , 身份识别 : 产出本文件的内部身份 , 并置为初始化完成 .
        **本接口不改写内存缓存** : 投票所依据的必须是上一次备份留下的身份 ,
        若在此处改写 , 一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
        缓存的改写由 ChunkRepository 在全部文件备份结束之后统一完成 .
        **本接口不写 chunk 与版本之间的引用 , 也不写 chunk 与身份的引用** :
        那属于缓存与引用关系的维护 , 同样归 ChunkRepository 承担 .
        本接口的产出 ( 本文件的 chunk 哈希顺序表与内部身份 ) 交由调用方汇总 ,
        由调用方转交 ChunkRepository 统一落库 .
        **本接口传入的缓存与去重集只是本次备份期间的临时借用** :
        本类不持有它们 , 备份一结束 , 它们便不再与本文件有关 ;
        其中去重集的生命周期更短 , 它只在本次 version 整体备份操作内存活 .
        原话 : "只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache ,
                并且维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" .
    */
    void init(Path sourceFilePath, ChunkCacheInRAM chunkCacheInRAM, ChunkDedupSet dedupSet)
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
    */
    public void outPutFileToPath(Path path, Path chunkRepoPath) throws java.io.IOException {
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
    public void outPutFileToFolder(Path folderPath, Path chunkRepoPath) throws java.io.IOException {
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
    */
    private byte[] readContent(Path chunkRepoPath) throws java.io.IOException {
        java.io.ByteArrayOutputStream buffer = new java.io.ByteArrayOutputStream();
        for (String chunkHash : chunkHashList) {
            buffer.write(java.nio.file.Files.readAllBytes(
                    chunkRepoPath.resolve(ChunkNaming.chunkFileName(chunkHash))));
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
