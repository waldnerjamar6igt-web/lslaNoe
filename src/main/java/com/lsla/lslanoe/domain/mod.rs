// 包释意 :
//    **领域层** .
//    本包之下只有三块 , 且各自只回答一个问题 :
//        **mapper/**           —— 业务层需要哪些持久化操作 ( 只定义接口 ) ;
//        **repository/**       —— 数据是什么形状 ( Repo / Version 与它们的元信息件 ) ;
//        **versionDiffEngine/** —— 两份数据差在哪 ( 一个纯函数 + 一套结论模型 ) .
//    原话 : "domain / mapper ... / repository ... / versionDiffEngine" .
//
//    **一条总原则 : 一个层 = 一个包 , 一层只放一套东西** .
//    mapper 作为**接口**定义领域业务层需要哪些操作 ( commandMapper / queryMapper / chunkManager ) ;
//    其**具体实现**统一放在基础设施层 Infru.mapper , 业务层只依赖本包接口 .
//
//    **依赖方向** :
//        applicationService ──▶ domain.mapper ( 接口 ) ──▶ domain.repository
//                          ├─▶ domain.versionDiffEngine ( 只吃只读快照 )
//                          └─▶ Infru ( system 工具 / hash 工具 )
//        domain.repository ──▶ domain.mapper ( 接口 ) / Infru.system / Infru.hash
//        Infru.mapper ( 具体实现 ) ──▶ domain.mapper ( 接口 ) / domain.repository
//        一 , **mapper 接口依赖 repository** : 端口要交出 Repo / Version 的实例 ,
//             故它认识那两个对象的装配门 ( RepoFactory / VersionFactory ) .
//        二 , **repository 不持有持久化通道** : Repo / Version 不持有 Mapper ,
//             只通过参数接收端口 —— 这是"业务对象不持有数据库连接"那块边界的落点 .
//        三 , **versionDiffEngine 只依赖只读快照** ( VersionVO 等 ) ,
//             不认识 Repo / Version 实例 , 故可以脱离数据库被单独测试 .
//
//    **三块内部的细分** :
//        mapper/      —— 只放持久化接口 : CommandMapper ( 能写 ) 、 QueryMapper ( 只读 ) 、
//                        ChunkManager ( chunk 内容与输出 ) ;
//        repository/  —— 按"对象"分 : repo/ ( Repo 与它的状态类型 、 装配门 ) ,
//                        version/ ( Version 与它的装配门 ) ,
//                        metainfo/ ( FolderStructure / File / 扫描与切分件 ) .
//        versionDiffEngine/ —— 引擎与它的结论模型平铺 ; 这一套本就只为那一个函数服务 .

pub mod mapper;
pub mod repository;
pub mod versionDiffEngine;
