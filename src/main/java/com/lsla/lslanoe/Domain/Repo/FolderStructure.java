package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    FolderStructure 是 Repo 的某个特定 Version 下的**文件夹结构**在内存中的实例投影 .
    它是 Version 的子组件 : 一个 Version 由一棵 FolderStructure 与若干个 File 共同构成 ,
    二者合起来构成"一个历史版本的全貌" , 使该 Version 具备还原的能力 .
    它不是不可变值对象 , 而是一个有自身状态与行为的对象 .
*/
/* 持有的数据 :
    1. relativePath : 该文件夹相对于备份目标根的相对路径 .
    2. lastModifiedTime : 该文件夹在备份时刻的最后修改时间 .
    3. children : 该文件夹直属子文件夹的相对路径列表 . 保持顺序 , 顺序即树的顺序 ,
       还原时据此按层次重建目录结构 .
    4. files : 该文件夹直属文件的相对路径列表 . 保持顺序 .
    保留逐层的直属子节点 , 而不是拍平成一维列表 , 是因为原话要求
    "tree's struction and order are the folder's struction and order" , 即结构与顺序都要还原 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    职责 :
    1. 为 Version 的还原提供文件夹结构与各文件夹的 metaData ,
       使 Version 能够重建出与备份时刻一致的目录形态 .
    2. 承载目录结构与其中文件的相对路径 , 供 Version 定位每个文件的落位 .
    边界 :
    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 , 被 Version 调用以实现整体的版本还原 .
    2. 本类不触碰文件系统 , 不创建目录 , 不写文件 . 实际的重建动作由 Version 执行 .
    3. 本类不读写数据库 , 不认识 Repo .
    4. 本类不认识 chunk , 不涉及 chunk 的引用与存储 .
*/
public class FolderStructure {

    private final Path relativePath;
    private final Instant lastModifiedTime;
    private final List<Path> children;
    private final List<Path> files;

    /* 职责实现 :
        构造一个文件夹结构的内存投影 .
    */
    /* 接口释意 :
        输入该文件夹的相对路径 , 最后修改时间 , 直属子文件夹列表与直属文件列表 .
    */
    /* 接口职责 :
        建立本文件夹的结构依据 , 使 Version 得以按层次重建目录并恢复各目录的 metaData .
    */
    public FolderStructure(Path relativePath, Instant lastModifiedTime, List<Path> children, List<Path> files) {
        this.relativePath = Objects.requireNonNull(relativePath, "relativePath");
        this.lastModifiedTime = Objects.requireNonNull(lastModifiedTime, "lastModifiedTime");
        this.children = List.copyOf(children);
        this.files = List.copyOf(files);
    }

    public Path getRelativePath() {
        return relativePath;
    }

    public Instant getLastModifiedTime() {
        return lastModifiedTime;
    }

    /* 职责实现 :
        暴露本文件夹的直属子文件夹 .
    */
    /* 接口释意 :
        无输入 , 输出直属子文件夹相对路径的只读视图 .
    */
    /* 接口职责 :
        供 Version 按层次重建目录结构 .
    */
    public List<Path> getChildren() {
        return children;
    }

    /* 职责实现 :
        暴露本文件夹的直属文件 .
    */
    /* 接口释意 :
        无输入 , 输出直属文件相对路径的只读视图 .
    */
    /* 接口职责 :
        供 Version 核对本文件夹所含的文件 .
    */
    public List<Path> getFiles() {
        return files;
    }

}
