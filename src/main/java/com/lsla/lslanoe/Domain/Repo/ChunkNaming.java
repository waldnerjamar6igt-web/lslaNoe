package com.lsla.lslanoe.Domain.Repo;

/* 组件释意 :
    chunk 文件的命名约定 .
    这不是一个业务组件 , 而是一个被两处共用的约定持有者 :
        一处是 chunk 仓库 ( repoImplChildComponent.ChunkRepo ) 负责按此约定写出 chunk 文件 ;
        一处是 Version 负责按此约定读回 chunk 文件 .
    抽出来是为了让这个约定只有一份 , 避免两处各写各的 .
*/
/* 持有的数据 :
    无 . 只持有常量与方法 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 只负责 chunk 文件的命名规则 : <chunkHash>.chunk .
    2. 边界 : 不做任何文件系统操作 , 不判断 chunk 是否存在 , 不涉及 chunk 的内容 .
*/
public final class ChunkNaming {

    /* chunk 文件的后缀 . 原话 : "each eachFile named as chunkHash.chunk" . */
    public static final String CHUNK_FILE_SUFFIX = ".chunk";

    private ChunkNaming() {
    }

    /* 职责实现 :
        依据 chunkHash 得出 chunk 文件在 chunk 仓库中的文件名 .
        纯计算 , 不触碰文件系统 .
    */
    /* 接口释意 :
        输入 chunkHash , 输出该 chunk 在磁盘上的文件名 .
    */
    /* 接口职责 :
        供 chunk 仓库写文件与 Version 读文件共用 , 保证两侧对同一 chunk 的寻址完全一致 .
    */
    public static String chunkFileName(String chunkHash) {
        return chunkHash + CHUNK_FILE_SUFFIX;
    }

}
