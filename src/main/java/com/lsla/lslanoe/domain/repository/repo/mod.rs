// 包释意 :
//    **Repo 及其附属类型** .
//    一 , **Repo** —— 一个被备份的目标在内存中的投影 ( 身份 / 目标 / 名下版本 id / pathStatus ) ;
//    二 , **RepoFactory** —— 装配门 : 造 Repo 的唯一入口 ( 构造器包级私有 ) ;
//    三 , **PathStatus / PathStatusChange** —— 路径可达状态与它的变化方向 ;
//    四 , **BackupPathUnreachableException** —— 目标不可达时的运行时异常 .
//
//    **为什么装配门在这里 , 而不在 domain.mapper** :
//    Repo 的构造器是**包级私有**的 —— 只有同包的代码能 `new` 它 .
//    包结构重排后 mapper 住另一个包 , 于是接口上的静态工厂再也调不到构造器 ;
//    若为此把构造器改成 public , "实例只由 mapper 产出"就只剩一句注释 .
//    故把装配动作留在 Repo 自己的包里 : 门跟着对象走 , 构造器继续藏着 .
//    原话 : "repo和version都必须通过mapper组件来实例化" ——
//    RepoFactory 就是 mapper 组件里负责装配的那一部分 .

#[path = "backupPathUnreachableException.rs"]
mod backupPathUnreachableExceptionModule;
pub use backupPathUnreachableExceptionModule::backupPathUnreachableException;
#[path = "pathStatus.rs"]
mod pathStatusModule;
pub use pathStatusModule::pathStatus;
#[path = "pathStatusChange.rs"]
mod pathStatusChangeModule;
pub use pathStatusChangeModule::pathStatusChange;
#[path = "repo.rs"]
mod repoModule;
pub use repoModule::repo;
pub use repoModule::repoType;
#[path = "repoFactory.rs"]
mod repoFactoryModule;
pub use repoFactoryModule::repoFactory;
