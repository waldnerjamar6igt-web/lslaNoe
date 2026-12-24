// 应用服务层：按用例进行编排，不写业务条件分支。
// 依赖命令端口（commandMapper）、只读端口（queryMapper，仅用于取锁前解析 versionId -> repoId）、
// chunk 端口（chunkManager）与门锁端口（lockManager，from applicationService::lock）。
// 用例编排遵循“取数据 → 领域对象判断/处理 → 端口落库或操作”：
//   - generateRepo：在事务内 generateRepo -> repo.init -> mapper.save；天生并发安全，不取锁。
//   - backUpRepo：取 repo 门锁（同 repo 多个备份可并行，但与删版本/删仓库互斥）；
//     事务内 getRepoForMaintainPath + Repo.requirePathStatusNormal；
//     generateVersion（装载 chunkHashsOfRepo 与 identityVerification）
//     -> Version.initBackUp(&tempChunkRoot)（在调用方注入的临时 chunk 根目录下创建 <versionId>，多线程逐文件切分、
//     暂存新 chunk、投票定身份）-> 并行执行 mapper.finishGenerateVersion
//     与 chunkManager.insertChunk；随后清理临时目录；提交/回滚后显式还锁。
//   - restoreVersionTo：queryMapper.getRepoIdForVersion 取锁键 -> 取还原门锁
//     （阻断同 repo 任意 removeVersion 及其 repo 被 removeRepo；与 backUpRepo 可并行）
//     -> mapper.getVersionForRestore -> Version.restoreTo(..., &chunkManager) -> 显式还锁。
//   - removeVersion：queryMapper.getRepoIdForVersion 取锁键 -> 取删版本门锁
//     （同 repo 多个删版本可并行，但与备份/还原/删仓库互斥）；
//     同一事务内 mapper.removeVersion 删除版本元数据与表1并返回 repoId ->
//     mapper.getRepoForCleanChunk 装载 chunkHashsOfRepo 与 chunkHashOfRepoHistory ->
//     Repo.cleanHeadlessChunk 集合差得到 chunksWaitingDlt ->
//     mapper.saveForCleanHeadLessChunk 清表2命中行 ->
//     chunkManager.saveForCleanHeadLessChunk 删除 SQLite 中的无头 chunk 内容；
//     事务结束显式还锁。
//   - removeRepo：取删仓库门锁（与同 repo 上所有持锁操作互斥）；事务内
//     mapper.removeRepo 删库内数据 -> chunkManager.removeRepoChunks 删 SQLite 中的 chunk 内容。
//   - maintainRepoPathStatus：天生并发安全，不取锁；getRepoForMaintainPathStatus ->
//     Repo.maintPathStatus -> mapper.saveForMaintPthSts。
// 事务边界由 commandService 用例函数显式编排：入口 beginTransaction，成功出口 commitTransaction，
// 失败出口 rollbackTransaction；Mapper 与 ChunkManager 共享同一 SQLite 事务。
// 锁由 commandService 用例函数显式 acquire / release；执行异常时由 lockGuard 的 Drop 兜底释放。
// 临时 chunk 根目录由装配层按 XDG / FHS 解析后注入；temp/<versionId> 暂存文件目前不纳入事务。

use std::path::{Path, PathBuf};

use crate::error::result;
use crate::module::Core::applicationService::lock::lockManager;
use crate::module::Core::applicationService::lock::lockRequest;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::repo::pathStatusChange;
use crate::module::Core::Infru::system::logging;

