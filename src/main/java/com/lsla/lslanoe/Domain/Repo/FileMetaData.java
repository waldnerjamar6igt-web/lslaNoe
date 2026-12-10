package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.Set;

/* 组件释意 :
    FileMetaData 是**某个文件在备份时刻的原文件属性**的实例投影 .
    它把"这个文件本身是什么样"这件事集中在一处 , 与 File 持有的另两类性质不同的数据分开 :
        一类是原文件属性 ( 本类 ) ;
        一类是备份产生的产物 ( chunk 哈希顺序表 ) ;
        一类是本软件赋予该文件的身份 ( sfcFileId / intnlFileId / versionId ) .
    区分这三者 , 是因为它们回答的是三个不同的问题 :
        属性 —— 这个文件原本是什么样 ;
        产物 —— 这个文件的内容存在哪里 ;
        身份 —— 它是不是某个已有文件的演进版本 .
    原话 : "fileMetaDatas : a list . every Node 'fileMetaData' contains the meta data of each file in target folder ." ;
           "combine the fileMetaDatas and chunkOdrLists together as FileVersionInfos" .
*/
/* 持有的数据 :
    1. size : 该文件在备份时刻的字节数 .
    2. lastModifiedTime : 该文件在备份时刻的最后修改时间 .
    3. permissions : 该文件的 POSIX 权限位 . 还原时据此恢复可执行位与读写权限 ,
       使还原出的文件保持原有的可执行性 . 在不支持 POSIX 权限的系统上为空集 .
    4. owner : 该文件属主的用户名 . 在不支持属主的系统上为空 .
    5. group : 该文件属组的组名 . 在不支持属组的系统上为空 .
*/
/* 拥有的状态 :
    无 . 不可变值对象 .
*/
/* 职责和边界 :
    1. 只承载"文件在备份时刻的原文件属性"这一份数据 .
    2. 边界 : 不含 chunk 信息 , 不含身份 id , 不含相对路径 —— 那三者属于 File 自身 .
    3. 边界 : 不做任何文件系统操作 . 属性的读取由采集方完成 , 属性的恢复由 Version 完成 .
    4. 边界 : 不判断属性是否"重要" , 不做取舍 , 一律如实记录 .
*/
public record FileMetaData(
        long size,
        Instant lastModifiedTime,
        Set<PosixFilePermission> permissions,
        String owner,
        String group) {

    /* 职责实现 :
        构造一份文件元数据 , 并把权限集合固化为不可变 .
    */
    /* 接口释意 :
        输入字节数 , 最后修改时间 , 权限位集合 , 属主名与属组名 .
    */
    /* 接口职责 :
        保证本对象一经创建便不再改变 , 从而可以被安全地在内存与数据库之间传递 .
    */
    public FileMetaData {
        permissions = permissions == null ? Set.of() : Set.copyOf(permissions);
    }

}
