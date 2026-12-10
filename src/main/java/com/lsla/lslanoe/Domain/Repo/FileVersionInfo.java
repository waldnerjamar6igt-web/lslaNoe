package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;
import java.time.Instant;
import java.util.List;

/* 组件释意 :
    某个历史版本中 , 单个文件在那个时刻的完整描述 .
    它是 Version 的子对象 , 与 Version 一同构成"一个历史版本的全貌" :
    Version 持有文件目录结构 ( FolderVersionStructionInfo ) 与这些文件版本信息 ( FileVersionInfo ) ,
    合起来才能把一个历史版本还原出来 .
    它是一个不可变值对象 , 只承载数据 , 不做任何行为 .
*/
/* 持有的数据 :
    1. relativePath : 该文件相对于备份目标根的相对路径 . 原话 : "fileVersionInfos alse restore thie file's
       relative path of the folder , so can we put the file in the right place" . 还原时据此把文件放回正确的位置 .
    2. size : 该文件在备份时刻的字节数 .
    3. lastModifiedTime : 该文件在备份时刻的最后修改时间 .
    4. chunkHashes : 该文件被切分后的 chunk 顺序表 . 原话 : "chunkOdrList : a list . chunkHash in it ,
       it's order just the file chunk order . for restore the file" . 还原时依此顺序把 chunk 拼回原文件 .
    5. sfcFileId : 该文件的"表面身份" , 在文件首次进入备份时自动创建 . 原话 : "sfcFileId : auto create" .
    6. intnlFileId : 该文件的"内部身份" , 用于识别它是不是某个已有文件的演进版本 . 首次备份时为 NULL ,
       由投票机制确定 . 原话 : "intnlFileId : NULL keep just now" .
    7. versionId : 该文件版本信息所属的版本 id . 原话 : "versionId : = folder versionId" .
*/
/* 拥有的状态 :
    无 . 不可变值对象 .
*/
/* 职责和边界 :
    1. 只承载"一个文件在一个版本中的全部还原所需信息" .
    2. 边界 : 不触碰文件系统 , 不读写数据库 , 不认识 chunk 仓库 , 不认识 Repo .
    3. 边界 : 不做投票 , 不分配 id . intnlFileId 由外部的投票组件确定后传入 .
*/
public record FileVersionInfo(
        Path relativePath,
        long size,
        Instant lastModifiedTime,
        List<String> chunkHashes,
        Long sfcFileId,
        Long intnlFileId,
        Long versionId) {

    /* 职责实现 :
        构造一个文件版本信息 , 并把 chunk 顺序表固化为不可变 .
    */
    /* 接口释意 :
        输入该文件的相对路径 , meta data , chunk 顺序表 , 两个身份 id 与所属版本 id .
    */
    /* 接口职责 :
        保证本对象一经创建便不再改变 , 从而可以被安全地在内存与数据库之间传递 .
    */
    public FileVersionInfo {
        chunkHashes = List.copyOf(chunkHashes);
    }

    /* 职责实现 :
        实现原话中的 asFileIntnlFile() : 让 intnlFileId 取 sfcFileId .
        用于该文件还没有被投票确定内部身份的场合 ( 首次进入备份 , 或空文件 ) .
    */
    /* 接口释意 :
        无输入 , 返回一个内部身份等于表面身份的文件版本信息 .
    */
    /* 接口职责 :
        为尚未拥有内部身份的文件提供一个初始身份 , 使其可以参与后续的 chunk 引用登记 .
    */
    public FileVersionInfo asFileIntnlFile() {
        return new FileVersionInfo(relativePath, size, lastModifiedTime, chunkHashes, sfcFileId, sfcFileId, versionId);
    }

}
