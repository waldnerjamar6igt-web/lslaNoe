/* 包释意 :
    **Repo 的 chunk 机制管理层** .
    它管的是"chunk 是什么 , 存在哪 , 被谁引用 , 什么时候可以扔" ,
    是与本 repo 的备份还原机制深度耦合的技术实现层 .
    原话 : "我对其设计成一个 每个repo都有的一个组件对象 , 是一个 非常底层的 ,
            和当前 Repo Version的 深度定制化 备份和还原机制 深度耦合在一起的
            一个 技术实现 部件" .

    **包内的组件** :
        一 , **ChunkManager** —— 本 repo 的 chunk 机制的唯一掌控者 .
            它持有整个 chunk 文件仓库 , 版本 chunk 引用表 ,
            与 file 历史身份快速识别缓存 , 并对这些数据拥有绝对掌控权 :
            一切更改必经它 , 不可越过 .
            原话 : "他对这些数据拥有绝对的掌控权限 ,
                    对这些数据的全部更改都必须通过调用chunkManager实现 ,不可越过" .
        二 , **ChunkBackUpWindow** —— 备份窗口 .
            一次备份期间发出去的一件 , 是各 File 在 initBackUp 内部
            与 chunk 机制打交道时唯一能碰的东西 .
            它是**暂存区** , 不是仓库 ; 一切落地必经 ChunkManager .
        三 , **ChunkCacheSnapshot** —— 某一时刻身份识别缓存的不可变拷贝 .
            它是身份识别投票的唯一依据 .
        四 , **ChunkCacheInDB** —— 两张引用表的实际读写 .
            **只由 ChunkManager 调用** , 不允许其他组件直接调用 .
        五 , **ChunkNaming** —— chunk 文件命名约定的唯一持有者 .
            文件名直接就是 chunkHash , 不加任何后缀 .
        六 , **FileRef** —— 单个文件对 chunk 的引用结果 .
            它是 Version 与 chunk 机制之间搬运数据的传递物 .
        七 , **ChunkWindowBusyException** —— "备份正在占用缓存" .
            悲观拒绝锁的拒绝面 .
        八 , **ChunkWindowWatchdog** —— 窗口看门狗 .
            窗口闲置过久则主动销毁 , 以防内存泄漏 .

    **本包的边界** :
    本包**不做 chunk 的切分 , 不做身份投票** .
    二者是 File 自身的静态机制 , 是"一个文件如何完成自己的备份"的组成部分 ,
    与"缓存怎么刷新 , chunk 文件怎么存"互不相干 .
    原话 : "chunkRepository本质上只是管理缓存的刷新 , 维护chunk文件仓库 ,
            并且在软件Repo完成实例化的同时从数据库加载缓存到内存 ,
            并且在Version 备份 , 删除的时候 刷新缓存的组件 ,
            其职责紧密依附于其持有的数据 , 而不管 chunk的切分 和 投票" .
*/package com.lsla.lslanoe.Domain.Repo.chunkManager;
