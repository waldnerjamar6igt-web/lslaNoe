/* 压力测试专用线程安全支撑（基于 Infru::mapper 的 SQLite 持久化实现）：
   - stressTxGate：显式事务互斥门，保证共享 SQLite 连接同一时刻只有一个写事务；
   - stressControl：共享事件日志与可暂停点，用于确定性观察锁阻塞与并发交错；
   - stressMapper：commandMapper / queryMapper 包装器，在调用真实 sqliteMapper 前后记录事件并守门；
   - stressChunkManager：chunkManager 包装器，事件/暂停点落在真实 sqliteChunkManager 调用前后；
   - stressEnvironment：为每个线程组装独立 commandService，但共享同一 SQLite 库、事件控制与真实 repoLockManager。
   测试组件命名同样遵循 lowerCamelCase。
*/

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rusqlite::{params, Connection};

use lslaNoe::module::Core::applicationService::commandService::commandService;
use lslaNoe::module::Core::applicationService::lock::repoLockManager;
use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::mapper::commandMapper;
use lslaNoe::module::Core::domain::mapper::queryMapper;
use lslaNoe::module::Core::domain::repository::repo::repo;
use lslaNoe::module::Core::domain::repository::version::version;
use lslaNoe::error::error;
use lslaNoe::error::result;
use lslaNoe::module::Core::Infru::mapper::sqliteChunkManager;
use lslaNoe::module::Core::Infru::mapper::sqliteMapper;

fn lockGuard<t>(mutex: &Mutex<t>) -> MutexGuard<'_, t> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/* 显式事务门：同一时刻只允许一个写事务持有（与 SQLite 单连接写事务一致）。 */
pub struct stressTxGate {
    inner: (Mutex<bool>, Condvar),
}

impl stressTxGate {
    pub fn new() -> Self {
        Self {
            inner: (Mutex::new(false), Condvar::new()),
        }
    }

    pub fn acquire(&self) {
        let (mutex, condvar) = &self.inner;
        let mut active = lockGuard(mutex);
        while *active {
            active = match condvar.wait(active) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        *active = true;
    }

    pub fn release(&self) {
        let (mutex, condvar) = &self.inner;
        let mut active = lockGuard(mutex);
        *active = false;
        condvar.notify_all();
    }
}

#[derive(Default, Clone, Copy)]
struct pauseState {
    entered: bool,
    released: bool,
}

#[derive(Default)]
struct stressInner {
    events: Vec<String>,
    pauses: HashMap<String, pauseState>,
}

#[derive(Clone)]
pub struct stressControl {
    inner: Arc<(Mutex<stressInner>, Condvar)>,
}

impl Default for stressControl {
    fn default() -> Self {
        Self::new()
    }
}

impl stressControl {
    pub fn new() -> Self {
        Self {
            inner: Arc::new((Mutex::new(stressInner::default()), Condvar::new())),
        }
    }

    pub fn record(&self, event: impl Into<String>) {
        let mut inner = lockGuard(&self.inner.0);
        inner.events.push(event.into());
        self.inner.1.notify_all();
    }

    pub fn armPause(&self, point: &str) {
        let mut inner = lockGuard(&self.inner.0);
        inner
            .pauses
            .insert(point.to_string(), pauseState::default());
    }

