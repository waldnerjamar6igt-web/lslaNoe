// API 层默认运行时装配（FHS / XDG 路径 + SQLite）。
//
// 供 CLI 前端直接获取已按规范路径装配好的 apiService：
//   - 由 appPaths 解析数据目录 / 缓存目录 / 日志目录；
//   - SQLite 数据库落盘在 dataDir/lslaNoe.db；
//   - 备份临时 chunk 落盘在 cacheDir/temp；
//   - 日志按 appPaths 解析结果初始化；
//   - 装配自动备份默认运行时（ab_* 表与守护锁路径）。
// 软件本体目录不参与任何运行时可写数据落盘。

use crate::module::autoBackup::openDefaultAutoBackupRuntime;
use crate::module::Core::applicationService::lock::repoLockManager;
use crate::module::Core::Infru::mapper::sqliteChunkManager;
use crate::module::Core::Infru::mapper::sqliteMapper;
use crate::module::Core::Infru::mapper::sqliteRuntime;
use crate::module::Core::Infru::system::appPaths::appPaths;
use crate::module::Core::Infru::system::logging;

use super::apiError;
use super::apiResult;
use super::apiService;

/* 职责实现：按当前环境解析 XDG / FHS 路径并返回默认可用的 API 服务（Core + 自动备份）。 */
pub fn openDefaultApi(
) -> apiResult<apiService<sqliteMapper, sqliteMapper, sqliteChunkManager, repoLockManager>> {
    let paths = appPaths::resolve().map_err(apiError::from)?;
    logging::initialize();
    let runtime = sqliteRuntime::open(&paths).map_err(apiError::from)?;
    let autoBackupRuntime = openDefaultAutoBackupRuntime().map_err(apiError::from)?;
    Ok(apiService::withRepoLock(
        runtime.mapper.clone(),
        runtime.mapper,
        runtime.chunkManager,
        paths.tempChunkRoot,
    )
    .withAutoBackupRuntime(autoBackupRuntime))
}
