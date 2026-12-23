// 包释意 :
//    **备份实现核心** .
//    本包集中放置备份功能的三层实现 :
//        applicationService —— 用例编排 ;
//        domain             —— 领域模型与持久化接口 ;
//        Infru              —— 除消息队列外的系统/哈希/持久化实现 .

pub mod Infru;
pub mod applicationService;
pub mod domain;
