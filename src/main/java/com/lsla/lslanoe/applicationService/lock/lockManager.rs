// 组件释意 :
//    **门锁机制的端口** .
//    取锁与还锁的纪律归 CommandService ; 本接口只描述锁能力 .
//    锁以 repoId 为容器，但兼容性按操作类型判定：
//      多个备份可并行；多个删版本可并行；
//      备份与任意删版本 / 删仓库冲突；
//      还原与同 repo 任意删版本 / 删除所属仓库冲突，但还原与备份可并行；
//      删除仓库与一切持锁操作冲突。
//    取锁失败等待（acquire）或立刻让路（tryAcquire）的语义，由实现承载。
//    本接口不判重入，也不做事务；事务边界仍归 CommandService。

use std::sync::Arc;

use super::lockGuardModule::lockGuard;
use super::lockRequestModule::lockRequest;

pub trait lockManager: Send + Sync {
    /* 职责 : 取得锁；若与同 repo 上正在进行的操作冲突则等待。 */
    fn acquire(&self, request: lockRequest) -> lockGuard;

    /* 职责 : 尝试取得锁；冲突时立刻返回 None，不排队。 */
    fn tryAcquire(&self, request: lockRequest) -> Option<lockGuard>;

    /* 职责 : 显式释放一次取到并仍持有的锁。 */
    fn release(&self, guard: lockGuard);
}

impl<t: lockManager + ?Sized> lockManager for Arc<t> {
    fn acquire(&self, request: lockRequest) -> lockGuard {
        (**self).acquire(request)
    }

    fn tryAcquire(&self, request: lockRequest) -> Option<lockGuard> {
        (**self).tryAcquire(request)
    }

    fn release(&self, guard: lockGuard) {
        (**self).release(guard)
    }
}

impl<t: lockManager + ?Sized> lockManager for &t {
    fn acquire(&self, request: lockRequest) -> lockGuard {
        (**self).acquire(request)
    }

    fn tryAcquire(&self, request: lockRequest) -> Option<lockGuard> {
        (**self).tryAcquire(request)
    }

    fn release(&self, guard: lockGuard) {
        (**self).release(guard)
    }
}
