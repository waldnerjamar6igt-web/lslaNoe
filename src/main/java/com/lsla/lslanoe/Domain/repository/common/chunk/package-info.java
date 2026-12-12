/* 包释意 :
    **chunk 机制的公共件** .
    它管的是"chunk 是什么 , 存在哪 , 被谁引用 , 什么时候可以扔" ,
    是与本 repo 的备份还原机制深度耦合的技术实现层 .
    原话 : "我对其设计成一个 每个repo都有的一个组件对象 , 是一个 非常底层的 ,
            和当前 Repo Version的 深度定制化 备份和还原机制 深度耦合在一起的
            一个 技术实现 部件" .

    **它之所以单独成包 , 而非塞进 Repo 或 Version 之一** :
    Repo 与 Version 都要用它 ;
    放进任一方 , 另一方都得跨包依赖 , 于是形成环 .
    原话 : "如果有这两者都需要用到的工具类 ,
            那就整体放在 repository 包里面你自己分出来的包里面" .

    **包内的组件** :
        一 , **ChunkBackUpWindow** —— 备份窗口 .
            一次备份期间发出去的一件 , 是各 File 在 initBackUp 内部
            与 chunk 机制打交道时唯一能碰的东西 .
            它是**暂存区** , 不是仓库 ; 一切落地必经持有它的 Repo .
        二 , **ChunkCacheSnapshot** —— 某一时刻身份识别缓存的不可变拷贝 .
            它是身份识别投票的唯一依据 .
        三 , **ChunkRefs** —— 两张引用表的数据契约 .
            表1 ( chunkHash-versionId ) 是 chunk 存活的唯一权威 ;
            表2 ( chunkHash-intnlFileId ) 是身份归属的权威 .
            它的实现落在 Mapper 一侧 .
        四 , **ChunkFiles** —— chunk 文件仓库的文件系统操作 .
            它是**无状态的静态工具类** : 只提供"往仓库里放一块" ,
            "从仓库里取一块" , "把整个仓库删掉" ,
            路径由调用方以参数给出 .
            原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
        五 , **ChunkHashes** —— chunk 内容哈希的计算 .
            同样是**无状态的静态工具类** .
        六 , **ChunkNaming** —— chunk 文件命名约定的唯一持有者 .
            文件名直接就是 chunkHash , 不加任何后缀 .
        七 , **FileRef** —— 单个文件对 chunk 的引用结果 .
            它是 Version 与 chunk 机制之间搬运数据的传递物 .
        八 , **ChunkWindowBusyException** —— "备份正在占用缓存" .
            悲观拒绝锁的拒绝面 .
        九 , **ChunkWindowWatchdog** —— 窗口看门狗 .
            它也是**无状态的静态工具类** :
            接受一份窗口登记 , 到点替持有者关掉它 ;
            处置动作由调用方给出 , 因为只有调用方知道那把锁 .

    **本包的边界** :
    本包**不做 chunk 的切分 , 不做身份投票** .
    二者是 File 自身的静态机制 , 是"一个文件如何完成自己的备份"的组成部分 ,
    与"缓存怎么刷新 , chunk 文件怎么存"互不相干 .
    原话 : "chunkRepository本质上只是管理缓存的刷新 , 维护chunk文件仓库 ,
            并且在软件Repo完成实例化的同时从数据库加载缓存到内存 ,
            并且在Version 备份 , 删除的时候 刷新缓存的组件 ,
            其职责紧密依附于其持有的数据 , 而不管 chunk的切分 和 投票" .
*/
package com.lsla.lslanoe.Domain.repository.common.chunk;
