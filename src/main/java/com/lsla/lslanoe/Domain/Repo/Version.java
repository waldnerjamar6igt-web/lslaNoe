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

    1. repoId : 本版本所属的 Repo 的 id . 版本语义上是 Repo 的一部分 , 故需要持有归属 .
    2. versionId : 本版本的 id . 由 Repository 分配 .
    3. generateTime : 本版本的产生时间 . 第一域查看版本具体信息要显示该字段 .
    4. folderStructionInfo : 本版本的文件夹结构信息 . 还原时据此重建目录结构与各目录的 metaData .
    5. fileVersionInfos : 本版本内每个文件的版本信息 . 还原时据此重建每个文件 .

    关于 lazyLoad : 元信息的**权威副本在数据库** . Version 实例在未加载时是空壳(只有 id 与归属) ,
    经 lazyLoad 之后 , 内存中才持有上述文件夹结构与文件版本信息 , 且还原只依赖内存中的这份数据 .
    用户原话 : "metaData 应该是 在 不加载的时候 只是在 DB里面 , 加载的时候 同时在DB和 内存里面 ,
    还原依靠的是内存中的Version的 metaData , 文件结构 和 chunkHash顺序表" .
*/
/* 拥有的状态 :
    1. initialized : 本版本是否已经被 Repo.backUp() 初始化并填充过数据 .
       未初始化的版本不得参与还原 .
*/
/* 职责和边界 :
    在Repo的协助下 , 将Version整体还原到指定路径下 .
    被Repo调用 , 删除自身, 即删除历史 .

    边界 :
    1. 只使用内存中已加载的元信息完成还原 , 还原过程中不回查数据库 .
    2. 只读自己的 chunk 仓库 , 只写输出目录 , 不触碰备份目标路径 .
    3. 还原的调用必须经由其所有者 Repo 间接完成 , 本类的还原接口不开放给外部 .
*/

public class Version {

    private final Long repoId;
    private final Long versionId;
    private final Instant generateTime;

    private FolderVersionStructionInfo folderStructionInfo;
    private List<FileVersionInfo> fileVersionInfos = List.of();
    private boolean initialized;

    /* 职责实现 :
        构造一个版本对象 . 可用于"已分配 id 但尚未初始化"的场合 , 也可用于"从数据库加载"后的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 .
    */
    /* 接口职责 :
        建立版本的身份信息 . 文件夹结构与文件版本信息在加载或备份填充后才有 ,
        因此它们不是构造参数 , 而是后续填充进来的 .
    */
    public Version(Long repoId, Long versionId, Instant generateTime) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
    }

    /* 职责实现 :
        暴露本版本所属的 Repo 的 id .
    */
    /* 接口释意 :
        无输入 , 输出 repoId .
    */
    /* 接口职责 :
        供 Repository 持久化本版本时定位归属 .
    */
    public Long getRepoId() {
        return repoId;
    }

    /* 职责实现 :
        暴露本版本的 id .
    */
    /* 接口释意 :
        无输入 , 输出 versionId .
    */
    /* 接口职责 :
        供 Repository 持久化与查改本版本 .
    */
    public Long getVersionId() {
        return versionId;
    }

    /* 职责实现 :
        暴露本版本的产生时间 .
    */
    /* 接口释意 :
        无输入 , 输出 generateTime .
    */
    /* 接口职责 :
        供第一域展示版本信息 .
    */
    public Instant getGenerateTime() {
        return generateTime;
    }

    /* 职责实现 :
        暴露本版本的文件夹结构信息 .
    */
    /* 接口释意 :
        无输入 , 输出文件夹结构信息 .
    */
    /* 接口职责 :
        供 Repository 持久化本版本的目录结构 .
    */
    public FolderVersionStructionInfo getFolderStructionInfo() {
        return folderStructionInfo;
    }

    /* 职责实现 :
        暴露本版本的全部文件版本信息 .
    */
    /* 接口释意 :
        无输入 , 输出文件版本信息列表的只读视图 .
    */
    /* 接口职责 :
        供 Repository 持久化本版本的每个文件的 metaData 与 chunk 顺序表 .
    */
    public List<FileVersionInfo> getFileVersionInfos() {
        return Collections.unmodifiableList(fileVersionInfos);
    }

    /* 职责实现 :
        暴露本版本是否已初始化 .
    */
    /* 接口释意 :
        无输入 , 输出是否已初始化 .
    */
    /* 接口职责 :
        供 Repo 判断能否对本版本执行还原 .
    */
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
    void fill(FolderVersionStructionInfo folderStructionInfo, List<FileVersionInfo> fileVersionInfos) {
        this.folderStructionInfo = folderStructionInfo;
        this.fileVersionInfos = List.copyOf(fileVersionInfos);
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
        reStoreFolderStruction(folderStructionInfo, Targetpath);
        for (FileVersionInfo fileVersionInfo : fileVersionInfos) {
            reBuildFile(fileVersionInfo, chunkRepoPath, Targetpath);
        }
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
        在输出根目录下逐层重建各个文件夹 , 并恢复各文件夹的最后修改时间 .
    */
    private void reStoreFolderStruction(FolderVersionStructionInfo info, Path targetFilePath) throws java.io.IOException {
        if (info == null) {
            return;
        }
        Path dir = targetFilePath.resolve(info.relativePath());
        java.nio.file.Files.createDirectories(dir);
        for (Path child : info.children()) {
            java.nio.file.Files.createDirectories(targetFilePath.resolve(child));
        }
        if (info.lastModifiedTime() != null) {
            java.nio.file.Files.setLastModifiedTime(dir,
                    java.nio.file.attribute.FileTime.from(info.lastModifiedTime()));
        }
    }

    /* 职责实现 :
        重建单个文件 . 原话 : "function reBuildFile(fileVersionInfo , chunkRepoPath , rootPath)
        reBuild the file by chunk and chunkOdrList , and put it in right place of folder struction ." .
    */
    /* 接口释意 :
        输入文件版本信息 , chunk 仓库路径 , 还原输出根目录 .
    */
    /* 接口职责 :
        依文件版本信息中的 chunk 顺序表 , 从 chunk 仓库逐个读出 chunk 并依序拼接 ,
        写入输出根目录下该文件版本信息所记录的相对路径处 .
    */
    private void reBuildFile(FileVersionInfo fileVersionInfo, Path chunkRepoPath, Path rootPath)
            throws java.io.IOException {
        Path target = rootPath.resolve(fileVersionInfo.relativePath());
        java.nio.file.Files.createDirectories(target.getParent());
        try (java.io.OutputStream out = java.nio.file.Files.newOutputStream(target)) {
            for (String chunkHash : fileVersionInfo.chunkHashes()) {
                out.write(java.nio.file.Files.readAllBytes(
                        chunkRepoPath.resolve(ChunkNaming.chunkFileName(chunkHash))));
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
        this.folderStructionInfo = null;
        this.fileVersionInfos = List.of();
        this.initialized = false;
    }

}
