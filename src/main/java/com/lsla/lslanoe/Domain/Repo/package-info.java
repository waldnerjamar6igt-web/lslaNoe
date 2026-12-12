/* 包释意 :
    **repo 的逻辑语义空间** .
    这个包是整个系统中关于"备份一个目标"这件事的全部业务语义所在 ,
    它的两大主业务对象是 Repo 与 Version .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" ;
           "Version和Repo应该是位于同一个包内" .

    **包内的三大主业务对象** :
        原话 : "repo , version , repoStatus 本质上 都是 数据库中 所对应数据的全部影射" .
        一 , **Repo** —— "一个被备份的目标"的内存投影 .
            它发起业务动作 , 协调各子组件 , 并守住边界 ;
            它自身不执行备份 , 删除 , 还原的实际动作 .
            **它影射的是整个 repo 的全部数据** ,
            包括其名下每一个 version , 乃至每一条 chunk 引用关系 .
            原话 : "repo , 其就是repo的全部数据的影射" .
        二 , **Version** —— "某个 repo 之下 , 某个 versionId 所对应的那一个版本"
            的全部数据的所有者 .
            它执行备份 , 删除 , 还原的实际动作 ,
            并因其数据归属而承担一致性要求 .
            原话 : "version 这个对象 是 repo的历史版本数据的全部影射 ,
                    其职责是 完成初始化备份 , 形成历史版本 ,
                    并且删除自身版本的全部数据 , 还原历史版本到指定路径下面" .
        三 , **RepoStatus** —— 本 repo 的"目标路径是否可达"这一状态的影射 .
            它之所以独立 , 是因为这个状态会被多个来源反复写入 ,
            需要自己守住自己那条不变量 .
            原话 : "repoStatus 本质上 都是 数据库中 所对应数据的全部影射" .
    **三者之间的一条贯穿性线索** :
        每个对象都只回答"关于它自己的那一部分数据" ,
        凡是需要**跨版本**才能回答的问题 , 都上收到 Repo ;
        凡是需要**跨组件**才能保证的原子性 , 也上收到 Repo .
        版本删除要删哪些 chunk 引用 , 是本版本的事 ;
        哪些 chunk 已经没人要了 , 是全表的事 , 归 Repo .

    **包内的其余组件 , 按其与两大主业务对象的关系归位** :
        一 , **VersionEngine** —— Version 的生命周期管理组件 .
            Version 的创建 , 加载 , 卸载 , 由它统一驱动 .
            它是本语义空间内 , 唯一知道"有哪些 Version 存在"的地方 .
        二 , **RepoStatus** —— Repo 的"目标路径是否可达"这一状态的独立载体 .
            它连同自己那把锁 , 一并从 Repo 中拆了出来 ,
            因为这个状态会被多个来源反复写入 , 需要自己守住自己那条不变量 .
            原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
                    因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                    竞争写入下 的一致性问题" .
        三 , **Enum/** —— 本语义空间用到的枚举 : 版本状态 , 目标路径可达状态的三态 .
        四 , **BackupPathUnreachableException** —— 备份目标路径不可达异常 .
        五 , **version/** —— Version 的内部结构子包 .
            FolderStructure 与 File 承载"一个版本的全貌" ,
            ChunkBoundaryDetector , VoteCounter , FileIdGenerator 是 File 自身的机制 .
            它们是 Version 的内部零件 , 不属于本语义空间的主干 .
        六 , **chunkManager/** —— Repo 的 chunk 机制管理层 .
            ChunkManager 独占本 repo 的 chunk 文件仓库 , 版本 chunk 引用表 ,
            与 file 历史身份快速识别缓存 , 并对其拥有绝对掌控权 .

    **本包的两条贯穿性约定** :
        一 , **假持有** :
            本包的两个主业务对象 , 都不把子数据真真切切地装进自己 .
            Repo 持有的是**各 version 的 id 引用** , 不是 Version 实例 ;
            Version 持有的是**各文件的元信息投影** , 不是文件本体 .
            权威数据始终在数据库 , 内存中留的只是够用的那把 id .
            原话 : "其本质上是假持有 , 就是其内部不会持太多的数据 ,
                    其真正持有的数据 就是 所有的versionId引用 , 和 repoId , targetPath , generateTime" .
        二 , **伪删除** :
            本包中"删除自己"的接口 , 都不亲自去删任何一行数据 ,
            只在内存对象上打一个待删除标记 ( isRemoved ) ,
            再由一次持久化写回 ( repository.saveRepo / refreshVersion ) 扫描该标记 ,
            真正完成清除 .
            Repo 的标记落在 repo 上 , 触发整个仓库的级联清除 ;
            Version 的标记落在 version 上 , 触发本版本元信息的清除 ;
            二者是同一个机制 , 只是粒度不同 .
            原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
                    这个接口内部会扫描这个标记 , 如果 isRemoved=true ,
                    那么其就会将整个repo的全部数据删除掉" ;
                   "version.removeSelf(); 的实现机制应该同理 , repo.removeSelf()不需要调用任何version" .

    **本包与外部的关系** :
        本包**不向外暴露 Version 的实例** .
        备份与还原由 Repo 发起 , 由 Repo 交予 Version 完成 ,
        外部拿不到 Version , 更拿不到本包内部的任何零件 .
        原话 : "Version.restore只能通过 其所有者Repo间接调用 ,
                不允许任何跨过其所有者Repo的 直接调用" ;
               "Repo.backUp()这个接口 不需要参数" .
*/package com.lsla.lslanoe.Domain.Repo;
