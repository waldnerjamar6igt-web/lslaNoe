// 包释意 :
//    **事件队列基础设施（Infru::eventQueue）**.
//    只把第三方 apalis / apalis-sqlite 装配成可供上层使用的 SQLite 队列组件 ;
//    不定义事件类型 , 不编排业务流程 , 不持有业务状态 .
//
//    **边界** :
//    本包只负责连接池与队列表结构的建立 , 以及把后端交给上层装配 worker ;
//    事件的产生、消费、重试与订阅语义由后续的上层组件决定 .

#[path = "sqliteEventQueue.rs"]
mod sqliteEventQueueModule;
pub use sqliteEventQueueModule::sqliteEventQueue;