/* 组件释意 :
    **写用例编排（commandService 模块）**。
    公开用例以自由函数提供，依赖通过 commandPorts 显式传入；
    它只做三件事，且只做这三件：
        一，**取锁与还锁**（仅本模块显式调用门锁）；
        二，**编排动作序列**；
        三，**调用数据库抽象层**（CommandMapper、QueryMapper 的取锁键只读查询、ChunkManager）。
    它不判定业务，不读写数据，不决定自己何时被调用。

    本模块当前提供六个用例函数：生成 repo / 备份 / 还原 / 删版本（同事务清理无头 chunk）/
    删 repo / 维护路径状态。
    门锁已接入：generateRepo 与 maintainRepoPathStatus 天生并发安全不取锁；
    backUpRepo / restoreVersionTo / removeVersion / removeRepo 在各自事务或读取流程前显式取锁。
    锁与事务的通用编排收口在私有原语 repoIdOfVersion / runTransaction / runLocked /
    runLockedTransaction，公开用例只保留业务编排与结果日志。
*/
pub struct commandPorts<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager> {
    /* 持久化抽象层：repo 行与 version 行的读写，以及事务边界。 */
    pub mapper: m,

    /* 只读端口：仅用于 versionId -> repoId 的取锁键查询。 */
    pub queryMapper: q,

    /* chunk 内容本身的读写端口：写一块，读一块。 */
    pub chunkManager: c,

    /* 门锁端口：按 repo 容器与操作类型管理兼容性锁。 */
    pub lockManager: l,

    /* 暂存 chunk 的根目录（由装配层按 XDG / FHS 路径注入）；每次备份在其下创建 <versionId>。 */
    pub tempChunkRoot: PathBuf,
}

impl<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager> commandPorts<m, q, c, l> {
    /* 职责实现 :
        装配一个操作层，指定它的四个协作者。
        装配不做任何 IO：构造器只记下引用。
    */
    pub fn new(
        mapper: m,
        queryMapper: q,
        chunkManager: c,
        lockManager: l,
        tempChunkRoot: PathBuf,
    ) -> Self {
        crate::module::Core::Infru::system::logging::initialize();
        log::debug!(
            "commandPorts 装配完成: tempChunkRoot={}",
            logging::safeFieldText(&tempChunkRoot.display().to_string())
        );
        Self {
            mapper,
            queryMapper,
            chunkManager,
            lockManager,
            tempChunkRoot,
        }
    }
}

/* 职责实现 :
    **用例一：创建一个 repo** —— 分配身份，认下备份目标，落行。
    天生并发安全，不取门锁；事务入口显式开启事务；成功后提交，任一步失败则回滚。
*/
pub fn generateRepo<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    targetPath: &Path,
) -> result<i64> {
    let target = targetPath.to_path_buf();
    logging::withUseCase(
        "generateRepo",
        &format!(
            "targetPath={}",
            logging::safeFieldText(&target.display().to_string())
        ),
        || {
            runTransaction(ports, "generateRepo", |ports| {
                generateRepoBody(ports, &target)
            })
        },
    )
}

fn generateRepoBody<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    targetPath: &Path,
) -> result<i64> {
    let mut repo = logging::withFlow("mapper.generateRepo", "", || ports.mapper.generateRepo())?;
    logging::withFlow(
        "repo.init",
        &format!(
            "repoId={}, targetPath={}",
            repo.getRepoId(),
            logging::safeFieldText(&targetPath.display().to_string())
        ),
        || repo.init(targetPath),
    )?;
    logging::withFlow(
        "mapper.save",
        &format!("repoId={}", repo.getRepoId()),
        || ports.mapper.save(&repo),
    )?;
    Ok(repo.getRepoId())
}

/* 职责实现 :
    **用例二：为一个 repo 备份出一个新版本**（含文件历史身份识别）。
    入口显式取备份门锁（同 repo 多备份可并行；与删版本/删仓库互斥），
    再显式开启事务；校验、建版本、填内容与并行落库均在事务内完成；
    全部成功后提交，任一步失败则回滚；随后显式还锁（异常由守卫兜底）。
    （tempChunkRoot/<versionId> 暂存文件不纳入事务）。
*/
pub fn backUpRepo<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    repoId: i64,
) -> result<i64> {
    logging::withUseCase("backUpRepo", &format!("repoId={repoId}"), || {
        runLockedTransaction(
            ports,
            "backUpRepo",
            lockRequest::forBackUp(repoId),
            |ports| backUpRepoBody(ports, repoId),
        )
    })
}

