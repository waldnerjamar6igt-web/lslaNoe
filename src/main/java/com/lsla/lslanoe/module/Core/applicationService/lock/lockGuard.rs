use super::lockRequestModule::lockRequest;
use super::repoLockManagerModule::lockTable;
use super::repoLockManagerModule::releaseLock;

/* 组件释意 :
    一次取锁的守卫对象。
    - CommandService 在正常路径显式调用 lockManager.release(guard)；
    - 若执行过程中发生异常 / panic，守卫的 Drop 会兜底释放锁；
    - 显式释放后守卫标记为已释放，Drop 不重复释放。
*/
pub struct lockGuard {
    table: lockTable,
    request: lockRequest,
    released: bool,
}

impl lockGuard {
    pub(super) fn new(table: lockTable, request: lockRequest) -> Self {
        Self {
            table,
            request,
            released: false,
        }
    }

    /* 职责 : 显式释放锁并消耗守卫。 */
    pub fn release(mut self) {
        self.releaseOnce();
    }

    fn releaseOnce(&mut self) {
        if !self.released {
            self.released = true;
            releaseLock(&self.table, self.request);
        }
    }
}

impl Drop for lockGuard {
    fn drop(&mut self) {
        self.releaseOnce();
    }
}
