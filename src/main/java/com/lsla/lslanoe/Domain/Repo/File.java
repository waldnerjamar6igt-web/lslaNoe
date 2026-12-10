package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.List;
import java.util.Objects;
import java.util.Set;

/* 组件释意 :
    File 是 Repo 的某个特定 Version 下的众多文件中的**单个**文件在内存中的实例投影 .
    它是 Version 的子组件 : 一个 Version 由一棵 FolderStructure 与若干个 File 共同构成 ,
    二者合起来构成"一个历史版本的全貌" , 使该 Version 具备还原的能力 .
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
        即这个文件在本软件眼中的身份 : 表面身份 , 内部身份 , 以及所属版本的 id .
        原话 : "sfcFileId : auto create" ; "intnlFileId : NULL keep just now" ; "versionId : = folder versionId" .
*/
/* 拥有的状态 :
    初始化是否完成 . 初始化完成意味着本文件的内部身份已经确定 , 此后本对象不再接受身份的再次变更 .
    它由 asFileIntnlFile() 或 setIntnlFileId() 确立 . 它是一个状态变更 , 而非单纯的数据赋值 .
*/
/* 职责和边界 :
    职责 :
    1. 为 Version 的还原提供单个文件所需的全部信息 : 原文件属性 , 相对路径 , chunk 顺序表 , 文件身份 .
    2. 把自身的内容输出到指定的路径下 . 这是它参与"整体 Version 还原"的方式 ,
       由 Version 依次调用本类的输出接口来完成整个版本的还原 .
    边界 :
    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 , 被 Version 调用以实现整体的版本还原 .
    2. 本类持有对 chunk 的引用 , 输出时依 chunk 哈希顺序表从 chunk 仓库读出内容并写出 .
       chunk 仓库本身由 Repo 持有 , 本类只是被告知它在哪里 .
    3. 本类的输出能力不依赖 Version 的文件夹结构是否已经输出 .
       outPutFileToFolder 依赖 , outPutFileToPath 不依赖 .
    4. 本类不读写数据库 , 不认识 Repo .
    5. 本类不做扫描 , 不做切分 , 不做投票 , 不分配 id .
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

    /* 该文件被切分后的 chunk 哈希顺序表 . 顺序即文件内 chunk 的先后顺序 . 还原时依此把 chunk 拼回原文件 . */
    private final List<String> chunkHashList;

    /* 该文件的表面身份 , 在文件首次进入备份时自动创建 . */
    private final Long sfcFileId;

    /* 该文件所属的版本 id . */
    private final Long versionId;

    /* 该文件的内部身份 . 用于识别它是不是某个已有文件的演进版本 . 首次备份时为 null , 由投票机制确定 . */
    private Long intnlFileId;

    /* 本文件的初始化是否完成 . 完成后不再接受身份的再次变更 . */
    private boolean isInitFinished;

    /* 职责实现 :
        构造一个文件的内存投影 .
    */
    /* 接口释意 :
        输入该文件的相对路径 , 原文件属性 , chunk 哈希顺序表 , 表面身份 id 与所属版本 id .
    */
    /* 接口职责 :
        建立本文件的还原依据 . 内部身份此时尚未确定 , 待投票机制或 asFileIntnlFile() 确立 .
    */
    public File(Path relativePath, long size, Instant lastModifiedTime,
            Set<PosixFilePermission> permissions, String owner, String group,
            List<String> chunkHashList, Long sfcFileId, Long versionId) {
        this.relativePath = Objects.requireNonNull(relativePath, "relativePath");
        this.size = size;
        this.lastModifiedTime = Objects.requireNonNull(lastModifiedTime, "lastModifiedTime");
        this.permissions = permissions == null ? Set.of() : Set.copyOf(permissions);
        this.owner = owner;
        this.group = group;
        this.chunkHashList = List.copyOf(chunkHashList);
        this.sfcFileId = Objects.requireNonNull(sfcFileId, "sfcFileId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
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
        return chunkHashList;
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
        return chunkHashList;
    }

    public Long getSfcFileId() {
        return sfcFileId;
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
        实现原话中的 asFileIntnlFile() : 让 intnlFileId 取 sfcFileId , 并使初始化完成 .
    */
    /* 接口释意 :
        无输入 , 返回内部身份等于表面身份的本文件 .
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
        this.intnlFileId = sfcFileId;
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