struct tempChunkCleanupGuard {
    path: PathBuf,
    armed: bool,
}

impl tempChunkCleanupGuard {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for tempChunkCleanupGuard {
    fn drop(&mut self) {
        if self.armed && self.path.exists() {
            if let Err(e) = std::fs::remove_dir_all(&self.path) {
                log::warn!(
                    "临时 chunk 目录清理失败: path={}, reason={}",
                    logging::safeFieldText(&self.path.display().to_string()),
                    logging::safeFieldText(&e.to_string())
                );
            }
        }
    }
}

fn backUpRepoBody<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    repoId: i64,
) -> result<i64> {
    /* 一，前置校验：这个仓库存在吗，它备份的是哪棵树。
    判定归 Repo 自己，本层不写条件分支。 */
    let repo = logging::withFlow("loadRepo", &format!("repoId={repoId}"), || {
        ports.mapper.getRepoForMaintainPath(repoId)
    })?;
    logging::withFlow("validatePath", &format!("repoId={repoId}"), || {
        repo.requirePathStatusNormal()
    })?;

    /* 二，建版本：落行，交实例，并声明式装载 repo chunkHash 集合 + 历史身份识别表。 */
    let mut version = logging::withFlow("generateVersion", &format!("repoId={repoId}"), || {
        ports.mapper.generateVersion(repoId)
    })?;
    let versionId = version.getVersionId();
    let tempChunkFolderPath = crate::module::Core::Infru::system::pathUtil::tempChunkFolderPath(
        &ports.tempChunkRoot,
        versionId,
    );
    let mut tempGuard = tempChunkCleanupGuard {
        path: tempChunkFolderPath.clone(),
        armed: true,
    };

    /* 三，填内容：扫描，逐文件切分，未入库的 chunk 丢入 tempChunkRoot/versionId，投票定身份。 */
    logging::withFlow(
        "version.initBackUp",
        &format!("versionId={versionId}"),
        || version.initBackUp(&ports.tempChunkRoot),
    )?;

    /* 四，并行落库：mapper 写元信息 + 表1 + 表2；
    chunkManager 将临时目录中的新 chunk 写入 SQLite，二者共享当前事务。 */
    let parallelResult = logging::withFlow(
        "parallelPersist",
        &format!("repoId={repoId}, versionId={versionId}"),
        || -> result<()> {
            let mapper = &mut ports.mapper;
            let chunkManager = &ports.chunkManager;
            let insertContext = logging::captureContext();
            let tempChunkFolderRef = tempChunkFolderPath.as_path();
            std::thread::scope(|scope| -> result<()> {
                let insertHandle = std::thread::Builder::new()
                    .name("chunkInsert".to_string())
                    .spawn_scoped(scope, move || {
                        logging::withCapturedContext(insertContext, || {
                            logging::withFlow(
                                "chunkManager.insertChunk",
                                &format!("repoId={repoId}"),
                                || chunkManager.insertChunk(repoId, tempChunkFolderRef),
                            )
                        })
                    })
                    .map_err(|ioErr| {
                        crate::error::error::from(ioErr).withCode(crate::error::errorCode::internal)
                    })?;
                let finish = logging::withFlow(
                    "mapper.finishGenerateVersion",
                    &format!("repoId={repoId}, versionId={versionId}"),
                    || mapper.finishGenerateVersion(&version),
                );
                let insert = match insertHandle.join() {
                    Ok(r) => r,
                    Err(payload) => {
                        let raw = payload
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
                            .unwrap_or_else(|| "unknown panic".to_string());
                        let reason = logging::safeFieldText(&raw);
                        log::warn!("chunkInsert 线程异常: worker=chunkInsert, reason={reason}");
                        Err(crate::error::error::otherOf(format!(
                            "内部 chunk 写入线程异常: {reason}"
                        )))
                    }
                };
                match (finish, insert) {
                    (Err(primary), Err(extra)) => {
                        log::warn!(
                            "并行落库同时失败: reason={}",
                            logging::safeFieldText(&extra.to_string())
                        );
                        Err(primary)
                    }
                    (Err(primary), Ok(())) => Err(primary),
                    (Ok(()), Err(extra)) => Err(extra),
                    (Ok(()), Ok(())) => Ok(()),
                }
            })
        },
    );
    logging::withFlow(
        "cleanupTemp",
        &format!("versionId={versionId}"),
        || -> result<()> {
            tempGuard.disarm();
            match std::fs::remove_dir_all(&tempChunkFolderPath) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    log::warn!(
                        "临时 chunk 目录清理失败: path={}, reason={}",
                        logging::safeFieldText(&tempChunkFolderPath.display().to_string()),
                        logging::safeFieldText(&e.to_string())
                    );
                }
            }
            Ok(())
        },
    )?;
    parallelResult?;

    Ok(versionId)
}