    pub fn enter(&self, point: &str) {
        let (mutex, condvar) = &*self.inner;
        let mut inner = lockGuard(mutex);
        let shouldWait = match inner.pauses.get(point) {
            None => return,
            Some(existing) if existing.released => {
                inner.pauses.remove(point);
                return;
            }
            Some(existing) if existing.entered => return,
            Some(_) => true,
        };
        if !shouldWait {
            return;
        }
        inner.pauses.get_mut(point).unwrap().entered = true;
        condvar.notify_all();
        loop {
            let released = inner
                .pauses
                .get(point)
                .map(|entry| entry.released)
                .unwrap_or(true);
            if released {
                break;
            }
            inner = match condvar.wait(inner) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
        inner.pauses.remove(point);
        condvar.notify_all();
    }

    pub fn waitEntered(&self, point: &str) {
        let (mutex, condvar) = &*self.inner;
        let mut inner = lockGuard(mutex);
        loop {
            let entered = inner
                .pauses
                .get(point)
                .map(|entry| entry.entered)
                .unwrap_or(false);
            if entered {
                return;
            }
            inner = match condvar.wait(inner) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    pub fn waitEnteredWithin(&self, point: &str, timeout: Duration) -> bool {
        let (mutex, condvar) = &*self.inner;
        let deadline = Instant::now() + timeout;
        let mut inner = lockGuard(mutex);
        loop {
            let entered = inner
                .pauses
                .get(point)
                .map(|entry| entry.entered)
                .unwrap_or(false);
            if entered {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (guard, _) = match condvar.wait_timeout(inner, deadline - now) {
                Ok(result) => result,
                Err(poisoned) => poisoned.into_inner(),
            };
            inner = guard;
        }
    }

    pub fn releasePause(&self, point: &str) {
        let mut inner = lockGuard(&self.inner.0);
        if let Some(entry) = inner.pauses.get_mut(point) {
            entry.released = true;
        }
        self.inner.1.notify_all();
    }

    pub fn waitForEvent(&self, event: &str, count: usize) {
        let (mutex, condvar) = &*self.inner;
        let mut inner = lockGuard(mutex);
        loop {
            let current = inner.events.iter().filter(|e| e.as_str() == event).count();
            if current >= count {
                return;
            }
            inner = match condvar.wait(inner) {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    pub fn waitForEventWithin(&self, event: &str, count: usize, timeout: Duration) -> bool {
        let (mutex, condvar) = &*self.inner;
        let deadline = Instant::now() + timeout;
        let mut inner = lockGuard(mutex);
        loop {
            let current = inner.events.iter().filter(|e| e.as_str() == event).count();
            if current >= count {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (guard, _) = match condvar.wait_timeout(inner, deadline - now) {
                Ok(result) => result,
                Err(poisoned) => poisoned.into_inner(),
            };
            inner = guard;
        }
    }

    pub fn eventCount(&self, event: &str) -> usize {
        lockGuard(&self.inner.0)
            .events
            .iter()
            .filter(|e| e.as_str() == event)
            .count()
    }

    pub fn events(&self) -> Vec<String> {
        lockGuard(&self.inner.0).events.clone()
    }
}

/* chunk 文件仓库包装：事件记录与暂停点在委托真实 SQLite chunkManager 前后触发。 */
#[derive(Clone)]
pub struct stressChunkManager {
    inner: Arc<sqliteChunkManager>,
    control: stressControl,
}

impl stressChunkManager {
    pub fn new(inner: Arc<sqliteChunkManager>, control: stressControl) -> Self {
        lslaNoe::module::Core::Infru::system::logging::initialize();
        log::debug!("stressChunkManager 装配完成");
        Self { inner, control }
    }
}

impl chunkManager for stressChunkManager {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        log::debug!(
            "stressChunkManager 写 chunk: repoId={repoId}, chunkHash={chunkHash}, bytes={}",
            content.len()
        );
        self.inner.writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        let outcome = self.inner.readChunk(repoId, chunkHash);
        if outcome.is_err() {
            log::debug!(
                "stressChunkManager 读取 chunk 缺失: repoId={repoId}, chunkHash={chunkHash}"
            );
        }
        outcome
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        self.control.record("insertChunk");
        self.control.enter("insertChunk");
        self.inner.insertChunk(repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        self.control.record("saveForCleanHeadLessChunk");
        self.control.enter("saveForCleanHeadLessChunk");
        self.inner.saveForCleanHeadLessChunk(repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        self.control.record("removeRepoChunks");
        self.inner.removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        self.inner.listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        self.inner.bytesOfRepo(repoId)
    }
}

/* 元数据包装器：每次调用委托真实 sqliteMapper，同时写出压力测试观察的事件。 */
pub struct stressMapper {
    inner: sqliteMapper,
    gate: Arc<stressTxGate>,
    control: stressControl,
    active: bool,
}

impl stressMapper {
    pub fn new(inner: sqliteMapper, gate: Arc<stressTxGate>, control: stressControl) -> Self {
        Self {
            inner,
            gate,
            control,
            active: false,
        }
    }

    fn log(&self, event: impl Into<String>) {
        self.control.record(event);
    }
}

impl commandMapper for stressMapper {
    fn generateRepo(&mut self) -> result<repo> {
        self.log("generateRepo");
        self.inner.generateRepo()
    }

    fn getRepoForCleanChunk(&mut self, repoId: i64) -> result<repo> {
        self.log(format!("getRepoForCleanChunk:{repoId}"));
        self.inner.getRepoForCleanChunk(repoId)
    }

    fn save(&mut self, repo: &repo) -> result<()> {
        self.log("save");
        self.inner.save(repo)
    }

    fn generateVersion(&mut self, repoId: i64) -> result<version> {
        self.log("generateVersion");
        self.inner.generateVersion(repoId)
    }

    fn getVersionForRestore(&mut self, versionId: i64) -> result<version> {
        self.log("getVersionForRestore");
        self.control.enter("getVersionForRestore");
        self.inner.getVersionForRestore(versionId)
    }

    fn finishGenerateVersion(&mut self, version: &version) -> result<()> {
        self.log("saveVersion");
        self.inner.finishGenerateVersion(version)
    }

    fn removeVersion(&mut self, versionId: i64) -> result<i64> {
        self.log(format!("removeVersion:{versionId}"));
        self.inner.removeVersion(versionId)
    }

    fn removeRepo(&mut self, repoId: i64) -> result<()> {
        self.log(format!("removeRepo:{repoId}"));
        self.inner.removeRepo(repoId)
    }

    fn saveForCleanHeadLessChunk(&mut self, repo: &mut repo) -> result<()> {
        self.log(format!("saveForClean:{}", repo.getRepoId()));
        self.inner.saveForCleanHeadLessChunk(repo)
    }

    fn beginTransaction(&mut self) -> result<()> {
        if self.active {
            return Err(error::illegalStateOf("事务已开启，禁止嵌套事务"));
        }
        self.log("beginTransaction");
        self.gate.acquire();
        match self.inner.beginTransaction() {
            Ok(()) => {
                self.active = true;
                Ok(())
            }
            Err(err) => {
                self.gate.release();
                Err(err)
            }
        }
    }

    fn commitTransaction(&mut self) -> result<()> {
        if !self.active {
            return Err(error::illegalStateOf("没有可提交的事务"));
        }
        let outcome = self.inner.commitTransaction();
        if outcome.is_ok() {
            self.active = false;
            self.log("commitTransaction");
        }
        self.gate.release();
        outcome
    }

    fn rollbackTransaction(&mut self) -> result<()> {
        if !self.active {
            return Err(error::illegalStateOf("没有可回滚的事务"));
        }
        let outcome = self.inner.rollbackTransaction();
        self.active = false;
        self.log("rollbackTransaction");
        self.gate.release();
        outcome
    }

    fn getRepoForMaintainPath(&mut self, repoId: i64) -> result<repo> {
        self.log("getRepoForMaintainPath");
        self.inner.getRepoForMaintainPath(repoId)
    }

    fn getRepoForMaintainPathStatus(&mut self, repoId: i64) -> result<repo> {
        self.log("getRepoForMaintainPathStatus");
        self.inner.getRepoForMaintainPathStatus(repoId)
    }

    fn saveForMaintPthSts(&mut self, repo: &repo) -> result<()> {
        self.log(format!("saveForMaintPthSts:{}", repo.getRepoId()));
        self.inner.saveForMaintPthSts(repo)
    }
}

impl queryMapper for stressMapper {
    fn listRepos(&self) -> result<Vec<repo>> {
        self.inner.listRepos()
    }

    fn getRepo(&self, repoId: i64) -> result<Option<repo>> {
        self.inner.getRepo(repoId)
    }

    fn listVersionIds(&self, repoId: i64) -> result<Vec<i64>> {
        self.inner.listVersionIds(repoId)
    }

    fn getVersionIdentity(&self, versionId: i64) -> result<Option<version>> {
        self.inner.getVersionIdentity(versionId)
    }

    fn getVersionMetaInfo(&self, versionId: i64) -> result<Option<version>> {
        self.inner.getVersionMetaInfo(versionId)
    }

    fn requireFromSameRepo(&self, versionId1: i64, versionId2: i64) -> result<()> {
        self.inner.requireFromSameRepo(versionId1, versionId2)
    }

    fn getVersionVoForDiff(
        &self,
        versionId: i64,
    ) -> result<lslaNoe::module::Core::applicationService::queryService::versionVO> {
        self.inner.getVersionVoForDiff(versionId)
    }

    fn getAutoBackup(
        &self,
        repoId: i64,
    ) -> result<Option<lslaNoe::module::Core::domain::mapper::autoBackupView>> {
        self.inner.getAutoBackup(repoId)
    }

    fn getRepoIdForVersion(&self, versionId: i64) -> result<i64> {
        self.log("getRepoIdForVersion");
        self.inner.getRepoIdForVersion(versionId)
    }
}

#[derive(Clone)]
pub struct stressEnvironment {
    mapper: sqliteMapper,
    gate: Arc<stressTxGate>,
    tempChunkRoot: PathBuf,
    pub control: stressControl,
    pub chunks: stressChunkManager,
    pub lock: repoLockManager,
}

impl stressEnvironment {
    pub fn new() -> Self {
        lslaNoe::module::Core::Infru::system::logging::initialize();
        log::debug!("stressEnvironment 初始化");
        let (mapper, innerChunks) = super::testSupport::newSqlitePair("stress");
        let control = stressControl::new();
        let gate = Arc::new(stressTxGate::new());
        let chunks = stressChunkManager::new(innerChunks, control.clone());
        let lock = repoLockManager::new();
        let tempChunkRoot = super::testSupport::tempDir("stress-chunks");
        Self {
            mapper,
            gate,
            tempChunkRoot,
            control,
            chunks,
            lock,
        }
    }

    pub fn mapper(&self) -> stressMapper {
        stressMapper::new(self.mapper.clone(), self.gate.clone(), self.control.clone())
    }

    pub fn newLayer(
        &self,
    ) -> commandService<stressMapper, stressMapper, stressChunkManager, repoLockManager> {
        commandService::new(
            self.mapper(),
            self.mapper(),
            self.chunks.clone(),
            self.lock.clone(),
            self.tempChunkRoot.clone(),
        )
    }

    pub fn newLayerWithChunks<c: chunkManager>(
        &self,
        chunks: c,
    ) -> commandService<stressMapper, stressMapper, c, repoLockManager> {
        commandService::new(
            self.mapper(),
            self.mapper(),
            chunks,
            self.lock.clone(),
            self.tempChunkRoot.clone(),
        )
    }

    fn withReadConnection<r>(&self, f: impl FnOnce(&Connection) -> r) -> r {
        let conn = Connection::open(self.mapper.store().path()).expect("打开压力测试只读连接失败");
        let _ = conn.busy_timeout(Duration::from_secs(5));
        f(&conn)
    }

    pub fn repoExists(&self, repoId: i64) -> bool {
        self.withReadConnection(|conn| {
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM repos WHERE repo_id = ?1)",
                params![repoId],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0)
                != 0
        })
    }

    pub fn repoVersionIds(&self, repoId: i64) -> Option<Vec<i64>> {
        self.withReadConnection(|conn| {
            let exists: i64 = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM repos WHERE repo_id = ?1)",
                    params![repoId],
                    |row| row.get(0),
                )
                .unwrap();
            if exists == 0 {
                return None;
            }
            let mut stmt = conn
                .prepare(
                    "SELECT version_id FROM repo_version_refs WHERE repo_id = ?1 ORDER BY position ASC, version_id ASC",
                )
                .unwrap();
            let rows = stmt
                .query_map(params![repoId], |row| row.get::<_, i64>(0))
                .unwrap();
            Some(rows.map(|row| row.unwrap()).collect())
        })
    }

    pub fn versionIds(&self) -> HashSet<i64> {
        self.withReadConnection(|conn| {
            let mut stmt = conn.prepare("SELECT version_id FROM versions").unwrap();
            let rows = stmt.query_map([], |row| row.get::<_, i64>(0)).unwrap();
            rows.map(|row| row.unwrap()).collect()
        })
    }

    pub fn table1Keys(&self) -> HashSet<i64> {
        self.withReadConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT DISTINCT version_id FROM version_chunk_refs")
                .unwrap();
            let rows = stmt.query_map([], |row| row.get::<_, i64>(0)).unwrap();
            rows.map(|row| row.unwrap()).collect()
        })
    }

    pub fn table2OwnerHashes(&self, repoId: i64) -> HashSet<String> {
        self.withReadConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT chunk_hash FROM chunk_identities WHERE repo_id = ?1")
                .unwrap();
            let rows = stmt
                .query_map(params![repoId], |row| row.get::<_, String>(0))
                .unwrap();
            rows.map(|row| row.unwrap()).collect()
        })
    }

    pub fn chunkHashes(&self, repoId: i64) -> HashSet<String> {
        self.withReadConnection(|conn| {
            let mut stmt = conn
                .prepare("SELECT chunk_hash FROM chunks WHERE repo_id = ?1")
                .unwrap();
            let rows = stmt
                .query_map(params![repoId], |row| row.get::<_, String>(0))
                .unwrap();
            rows.map(|row| row.unwrap()).collect()
        })
    }

    pub fn unionTable1Hashes(&self, versionIds: &[i64]) -> HashSet<String> {
        self.withReadConnection(|conn| {
            let mut out = HashSet::new();
            let mut stmt = conn
                .prepare("SELECT chunk_hash FROM version_chunk_refs WHERE version_id = ?1")
                .unwrap();
            for versionId in versionIds {
                let rows = stmt
                    .query_map(params![versionId], |row| row.get::<_, String>(0))
                    .unwrap();
                for row in rows {
                    out.insert(row.unwrap());
                }
            }
            out
        })
    }

    pub fn filePathsOfVersion(&self, versionId: i64) -> Vec<PathBuf> {
        self.withReadConnection(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT relative_path FROM version_files WHERE version_id = ?1 ORDER BY file_index ASC",
                )
                .unwrap();
            let rows = stmt
                .query_map(params![versionId], |row| row.get::<_, String>(0))
                .unwrap();
            rows.map(|row| PathBuf::from(row.unwrap())).collect()
        })
    }
}
