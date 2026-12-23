// 包释意 :
//    **持久化端口 : 按"读 / 写"分成两个类型** .
//    一 , **CommandMapper** —— 让数据变化的那些动作 , 外加事务边界 .
//    二 , **QueryMapper**  —— 看清数据现在是什么 , **一个写方法都没有** .
//
//    **为什么拆成两个** :
//    一个"M 什么都能做"的 mapper , 会让"谁需要它"这件事说不清 ——
//    查询侧为了读一份 repo 列表 , 不该因此有权写库 .
//    拆开之后 , "查询侧只能读"不再是约定 , 而是类型上的事实 :
//    即便它拿到最宽的引用 , 也写不坏任何东西 .
//    原话 : "其实对于只是读用例 不需要调用 mapper ... 将 mapper 中服务于 queryLayer 的
//            部分拆分到 queryMapper , 将原 mapper 命名为 commandMapper" .
//
//    **两者互不依赖** , 只有注释互相提及 .
//    真实实现里它们通常由同一个类实现 ( 共用一个连接 / 事务 ) ,
//    但**对外只暴露各自那一半** :
//    "同一个库"是实现细节 , "两种权限"是设计 .
//
//    **本包只定接口** :
//    定义 domain 业务层需要哪些持久化操作 ( 写 / 读 / chunk 存储 ) ,
//    不包含任何具体存储实现 ; 具体实现统一放在基础设施层 `crate::module::Core::Infru::mapper` .
//
//    **本包不装装配逻辑** :
//    造 Repo / Version 的门 ( RepoFactory / VersionFactory ) 留在对象自己的包里 ——
//    构造器是包级私有的 , 那道门必须跟着对象走 , 否则就等于把构造器改成 public .

#[path = "commandMapper.rs"]
mod commandMapperModule;
pub use commandMapperModule::commandMapper;
#[path = "queryMapper.rs"]
mod queryMapperModule;
pub use queryMapperModule::autoBackupView;
pub use queryMapperModule::queryMapper;

//    **ChunkManager** 与 Mapper 同包收口 :
//    chunk 内容端口负责定义 SQLite 中 chunk 的增删改查与输出接口 , 不持有业务状态 ,
//    与 Mapper 共享同一事务 .

#[path = "chunkManager.rs"]
mod chunkManagerModule;
pub use chunkManagerModule::chunkManager;
