// 包释意 :
//    **应用服务层** : 把"用户下令"变成"按这个顺序做这几步" .
//    本包之下按**读写两条路**分开 :
//        一 , **commandService/** —— 写那一路 : 装载 → 交给业务对象 → 落库 ;
//        二 , **queryService/**   —— 读那一路 : 向 QueryMapper 要数据 → 整理 → 返回记录 .
//    门锁机制收口在独立包 :
//        三 , **lock/** —— 锁请求 / 锁端口 / 进程内实现 / 锁守卫 ; 只由 CommandService 显式调用 .
//    另有两条**按时间驱动**的组件包 :
//        四 , **others/autoMaintenance/**  —— 定期组件 ( 自动备份者 / 自动维护者 ) ;
//        五 , **others/repoManageEngine/** —— Repo 实例的生命周期 ( 启动装载 / 提供引用 / 摘除 ) .
//    原话 : "将原来的 queryLayer 和 operationLayer 分别改名为 queryService 和 commandService
//            放置在 applicationService 包下" .
//
//    **为什么按读写分 , 而不是按"用例"分** :
//    两条路的差别不在业务话题 , 而在**权限** :
//    写那一路编排 CommandMapper 与 ChunkManager ; 读那一路连一个写方法都拿不到 .
//    按路分包 , 于是"这个服务能写吗"看它在哪个包就知道 —— 不必翻构造器 .
//    例外只有一处 : CommandService 持有 QueryMapper 的只读 getRepoIdForVersion ,
//    仅用于 versionId 取锁前解析锁键 ; 它仍不借 QueryMapper 写库 , 取锁还锁只走 lock 包 .
//
//    **本包的一致形状** :
//    每个服务都是"三步走的编排器", 且**都不缓存业务实例** :
//    取 → 做 → 落 / 返回 , 用完即弃 .
//    故本层不会变成又一个"管别人生命周期"的东西 .

pub mod commandService;
pub mod lock;
pub mod others;
pub mod queryService;
