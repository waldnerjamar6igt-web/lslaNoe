use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;

use super::lockGuardModule::lockGuard;
use super::lockManagerModule::lockManager;
use super::lockRequestModule::lockKind;
use super::lockRequestModule::lockRequest;

/* 组件释意 :
    进程内 repo 门锁表。
    每个 repoId 对应一份状态，按兼容性分为三类：
      - online：活跃 backup 与 restore 总数（两者彼此可并行）；
      - removeVersions：活跃 removeVersion 总数（彼此可并行）；
      - removeRepo：是否正在删除 repo。
    兼容性：online 类与 removeVersion 类互斥；removeRepo 与所有持锁操作互斥。
    通过 Condvar 阻塞等待直到可取得。
*/

pub(super) type lockTable = Arc<(Mutex<HashMap<i64, repoLockState>>, Condvar)>;

#[derive(Default)]
pub(super) struct repoLockState {
    online: usize,
    removeVersions: usize,
    removeRepo: bool,
}

impl repoLockState {
    fn canAcquire(&self, kind: &lockKind) -> bool {
        match kind {
            lockKind::backUp | lockKind::restoreVersion(_) => {
                !self.removeRepo && self.removeVersions == 0
            }
            lockKind::removeVersion(_) => !self.removeRepo && self.online == 0,
            lockKind::removeRepo => {
                !self.removeRepo && self.online == 0 && self.removeVersions == 0
            }
        }
    }

    fn add(&mut self, kind: &lockKind) {
        match kind {
            lockKind::backUp | lockKind::restoreVersion(_) => self.online += 1,
            lockKind::removeVersion(_) => self.removeVersions += 1,
            lockKind::removeRepo => self.removeRepo = true,
        }
    }

    fn remove(&mut self, kind: &lockKind) {
        match kind {
            lockKind::backUp | lockKind::restoreVersion(_) => {
                self.online = self.online.saturating_sub(1);
            }
            lockKind::removeVersion(_) => {
                self.removeVersions = self.removeVersions.saturating_sub(1);
            }
            lockKind::removeRepo => self.removeRepo = false,
        }
    }

    fn isEmpty(&self) -> bool {
        self.online == 0 && self.removeVersions == 0 && !self.removeRepo
    }
}

fn tryGrant(map: &mut HashMap<i64, repoLockState>, request: lockRequest) -> bool {
    let entry = map.entry(request.repoId).or_default();
    if !entry.canAcquire(&request.kind) {
        return false;
    }
    entry.add(&request.kind);
    true
}

pub(super) fn releaseLock(table: &lockTable, request: lockRequest) {
    log::debug!(
        "门锁释放: repoId={}, kind={:?}",
        request.repoId,
        request.kind
    );
    let (mutex, condvar) = &**table;
    let mut map = match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(entry) = map.get_mut(&request.repoId) {
        entry.remove(&request.kind);
        if entry.isEmpty() {
            map.remove(&request.repoId);
        }
    }
    drop(map);
    condvar.notify_all();
}

#[derive(Clone)]
pub struct repoLockManager {
    table: lockTable,
}

impl repoLockManager {
    pub fn new() -> Self {
        Self {
            table: Arc::new((Mutex::new(HashMap::new()), Condvar::new())),
        }
    }

    fn acquireBlocking(&self, request: lockRequest) -> lockGuard {
        let (mutex, condvar) = &*self.table;
        let mut map = match mutex.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        loop {
            if tryGrant(&mut map, request) {
                drop(map);
                log::debug!(
                    "门锁取得: repoId={}, kind={:?}",
                    request.repoId,
                    request.kind
                );
                return lockGuard::new(self.table.clone(), request);
            }
            log::debug!(
                "门锁拥挤，等待释放: repoId={}, kind={:?}",
                request.repoId,
                request.kind
            );
            map = match condvar.wait(map) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    fn tryAcquireImmediate(&self, request: lockRequest) -> Option<lockGuard> {
        let (mutex, _) = &*self.table;
        let mut map = match mutex.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !tryGrant(&mut map, request) {
            drop(map);
            log::debug!(
                "门锁尝试未取得，让路: repoId={}, kind={:?}",
                request.repoId,
                request.kind
            );
            return None;
        }
        drop(map);
        log::debug!(
            "门锁尝试取得: repoId={}, kind={:?}",
            request.repoId,
            request.kind
        );
        Some(lockGuard::new(self.table.clone(), request))
    }
}

impl Default for repoLockManager {
    fn default() -> Self {
        Self::new()
    }
}

impl lockManager for repoLockManager {
    fn acquire(&self, request: lockRequest) -> lockGuard {
        self.acquireBlocking(request)
    }

    fn tryAcquire(&self, request: lockRequest) -> Option<lockGuard> {
        self.tryAcquireImmediate(request)
    }

    fn release(&self, guard: lockGuard) {
        guard.release();
    }
}
