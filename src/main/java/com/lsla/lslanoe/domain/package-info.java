/* 包释意 :
    **领域层** .
    本包之下只有三块 , 且各自只回答一个问题 :
        **mapper/**           —— 数据怎么进出 ( 两个端口 : 写的那半 , 读的那半 ) ;
        **repository/**       —— 数据是什么形状 ( Repo / Version 与它们的元信息件 ) ;
        **versionDiffEngine/** —— 两份数据差在哪 ( 一个纯函数 + 一套结论模型 ) .
    原话 : "domain / mapper ... / repository ... / versionDiffEngine" .

    **一条总原则 : 一个层 = 一个包 , 一层只放一套东西** .
    整理前 , 端口散在 repository , 服务与端口混在 applicationService ,
    于是"某个类该去哪"每次都要重新想一遍 ;
    整理后 , 三块各占一个顶层包 , 看目录就知道它在回答哪个问题 .

    **依赖方向 ( 单向 , 不可反 )** :
        applicationService ──▶ domain.mapper ──▶ domain.repository
                          └─▶ domain.versionDiffEngine ( 只吃只读快照 )
        一 , **mapper 依赖 repository** : 端口要交出 Repo / Version 的实例 ,
             故它认识那两个对象的装配门 ( RepoFactory / VersionFactory ) .
        二 , **repository 谁都不依赖** : Repo / Version 不认识 mapper ,
             也不认识任何引擎 —— 这是"业务对象不持有持久化通道"那块边界的落点 .
        三 , **versionDiffEngine 只依赖只读快照** ( VersionVO 等 ) ,
             不认识 Repo / Version 实例 , 故可以脱离数据库被单独测试 .

    **三块内部的细分** :
        mapper/      —— 两个端口各一个文件 : CommandMapper ( 能写 ) 、 QueryMapper ( 只读 ) .
        repository/  —— 按"对象"分 : repo/ ( Repo 与它的状态类型 、 装配门 ) ,
                        version/ ( Version 与它的装配门 ) ,
                        chunk/ ( chunk 内容端口与哈希 ) ,
                        metainfo/ ( FolderStructure / File / 扫描与切分件 ) .
        versionDiffEngine/ —— 引擎与它的结论模型平铺 ; 这一套本就只为那一个函数服务 .
*/
package com.lsla.lslanoe.domain;