/* 职责实现 :
    **用例三：把一个版本还原到指定位置**。
    两步，全程不写数据库：先取该版本所属 repoId 并取还原门锁，
    阻止同 repo 任意版本被删及该 repo 被删（允许同 repo 备份并行）；
    再取版本、还原本体；随后显式还锁。
*/
pub fn restoreVersionTo<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    versionId: i64,
    targetPath: &Path,
) -> result<()> {
    logging::withUseCase(
        "restoreVersionTo",
        &format!(
            "versionId={versionId}, targetPath={}",
            logging::safeFieldText(&targetPath.display().to_string())
        ),
        || {
            let repoId =
                logging::withFlow("resolveRepoId", &format!("versionId={versionId}"), || {
                    repoIdOfVersion(ports, "restoreVersionTo", versionId)
                })?;
            runLocked(
                ports,
                "restoreVersionTo",
                lockRequest::forRestoreVersion(repoId, versionId),
                |ports| -> result<()> {
                    let version = logging::withFlow(
                        "loadVersion",
                        &format!("versionId={versionId}"),
                        || ports.mapper.getVersionForRestore(versionId),
                    )?;
                    logging::withFlow(
                        "version.restoreTo",
                        &format!(
                            "versionId={versionId}, targetPath={}",
                            logging::safeFieldText(&targetPath.display().to_string())
                        ),
                        || version.restoreTo(targetPath, &ports.chunkManager),
                    )
                },
            )
        },
    )
}

/* 职责实现 :
    **用例四：删除一个版本，并在同一事务中清理该仓库的无头 chunk**。
    入口先经只读端口取得 repoId 并取删版本门锁；再显式开启事务；
    删版本行、表1 中属于它的行、file 记录、folderStructure 记录，
    随后装载该 repo 的当前/历史 chunkHash 集合，由 Repo 算出 chunksWaitingDlt，
    再清表2 命中行并删除 SQLite 中对应的 chunk 内容；全部成功后提交、任一步失败回滚；
    最后显式还锁。
*/
pub fn removeVersion<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    versionId: i64,
) -> result<()> {
    logging::withUseCase("removeVersion", &format!("versionId={versionId}"), || {
        let repoId = logging::withFlow("resolveRepoId", &format!("versionId={versionId}"), || {
            repoIdOfVersion(ports, "removeVersion", versionId)
        })?;
        runLockedTransaction(
            ports,
            "removeVersion",
            lockRequest::forRemoveVersion(repoId, versionId),
            |ports| removeVersionBody(ports, versionId),
        )
    })
}

