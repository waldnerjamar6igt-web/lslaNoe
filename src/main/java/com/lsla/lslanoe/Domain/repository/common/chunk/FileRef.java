package com.lsla.lslanoe.Domain.repository.common.chunk;

import java.util.List;

/* 组件释意 :
    单个文件对 chunk 的引用结果 .
    它承载"某个文件用到了哪些 chunk , 它归属哪个内部身份"这一事实 .
    它被放在 common/chunk 包 , 是因为它描述的是 chunk 的引用关系 , 而非 Version 自身的固有物 :
    Version 产出它 , Repo 消费它 , 两者之间的传递物 .
    放在 common 包同时避开了 version 与 chunk 两包互相依赖所成的环 ,
    原先那个 chunkManager 包已随该组件一同解散 .
*/
/* 影射的数据 :
    该文件本次用到的 chunk 哈希顺序表 , 与投票定出的内部身份 .
*/
/* 拥有的状态 :
    无 . 不可变值对象 .
*/
/* 职责和边界 :
    1. 只承载单个文件的 chunk 引用产出 .
    2. 边界 : 不承载 metaData , metaData 由 File 自身持有 .
    3. 边界 : 不触碰数据库与内存缓存 . 它只是数据的搬运 ,
       真正改写缓存的动作由持有缓存的 Repo 完成 .
*/
/* 一致性 :
    **本类是不可变的 , 故它没有竞写问题** .
    它只承载"某个文件用到了哪些 chunk , 它归属哪个身份"这一已经确定的事实 ,
    而事实一旦确定 , 就不再变化 .
    它位于 Version 与 chunk 机制之间的传递路径上 ,
    传递动作本身是单向的 , 不涉及共享状态的改写 .
*/
public record FileRef(List<String> chunkHashes, Long intnlFileId) {
}
