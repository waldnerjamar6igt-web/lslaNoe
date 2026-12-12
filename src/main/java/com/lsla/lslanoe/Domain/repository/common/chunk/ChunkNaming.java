package com.lsla.lslanoe.Domain.repository.common.chunk;

/* 组件释意 :
    chunk 文件的命名约定 .
    这是一个**无状态的静态工具类** : 它不持有任何数据 ,
    只约定"chunk 文件叫什么" , 使写入侧与读出侧对同一 chunk 的寻址完全一致 .
    原话 : "我认为应该将切出来的chunk的文件名 直接就是 chunkHash 而不需要后缀了" .
    **它为何是静态方法 , 而非一个对象** :
    这类"约定"不需要状态 , 也不需要被谁持有 ;
    做成对象 , 反而要求有人去构造它 , 去持有它 , 去传递它 ,
    全是无谓的耦合 .
    原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
*/
/* 影射的数据 :
    无 . 只持有常量与静态方法 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 只负责 chunk 文件的命名规则 : 文件名直接就是 chunkHash , 不加任何后缀 .
       chunkHash 是 SHA-256 摘要 , 本身已经自说明 , 无须再附加后缀 .
    2. 边界 : 不做任何文件系统操作 , 不判断 chunk 是否存在 , 不涉及 chunk 的内容 .
    3. 边界 : 不认识 Repo , 不认识 Version , 不认识 chunk 引用关系 .
*/
public final class ChunkNaming {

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
        供 chunk 仓库写文件与读文件共用 , 保证两侧对同一 chunk 的寻址完全一致 .
    */
    /* 一致性 :
        竞写 : 无 . 它是纯计算 , 不读任何共享状态 , 也不产生任何副作用 .
        原子性 : 不涉及 . 本接口不触及任何数据 , 故无原子性可言 .
    */
    public static String chunkFileName(String chunkHash) {
        return chunkHash;
    }

}
