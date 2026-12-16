// 包释意 :
//    **Version 及其装配门** .
//    一 , **Version** —— 某个版本的全貌 : 身份 , 备份目标 , 文件夹结构 , 全部文件 ,
//        以及备份时装载进来的 chunk 侧数据 ( 引用台账与历史身份识别表 ) ;
//    二 , **VersionFactory** —— 造 Version 的唯一入口 ( 构造器包级私有 ) .
//
//    **它不持有任何 mapper** :
//    落库归编排方 ( CommandService ) 调 mapper 上对应的接口 ——
//    业务对象只改内存 , 不认识持久化通道 .
//    这个包因此**不依赖 domain.mapper** : 依赖方向是 mapper → repository , 单向 .

#[path = "version.rs"]
mod versionModule;
pub use versionModule::loadScope;
pub use versionModule::version;
#[path = "versionFactory.rs"]
mod versionFactoryModule;
pub use versionFactoryModule::versionFactory;
