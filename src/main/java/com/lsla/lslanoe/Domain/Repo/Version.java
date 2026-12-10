package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    因为对于性能的考虑 , 将其从Repo中分离 . 在语义和思维逻辑上是Repo的一部分 .
    Version 是 其上级repo 在 备份其影射的目标 产生的历史版本 在内存中的单例影射 . 本质上较重 .
*/
/* 持有的数据 :
    持有其所对应的历史下的 文件结构 , 文件的基本数据metaData , 并且持有每个文件切片后的chunk顺序表,因此具有将其还原的能力 ,
    但因为同一个Repo下的不同Version共用Repo所持有的chunk仓库(Repo才是chunk仓库的持有者), 所有Version的还原得借助Repo .

    一 , 自身的身份与产生时刻
        即本版本是谁的 , 它是哪一版 , 它是什么时候产生的 .

    二 , 该历史版本的全貌
        即这个版本里有哪些目录 , 每个目录什么样 , 有哪些文件 , 每个文件什么样 ,
        以及每个文件的内容被切成了哪些 chunk .
        承载它的两个子组件是 FolderStructure 与 File .

    关于 lazyLoad : 元信息的**权威副本在数据库** . Version 实例在未加载时是空壳(只有 id 与归属) ,
    经 lazyLoad 之后 , 内存中才持有上述文件夹结构与文件 , 且还原只依赖内存中的这份数据 .
    用户原话 : "metaData 应该是 在 不加载的时候 只是在 DB里面 , 加载的时候 同时在DB和 内存里面 ,
    还原依靠的是内存中的Version的 metaData , 文件结构 和 chunkHash顺序表" .
*/
/* 拥有的状态 :
    1. initialized : 本版本是否已经被 Repo.backUp() 初始化并填充过数据 .
       未初始化的版本不得参与还原 .
*/
/* 职责和边界 :
    作为Version的懒加载组件 , 维护Version自身(必须由Repo创建 , Version可以维护自己,包括删除) .

    配合Repo所有的chunk文件 , 利用Version 自身的数据 , 将 repo的历史形态 还原到 指定路径下 .

    边界 :
    1. 只使用内存中已加载的元信息完成还原 , 还原过程中不回查数据库 .
    2. 只读自己的 chunk 仓库 , 只写输出目录 , 不触碰备份目标路径 .
    3. **还原的调用必须经由其所有者 Repo 间接完成** , 本类的还原接口不开放给外部 .
    4. 构造器对外可见 , 是因为 Repository 需要据此产出"已分配 id 但未初始化"或"已持有元信息"的实例 ;
       但外部不得绕过 Repo 直接使用本类做任何事 , 尤其不得直接还原 .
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

    /* 职责实现 :
        构造一个空壳版本对象 . 用于"已分配 id 但尚未初始化"的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 .
    */
    /* 接口职责 :
        建立版本的身份信息 . 文件夹结构与文件版本信息在此尚不存在 ,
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
        输入所属 repoId , 本版本 versionId , 产生时间 , 文件夹结构信息 , 文件版本信息列表 .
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
        this.initialized = true;
    }

    /* 职责实现 :
        状态变更 : 填充本版本的文件夹结构与文件版本信息 .
    */
    /* 接口释意 :
        输入文件夹结构信息与文件版本信息列表 .
    */
    /* 接口职责 :
        由 Repo.backUp() 在扫描与切分完成后调用 , 使本版本具备还原能力 .
    */
    void fill(FolderStructure folderStructure, List<File> files) {
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
        this.initialized = true;
    }

    /* 职责实现 :
        实现Version承诺的 将Version整体还原到指定路径下 .(需要Repo调用和协助)
    */
    /* 接口释意 :
        输入还原输出目录 , 以及本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        依据内存中的文件夹结构重建目录 , 依据内存中的 chunk 顺序表把各 chunk 依序拼回原文件 ,
        并按各文件版本信息中记录的相对路径把文件放回正确的位置 .
        本接口不开放给外部 , 必须经由其所有者 Repo 间接调用 ,
        以保证 chunk 仓库路径始终由所有者掌握 .
    */
    void restoreTo(Path Targetpath, Path chunkRepoPath) throws java.io.IOException {
        Objects.requireNonNull(Targetpath, "Targetpath");
        Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        if (!initialized) {
            throw new IllegalStateException("version 尚未初始化, 不能还原: " + versionId);
        }
        java.nio.file.Files.createDirectories(Targetpath);
        reStoreFolderStruction(folderStructure, Targetpath);
        for (File file : files) {
            reBuildFile(file, chunkRepoPath, Targetpath);
        }
        reStoreFolderMetaData(folderStructure, Targetpath);
    }

    /* 职责实现 :
        重建文件夹结构 . 原话 : "function reStoreFolderStruction(folderVersionStructionInfo,targetFilePath)
        reBuild folderStruction below targetFilePath . Using version folder struction info ,
        restore every folder's meta data and the whole folder's struction ." .
    */
    /* 接口释意 :
        输入文件夹结构信息与还原输出根目录 .
    */
    /* 接口职责 :
        在输出根目录下逐层重建各个文件夹 .
        此处只建结构 , 不恢复目录自身的属性 —— 目录属性留到全部文件写入完毕后再恢复 ,
        否则只读目录会导致后续文件无法写入 .
    */
    private void reStoreFolderStruction(FolderStructure info, Path targetFilePath) throws java.io.IOException {
        if (info == null) {
            return;
        }
        Path dir = targetFilePath.resolve(info.getRelativePath());
        java.nio.file.Files.createDirectories(dir);
        for (FolderStructure child : info.getChildren()) {
            reStoreFolderStruction(child, targetFilePath);
        }
    }

    /* 职责实现 :
        恢复各文件夹的原文件属性 .
    */
    /* 接口释意 :
        输入文件夹结构与还原输出根目录 .
    */
    /* 接口职责 :
        在全部文件写入完毕之后 , 由深至浅地恢复各目录的属性 ,
        使只读目录不会妨碍其下文件的写入 , 而最终结果与原目录一致 .
        递归顺序为先子后己 , 即由深至浅 .
    */
    private void reStoreFolderMetaData(FolderStructure info, Path targetFilePath) throws java.io.IOException {
        if (info == null) {
            return;
        }
        for (FolderStructure child : info.getChildren()) {
            reStoreFolderMetaData(child, targetFilePath);
        }
        reStoreMetaData(info.getLastModifiedTime(), info.getPermissions(),
                targetFilePath.resolve(info.getRelativePath()));
    }

    /* 职责实现 :
        重建单个文件 . 原话 : "function reBuildFile(fileVersionInfo , chunkRepoPath , rootPath)
        reBuild the file by chunk and chunkOdrList , and put it in right place of folder struction ." .
    */
    /* 接口释意 :
        输入文件版本信息 , chunk 仓库路径 , 还原输出根目录 .
    */
    /* 接口职责 :
        第一步依该文件记录的 chunk 顺序表 , 从 chunk 仓库逐个读出 chunk 并依序拼接 ,
        写入输出根目录下该文件所记录的相对路径处 ;
        第二步恢复该文件在备份时刻的原文件属性 , 使还原结果在属性上与原文件一致 .
    */
    private void reBuildFile(File file, Path chunkRepoPath, Path rootPath)
            throws java.io.IOException {
        Path target = rootPath.resolve(file.getRelativePath());
        java.nio.file.Files.createDirectories(target.getParent());
        try (java.io.OutputStream out = java.nio.file.Files.newOutputStream(target)) {
            for (String chunkHash : file.getChunkHashList()) {
                out.write(java.nio.file.Files.readAllBytes(
                        chunkRepoPath.resolve(ChunkNaming.chunkFileName(chunkHash))));
            }
        }
        reStoreMetaData(file.getLastModifiedTime(), file.getPermissions(), target);
    }

    /* 职责实现 :
        恢复单个对象的原文件属性 .
    */
    /* 接口释意 :
        输入该对象在备份时刻的最后修改时间与权限位 , 以及它在还原输出中的实际路径 .
    */
    /* 接口职责 :
        恢复最后修改时间与 POSIX 权限位 .
        权限位在不支持 POSIX 权限的系统上为空集 , 此时跳过 ;
        权限恢复失败时不影响还原的其余部分 .
    */
    private void reStoreMetaData(Instant lastModifiedTime,
            java.util.Set<java.nio.file.attribute.PosixFilePermission> permissions, Path target)
            throws java.io.IOException {
        if (lastModifiedTime != null) {
            java.nio.file.Files.setLastModifiedTime(target,
                    java.nio.file.attribute.FileTime.from(lastModifiedTime));
        }
        if (permissions != null && !permissions.isEmpty()) {
            try {
                java.nio.file.Files.setPosixFilePermissions(target, permissions);
            } catch (java.io.IOException | UnsupportedOperationException e) {
                /* 权限恢复失败不影响还原的其余部分 . */
            }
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
        本版本在数据库中的记录与 chunk 引用关系的清理由 Repository 与 chunk 支撑门面另行完成 .
    */
    void removeSelf() {
        this.folderStructure = null;
        this.files = List.of();
        this.initialized = false;
    }

}
