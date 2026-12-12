/* 包释意 :
    **repo 的逻辑语义空间** .
    这个包是整个系统中关于"备份一个目标"这件事的全部业务语义所在 ,
    它的两大主业务对象是 Repo 与 Version .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" ;
           "Version和Repo应该是位于同一个包内" .

    **包内的两大主业务对象** :
        一 , **Repo** —— "一个被备份的目标"的内存投影 .
            它发起业务动作 , 协调各子组件 , 并守住边界 ;
            它自身不执行备份 , 删除 , 还原的实际动作 .
        二 , **Version** —— "某个 repo 之下 , 某个 versionId 所对应的那一个版本"
            的全部数据的所有者 .
            它执行备份 , 删除 , 还原的实际动作 ,
            并因其数据归属而承担一致性要求 .

    **包内的其余组件 , 按其与两大主业务对象的关系归位** :
        一 , **VersionEngine** —— Version 的生命周期管理组件 .
            Version 的创建 , 加载 , 卸载 , 由它统一驱动 .
            它是本语义空间内 , 唯一知道"有哪些 Version 存在"的地方 .
        二 , **Enum/** —— 本语义空间用到的枚举 : 版本状态 , 目标路径可达状态的三态 .
        三 , **BackupPathUnreachableException** —— 备份目标路径不可达异常 .
        四 , **version/** —— Version 的内部结构子包 .
            FolderStructure 与 File 承载"一个版本的全貌" ,
            ChunkBoundaryDetector , VoteCounter , FileIdGenerator 是 File 自身的机制 .
            它们是 Version 的内部零件 , 不属于本语义空间的主干 .
        五 , **chunkManager/** —— Repo 的 chunk 机制管理层 .
            ChunkManager 独占本 repo 的 chunk 文件仓库 , 版本 chunk 引用表 ,
            与 file 历史身份快速识别缓存 , 并对其拥有绝对掌控权 .

    **本包与外部的关系** :
        本包**不向外暴露 Version 的实例** .
        备份与还原由 Repo 发起 , 由 Repo 交予 Version 完成 ,
        外部拿不到 Version , 更拿不到本包内部的任何零件 .
        原话 : "Version.restore只能通过 其所有者Repo间接调用 ,
                不允许任何跨过其所有者Repo的 直接调用" ;
               "Repo.backUp()这个接口 不需要参数" .
*/package com.lsla.lslanoe.Domain.Repo;