fn removeVersionBody<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    versionId: i64,
) -> result<()> {
    let repoId = logging::withFlow(
        "mapper.removeVersion",
        &format!("versionId={versionId}"),
        || ports.mapper.removeVersion(versionId),
    )?;
    let mut repo = logging::withFlow("loadRepoForCleanChunk", &format!("repoId={repoId}"), || {
        ports.mapper.getRepoForCleanChunk(repoId)
    })?;
    logging::withFlow(
        "repo.cleanHeadlessChunk",
        &format!("repoId={repoId}"),
        || repo.cleanHeadlessChunk(),
    )?;
    logging::withFlow(
        "mapper.saveForCleanHeadlessChunk",
        &format!("repoId={repoId}"),
        || ports.mapper.saveForCleanHeadLessChunk(&mut repo),
    )?;
    logging::withFlow(
        "chunkManager.saveForCleanHeadlessChunk",
        &format!("repoId={repoId}"),
        || ports.chunkManager.saveForCleanHeadLessChunk(&repo),
    )?;
    Ok(())
}

/* 职责实现 :
    **用例五：删除一个 repo 及其全部数据**。
    入口显式取删仓库门锁（与同 repo 所有持锁操作互斥），再开启事务；
    Mapper 删库内元数据与引用，ChunkManager 删除 SQLite 中
    该仓库全部 chunk 内容；两步同属一个事务，成功提交、失败回滚；最后显式还锁。
*/
pub fn removeRepo<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    repoId: i64,
) -> result<()> {
    logging::withUseCase("removeRepo", &format!("repoId={repoId}"), || {
        runLockedTransaction(
            ports,
            "removeRepo",
            lockRequest::forRemoveRepo(repoId),
            |ports| removeRepoBody(ports, repoId),
        )
    })
}

fn removeRepoBody<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    repoId: i64,
) -> result<()> {
    logging::withFlow("mapper.removeRepo", &format!("repoId={repoId}"), || {
        ports.mapper.removeRepo(repoId)
    })?;
    logging::withFlow(
        "chunkManager.removeRepoChunks",
        &format!("repoId={repoId}"),
        || ports.chunkManager.removeRepoChunks(repoId),
    )?;
    Ok(())
}

/* 职责实现 :
    **用例七：维护某个 repo 记录的路径可达状态**。
    天生并发安全，不取门锁；入口显式开启事务；装载 → 探测并写自身 → 落库那一列；
    成功提交、失败回滚。
*/
pub fn maintainRepoPathStatus<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    repoId: i64,
) -> result<pathStatusChange> {
    logging::withUseCase(
        "maintainRepoPathStatus",
        &format!("repoId={repoId}"),
        || {
            runTransaction(ports, "maintainRepoPathStatus", |ports| {
                maintainRepoPathStatusBody(ports, repoId)
            })
        },
    )
}

fn maintainRepoPathStatusBody<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    repoId: i64,
) -> result<pathStatusChange> {
    let mut repo = logging::withFlow("loadRepo", &format!("repoId={repoId}"), || {
        ports.mapper.getRepoForMaintainPathStatus(repoId)
    })?;
    let change = logging::withFlow("repo.maintPathStatus", &format!("repoId={repoId}"), || {
        repo.maintPathStatus()
    })?;
    logging::withFlow(
        "mapper.saveForMaintPthSts",
        &format!("repoId={repoId}"),
        || ports.mapper.saveForMaintPthSts(&repo),
    )?;
    log::info!("路径状态: repoId={repoId}, change={change:?}");
    Ok(change)
}

/* 职责实现 :
    将 versionId 解析为所属 repoId，供按版本取门锁前使用。
    解析失败时原样返回错误，由用例根统一记录。
*/
fn repoIdOfVersion<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager>(
    ports: &mut commandPorts<m, q, c, l>,
    action: &str,
    versionId: i64,
) -> result<i64> {
    let repoId = ports.queryMapper.getRepoIdForVersion(versionId)?;
    log::debug!("{action} 解析 repoId 成功: versionId={versionId}, repoId={repoId}");
    Ok(repoId)
}

