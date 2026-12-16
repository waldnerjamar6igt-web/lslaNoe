// 包释意 :
//    **门锁机制** .
//    锁请求、锁端口、进程内锁表与守卫对象全部收在本包内 .
//    只有 CommandService 可以显式取锁与还锁 ; 其它组件不直接接触锁 .
//
// 锁模型 :
//    锁的容器粒度仍是 repoId , 但同一 repo 上不是一刀切的独占 :
//    一 , 多个 backUp 可以并发 ;
//    二 , 多个 removeVersion 可以并发 ( 含相同版本 ) ;
//    三 , backUp 与任意 removeVersion / removeRepo 互斥 ;
//    四 , restoreVersion 与同 repo 任意 removeVersion 、removeRepo 互斥 ,
//         但 restoreVersion 与 backUp 可并行 ;
//    五 , removeRepo 与同一 repo 上所有持锁操作互斥 ;
//    六 , maintainRepoPathStatus 天生并发安全 , 不经过本包 .
//    实现上把 backUp 与 restoreVersion 归为共享的在线操作类 , removeVersion 为可并行的删版本类 ,
//    两类互斥 ; removeRepo 独占 .
//
// 事务与锁的顺序 :
//    取锁 → 开事务 → 编排 → 提交/回滚 → 显式还锁 ;
//    执行异常时由 lockGuard 的 Drop 兜底还锁 .

#[path = "lockRequest.rs"]
mod lockRequestModule;
pub use lockRequestModule::lockKind;
pub use lockRequestModule::lockRequest;

#[path = "lockGuard.rs"]
mod lockGuardModule;
pub use lockGuardModule::lockGuard;

#[path = "lockManager.rs"]
mod lockManagerModule;
pub use lockManagerModule::lockManager;

#[path = "repoLockManager.rs"]
mod repoLockManagerModule;
pub use repoLockManagerModule::repoLockManager;
