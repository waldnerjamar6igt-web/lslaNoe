/* 包释意 :
    **领域层的总入口** .
    本包之下是"这个软件由哪些部分构成"的全部答案 ;
    读这一份 , 胜过在十几个包之间猜谁属于谁 .

    **一条总原则 : 一层 = 一个包** .
    同一个"层"的件不该分居两包 ——
    一旦分居 , 两包就会互指 ( 端口在这包 , 实现在那包 ) ,
    而互指之后 , "谁依赖谁"这个问题就没有答案了 .
    这条原则是 2026-12 整理包结构时定下的 ,
    当时把查询侧的端口与实现合到一处 , 消掉了一个真实的包间环 .

    **分层 ( 自上而下依赖 , 不可反向 )** :
        一 , **repository/** —— 领域核心 : **两个持久化端口** ( CommandMapper / QueryMapper ) 、
             两个业务对象 ( Repo / Version ) 、 以及它们的元信息件
             ( chunk/ 与 metainfo/ ) . 它是"数据是什么" .
             **端口按"写"与"读"分成两个类型** :
             CommandMapper 有权改数据 , QueryMapper 一个写方法都没有 ;
             于是"查询侧只能读"不是一句约定 , 而是类型上的事实 .
        二 , **applicationService/** —— 两条编排线同住一包 :
             **CommandService** : 写那一路 —— 装载 → 交给业务对象 → 落库 , 它是"改怎么做" ;
             **QueryService**   : 读那一路 —— 向 QueryMapper 要数据 → 整理 → 返回记录 ,
             它是"看怎么做" .
             原先二者分居 OperationLayer / QueryLayer 两包 , 各带一个端口与一堆模型 ;
             现在两个服务合成一包 , 端口各自归到 repository ——
             **服务层与持久化层各自成块** , 不再是"每层一包 、 包里再套端口" .
        四 , **VersionDiffEngine/** —— 版本对比 : 一个纯函数 + 一套结论模型 .
             它只吃查询侧产出的快照 , 不吃业务对象 .
        五 , **RepoManageEngine/** —— Repo 实例的生命周期 ( 装载 / 提供 / 摘除 ) .
        六 , **AutoMaintenance/** —— 定期组件 : 自动备份者与自动维护者 .
             二者都是"何时做"的来源 , 故同住一包 ; 本阶段都还是空壳 .

    **依赖方向** :
        AutoMaintenance ─┐
        RepoManageEngine ─┼─▶ applicationService ─┐
                          │     ( Command / Query 两个服务 )
                          └──────────────────────┼─▶ repository ( CommandMapper / QueryMapper )
                                                 └─▶ VersionDiffEngine ( 只吃只读快照 )
        箭头单向向下 ; 反向依赖 ( 业务对象引用服务层或引擎 ) 一律不允许 .
        业务对象 ( Repo / Version ) **不持有任何 mapper** , 也不收临时注入的协作者 .
        **两个 mapper 之间互不依赖** :
        命令侧不需要"读的权限" , 查询侧更不该有"写的可能" .

    **包名的风格** :
    Domain 之下统一用 CamelCase ( CommandService / QueryService / VersionDiffEngine … ) ;
    repository 之下的 chunk 与 metainfo 用 lowercase ——
    那一层管的是"数据的形状" , 不是"一个层" , 故不参与上面的命名规则 .
    这条不一致是有意保留的 , 不是漏改 .
*/
package com.lsla.lslanoe.Domain;
