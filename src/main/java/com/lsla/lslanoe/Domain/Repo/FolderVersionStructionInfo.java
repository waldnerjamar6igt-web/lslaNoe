package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;

/* 组件释意 :
    某个历史版本中 , 备份目标目录的文件夹结构信息 .
    它与 FileVersionInfo 同为 Version 的子对象 :
    一个说清"有哪些文件夹 , 每个文件夹长什么样" , 一个说清"有哪些文件 , 每个文件长什么样" ,
    二者合起来构成一个历史版本的完整还原依据 .
    它是一个不可变值对象 , 只承载数据 , 不做任何行为 .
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
    无 . 不可变值对象 .
*/
/* 职责和边界 :
    1. 只承载"一个版本中目标目录的文件夹结构与各文件夹的 meta data" .
    2. 边界 : 不触碰文件系统 , 不读写数据库 , 不认识 chunk 仓库 , 不认识 Repo .
    3. 边界 : 不做目录树的实际重建 , 重建由 Version 在还原时调用 .
*/
public record FolderVersionStructionInfo(
        Path relativePath,
        Instant lastModifiedTime,
        List<Path> children,
        List<Path> files) {

    /* 职责实现 :
        构造一个文件夹结构信息 , 并把子节点列表固化为不可变 .
    */
    /* 接口释意 :
        输入该文件夹的相对路径 , 最后修改时间 , 直属子文件夹列表与直属文件列表 .
    */
    /* 接口职责 :
        保证本对象一经创建便不再改变 , 从而可以被安全地在内存与数据库之间传递 .
    */
    public FolderVersionStructionInfo {
        children = List.copyOf(children);
        files = List.copyOf(files);
    }

}
