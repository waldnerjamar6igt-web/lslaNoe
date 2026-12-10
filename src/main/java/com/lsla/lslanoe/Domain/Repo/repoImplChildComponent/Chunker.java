package com.lsla.lslanoe.Domain.Repo.repoImplChildComponent;

import java.io.IOException;
import java.nio.file.Path;
import java.util.List;

/* 组件释意 :
    chunk 切分器 .
    它是 Repo 的实现子组件 , 存在的唯一意义是实现 Repo 的备份职责 :
    把一个文件切成若干 chunk , 并为每个 chunk 算出内容哈希 , 使相同内容能够得到相同的哈希 ,
    从而让 chunk 仓库能够识别出"这个 chunk 我已经有了" .
    它是纯计算组件 , 不碰文件系统 , 不碰数据库 .
*/
/* 持有的数据 :
    1. chunkSize : 切分块大小 , 默认 4MB . 固定长度切分 , 最后一块可以小于该值 .
    2. hashAlgorithm : 内容哈希算法 , 固定 SHA-256 .
    两者都是构造时注入 , 不设全局可改状态 .
*/
/* 拥有的状态 :
    无 . 切分行为本身不改变本组件的状态 .
*/
/* 职责和边界 :
    1. 读取一个文件的内容 , 按固定长度切块 , 逐块计算哈希 , 产出"哈希顺序表 + 各块内容" .
    2. 边界 : 不写 chunk 仓库 . 写盘是 ChunkRepo 的职责 .
    3. 边界 : 不分配任何 id , 不认识 Version , 不认识 Repo .
    4. 边界 : 不做内容寻址去重的判断 . "这个 chunk 是否已经存在"是 ChunkRepo 的判断 .
*/
final class Chunker {

    /* 默认切块大小 : 4MB . */
    static final int DEFAULT_CHUNK_SIZE = 4 * 1024 * 1024;

    private final int chunkSize;

    /* 职责实现 :
        构造一个切分器 , 指定切块大小 .
    */
    /* 接口释意 :
        输入切块大小 ( 字节 ) .
    */
    /* 接口职责 :
        确立本组件后续所有切分行为的块大小 .
    */
    Chunker(int chunkSize) {
        this.chunkSize = chunkSize;
    }

    /* 职责实现 :
        实现原话中的 CutIntoChunks : 把一个文件切块并产出哈希顺序表 .
    */
    /* 接口释意 :
        输入待切分文件的路径 , 输出切分结果 .
    */
    /* 接口职责 :
        产出该文件在本次备份中的 chunk 哈希顺序表与各 chunk 的原始内容 , 供调用方登记引用与写入 chunk 仓库 .
    */
    ChunkedFile cutIntoChunks(Path filePath) throws IOException {
        throw new UnsupportedOperationException("切分实现待补");
    }

    /* 组件释意 :
        切分结果 : 一份文件被切分后的全部产物 .
    */
    /* 持有的数据 :
        1. chunkHashes : 各 chunk 的哈希 , 顺序即文件内 chunk 的先后顺序 .
        2. chunkContents : 各 chunk 的原始内容 , 与 chunkHashes 一一对应 .
    */
    /* 拥有的状态 :
        无 . 不可变值对象 .
    */
    /* 职责和边界 :
        1. 只承载一次切分的结果 .
        2. 边界 : 不触碰文件系统与数据库 .
    */
    record ChunkedFile(List<String> chunkHashes, List<byte[]> chunkContents) {
    }

}
