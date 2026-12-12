package com.lsla.lslanoe.Domain.repository.chunk;

import java.sql.SQLException;

/* 组件释意 :
    chunk 引用登记的**出口** .
    它是一个函数式接口 : 只声明"登记一个 chunk 的引用"这一个动作 ,
    不关心登记到哪里去 .
    实现由持久化层 ( Mapper ) 提供 ; 备份期间 , 各文件经由它把引用登记交出去 ,
    于是 Version 与 File 都不必知道数据库的存在 .
    原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
            其本质上就是工具静态函数 ,
            甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
*/
/* 影射的数据 :
    无 . 它只承载一个动作 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 维护两张引用表 :
        一 , 表1 ( chunk_ref_version ) : 该版本需要这个 chunk ;
        二 , 表2 ( chunk_ref_file ) : 这个 chunk 属于这个内部文件身份 .
    2. **本接口不判断 chunk 是否该被删除** , 那是表1 的事实 .
    3. 边界 : 不认识文件 , 不认识版本实例 , 不写 chunk 文件 .
       写入 chunk 文件是另一件事 , 由备份方另行完成 .
*/
/* 一致性 :
    一 , **本接口自身不加锁** :
        并发控制由数据库事务与调用方的编排共同承担 .
    二 , **登记本身是幂等的** :
        同一对 ( chunkHash , 身份 ) 重复登记无副作用 ,
        故并发登记不会互相破坏 .
    三 , **跨多条写入没有原子性** :
        写表1 与写表2 是两次独立的写 , 中途失败会留下"引用已建 , 身份未定"的中间态 ;
        故上层必须把"落文件 + 落引用"整批安排在提交阶段 ,
        且**先落文件 , 后落引用** ;
        顺序反了会产生悬挂引用 .
*/
@FunctionalInterface
public interface ChunkRefWriter {

    /* 职责 : 登记一个 chunk 的引用 .
       输入 : repoId , chunk 哈希 , 该 chunk 所属的内部文件身份 , 以及需要它的版本 id .
       一致性 : 并发登记安全 ; 单条写入原子 , 跨两条写入不原子 . */
    void writeRef(Long repoId, String chunkHash, Long intnlFileId, Long versionId)
            throws SQLException;
}
