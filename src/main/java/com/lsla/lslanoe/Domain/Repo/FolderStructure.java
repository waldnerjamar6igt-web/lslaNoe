package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    FolderStructure 是 Repo 的某个特定 Version 下的**文件夹结构**在内存中的实例投影 .
    它是 Version 的子组件 : 一个 Version 由一棵 FolderStructure 与若干个 File 共同构成 ,
    二者合起来构成"一个历史版本的全貌" , 使该 Version 具备还原的能力 .
    原话 : "folderStruction : data struction is a tree , every Node is a symbol of each folder ,
    node have the folder's meta data . tree's struction and order are the folder's struction and order" .
    因此本类是一棵树 , 每个节点(即每个文件夹)各自持有自己的原文件属性 .
    它不是不可变值对象 , 而是一个有自身状态与行为的对象 .
*/
/* 持有的数据 :
    1. relativePath : 该文件夹相对于备份目标根的相对路径 .
    2. metaData : 该文件夹在备份时刻的原文件属性 , 与 File 持有同一种 FileMetaData .
       还原时据此恢复该目录的最后修改时间与权限位 .
    3. children : 该文件夹直属子文件夹的实例投影列表 . 每个子节点各自持有自己的 metaData ,
       保持顺序 , 顺序即树的顺序 , 还原时据此按层次重建目录结构 .
    保留逐层的子节点对象 , 而不是拍平成一维的路径列表 , 是因为原话要求每个节点都持有自己的
    metaData , 且 "tree's struction and order are the folder's struction and order" .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    职责 :
    1. 为 Version 的还原提供文件夹结构与各文件夹的 metaData ,
       使 Version 能够重建出与备份时刻一致的目录形态 .
    2. 承载目录的层次与顺序 , 供 Version 按层次重建目录 .
    边界 :
    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 , 被 Version 调用以实现整体的版本还原 .
    2. 本类不触碰文件系统 , 不创建目录 , 不写文件 . 实际的重建动作由 Version 执行 .
    3. 本类不读写数据库 , 不认识 Repo .
    4. 本类不认识 chunk , 不涉及 chunk 的引用与存储 .
    5. 本类不含文件 . 文件由 Version 与 File 承载 , 二者在还原时按相对路径对齐 .
*/
public class FolderStructure {

    private final Path relativePath;
    private final FileMetaData metaData;
    private final List<FolderStructure> children;

    /* 职责实现 :
        构造一个文件夹结构的内存投影 .
    */
    /* 接口释意 :
        输入该文件夹的相对路径 , 原文件属性 , 直属子文件夹的实例投影列表 .
    */
    /* 接口职责 :
        建立本文件夹的结构依据 , 使 Version 得以按层次重建目录并恢复各目录的 metaData .
    */
    public FolderStructure(Path relativePath, FileMetaData metaData, List<FolderStructure> children) {
        this.relativePath = Objects.requireNonNull(relativePath, "relativePath");
        this.metaData = Objects.requireNonNull(metaData, "metaData");
        this.children = List.copyOf(children);
    }

    public Path getRelativePath() {
        return relativePath;
    }

    /* 职责实现 :
        暴露该文件夹在备份时刻的原文件属性 .
    */
    /* 接口释意 :
        无输入 , 输出原文件属性 .
    */
    /* 接口职责 :
        供 Version 在还原时恢复该目录的最后修改时间与权限位 .
    */
    public FileMetaData getMetaData() {
        return metaData;
    }

    /* 职责实现 :
        暴露本文件夹的直属子文件夹 .
    */
    /* 接口释意 :
        无输入 , 输出直属子文件夹实例投影的只读视图 .
    */
    /* 接口职责 :
        供 Version 按层次重建目录结构 , 并逐层恢复各目录的原文件属性 .
    */
    public List<FolderStructure> getChildren() {
        return children;
    }

}