/* 职责实现 :
    事务内编排原语：开启事务后执行 body，成功提交、失败回滚；
    开启事务失败原样返回错误，由用例根统一记录。
*/
fn runTransaction<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager, t>(
    ports: &mut commandPorts<m, q, c, l>,
    action: &str,
    body: impl FnOnce(&mut commandPorts<m, q, c, l>) -> result<t>,
) -> result<t> {
    logging::withFlow("transaction", &format!("action={action}"), || {
        ports.mapper.beginTransaction()?;
        log::debug!("{action} 事务已开启");
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(ports)));
        match outcome {
            Ok(bodyResult) => finishTransaction(ports, bodyResult),
            Err(panic) => {
                if let Err(rbErr) = ports.mapper.rollbackTransaction() {
                    log::warn!(
                        "{action} 事务 panic 后回滚失败: reason={}",
                        logging::safeFieldText(&rbErr.to_string())
                    );
                }
                std::panic::resume_unwind(panic)
            }
        }
    })
}

/* 职责实现 :
    持锁编排原语：取得请求对应的门锁后执行 body，返回前显式还锁；
    若 body 发生 panic，由 lockGuard 的 Drop 兜底释放。
*/
fn runLocked<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager, t>(
    ports: &mut commandPorts<m, q, c, l>,
    action: &str,
    request: lockRequest,
    body: impl FnOnce(&mut commandPorts<m, q, c, l>) -> result<t>,
) -> result<t> {
    logging::withFlow(
        "lock",
        &format!(
            "action={action}, repoId={}, kind={:?}",
            request.repoId, request.kind
        ),
        || {
            let waitStartedAt = std::time::Instant::now();
            let guard = ports.lockManager.acquire(request);
            let waitMs = waitStartedAt.elapsed().as_millis();
            if waitMs >= 5000 {
                log::warn!(
                    "门锁等待较长: action={}, repoId={}, kind={:?}, waitMs={waitMs}, reason=等待超过5秒",
                    action,
                    request.repoId,
                    request.kind
                );
            } else {
                log::debug!(
                    "{action} 已取得门锁: repoId={}, kind={:?}, waitMs={waitMs}",
                    request.repoId,
                    request.kind
                );
            }
            let outcome = body(ports);
            ports.lockManager.release(guard);
            log::debug!(
                "{action} 已释放门锁: repoId={}, kind={:?}",
                request.repoId,
                request.kind
            );
            outcome
        },
    )
}

/* 职责实现 :
    先取锁再开事务的组合编排原语：锁覆盖整个事务生命周期，
    事务提交/回滚或开启失败后仍会显式还锁。
*/
fn runLockedTransaction<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager, t>(
    ports: &mut commandPorts<m, q, c, l>,
    action: &str,
    request: lockRequest,
    body: impl FnOnce(&mut commandPorts<m, q, c, l>) -> result<t>,
) -> result<t> {
    runLocked(ports, action, request, |ports| {
        runTransaction(ports, action, body)
    })
}

/* 事务出口编排：成功则提交，失败则回滚；提交失败也尝试回滚。 */
fn finishTransaction<m: commandMapper, q: queryMapper, c: chunkManager, l: lockManager, t>(
    ports: &mut commandPorts<m, q, c, l>,
    outcome: result<t>,
) -> result<t> {
    match outcome {
        Ok(value) => match ports.mapper.commitTransaction() {
            Ok(()) => {
                log::debug!("事务提交成功");
                Ok(value)
            }
            Err(commitError) => match ports.mapper.rollbackTransaction() {
                Ok(()) => Err(commitError),
                Err(rollbackError) => Err(crate::error::error::rollbackFailure(
                    commitError,
                    rollbackError,
                )),
            },
        },
        Err(bodyError) => match ports.mapper.rollbackTransaction() {
            Ok(()) => Err(bodyError),
            Err(rollbackError) => Err(crate::error::error::rollbackFailure(
                bodyError,
                rollbackError,
            )),
        },
    }
}
