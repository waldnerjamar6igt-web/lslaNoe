/* 包释意 :
    **应用服务层** : 两条编排线同住一包 .
        一 , **CommandService** —— 写那一路 : 装载 → 交给业务对象 → 落库 , "改怎么做" ;
        二 , **QueryService**   —— 读那一路 : 向 QueryMapper 要数据 → 整理 → 返回记录 , "看怎么做" .
    原话 : "将原来的 queryLayer 和 operationLayer 分别改名为 queryService 和 commandService
            放置在 applicationService 包下" .

    **为什么二者合成一包** :
    它们是一对镜像 : 各自的用例都是"取 → 做 → 落 / 返回"三步 ,
    差别只在其中一路有写 . 分居两包时 , "一次操作怎么编排"要在两处各找一份说法 ;
    合到一包 , 两条线并排可见 , 差异也就不必靠推测 .
    **而端口不在这里** : 每个服务各用哪个 mapper , 是持久化层的事 ,
    故 CommandMapper / QueryMapper 留在 repository ——
    "服务怎么写"与"数据怎么进出"由此分开 , 不互相夹带 .

    **两条线的分工** :
        CommandService : 改那一路 —— 装载 → 交给业务对象 → 落库 ;
        QueryService   : 看那一路 —— 向 QueryMapper 要数据 → 整理 → 返回记录 .
    两条路都**不持有业务数据** , 也都不缓存实例 ;
    区别只在一路上有写 , 一路上没有 .
    **各自的 mapper 也分开** :
    CommandService 只认识 CommandMapper ( 它能写 ) ;
    QueryService 只认识 QueryMapper ( 它一个写方法都没有 ) .

    **它为什么值得单独成层** :
    以前"想显示点什么"就在各自的入口里现写一遍 ,
    于是同一个"列版本"能有三份实现 , 显示的列还不一样 .
    收在这里 , 是为了让"软件向用户提供哪些查询"有一份唯一清单 .
    原话 : "做一个 QueryService 作为 服务于用户 的 纯查询请求 抽象编排层 ,
            利用 QueryEngine 实现 你认为 当前软件 应该 向 用户 提供的 基本 查询 请求" .

    **包内的组件** :
        一 , **CommandService** —— 七个写用例的编排
             ( generateRepo / backUpRepo / restoreVersionTo / removeVersion /
               removeRepo / cleanHeadlessChunk / maintainRepoPathStatus ) .
             它只认识 CommandMapper 与 ChunkManager ; 不写一行 SQL .
        二 , **LockManager** —— 门锁端口 ; 取锁还锁的**纪律**归 CommandService .
             现状 : 门锁尚未接入 , 七个流程都还不取锁 .
        三 , **QueryService** —— 六个读查询的编排 ( 含版本对比 ) .
             它只认识 QueryMapper , 不认识 CommandMapper .
        四 , **VersionVO / FileVO / FolderNodeVO** —— 对比与呈现用的**只读模型** .
             它们是"查询的产物" , 不是持久化对象 :
             装载完即与 Version 实例脱钩 . 由 QueryMapper 产出 , 故归读侧 .
        五 , **QueryFormatter** —— 把记录排成给人看的文字 .
             纯静态 , 不写终端 : 它返回行 , 印到哪里由调用方决定 .

    **原先的中间层已取消** :
    曾有一个 QueryEngine 端口 + RepoQueryEngine 实现 + MapperQueryEngine 过渡件 ;
    它们做的事就是 QueryMapper 本身 , 故一并删除 ——
    端口不必要地多一层 , 只会让人多问一次"到底该看哪一个" .
    原话 : "queryEngine 不必进行保留 , 直接将其职责交给 queryMapper即可" .

    **本包提供的查询 ( 当前软件应当向用户提供的基本那几条 )** :
        一 , **我有哪些仓库** —— listRepos ;
        二 , **这个仓库什么情况** —— getRepo ( 时间跨度 + 自动备份 ) ;
        三 , **它有哪些历史版本** —— listVersions ( 分页 , 新到旧 ) ;
        四 , **这一版里到底有什么** —— getVersion ( 目录树 + 文件元信息 ) ;
        五 , **这个仓库占了多少** —— getRepoStats ( 逻辑量 , 非磁盘实占 ) ;
        六 , **这两版差在哪** —— cmpVersionDiff ( 交给 VersionDiffEngine 的纯函数 ) .
    这六条覆盖了"看仓库 / 看版本 / 看内容 / 看体量 / 看变化"五类问题 ,
    而**刻意不提供**的 , 也有明确理由 :
        一 , **查找某个文件在哪一版** : 那要逐版比对 , 不是单次查询能回答的 ——
             它的做法是"对若干版本各跑一次对比" , 由调用方按需组合 ;
        二 , **磁盘实占** : 要看 chunk 去重后的字节数 ,
             本包与两个 mapper 都没有那个口子 ;
        三 , **还原可行性预检** : 那要读 chunk , 属 CommandService 的还原用例 ,
             不该由查询层揣测 .

    **本包的边界** :
    1. **只读** : 没有写方法 , 也没有事务与锁 .
       原话 : "本组件只读 , 故它面对的竞写只有'读到稍旧的数据'这一种" .
    2. **不做业务判定** : "该不该备份""能不能还原"归业务对象 .
    3. **不假装一致** : 一次查询内的多次读取不是快照 ,
       取不到的条目如实跳过 , 结果上带着这个限度 .
    4. **不缓存** : 每次查询即取即用 , 用完即弃 ;
       本包不会变成又一个"管别人生命周期"的组件 .
*/
package com.lsla.lslanoe.Domain.applicationService;
