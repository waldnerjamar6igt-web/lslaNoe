// 版本聚合（Version）领域对象。
// 持有 repoId、versionId、generateTime、targetPath、folderStructure、files，
// 以及生成态装载的 chunkHashsOfRepo 与 identityVerification；不持有 versionChunkHash 字段。
//
// 生命周期与分工：
//   - Mapper.generateVersion 装配 GENERATED 档 Version，并声明式装载上述两份数据；
//   - initBackUp(tempChunkRoot)：在调用方传入的临时 chunk 根目录下创建并清空 temp/<versionId>，扫描目标路径，
//     多线程逐文件调用 File.initBackUp 完成切分、暂存新 chunk 与身份投票；
//     失败时清理临时目录；
//   - restoreTo(targetPath, chunkManager) 经 chunkManager.readChunk 读取内容还原；
//   - 元信息与表1/表2 由 Mapper.finishGenerateVersion 写入，表1 由 Mapper 遍历
//     File 的 chunkHashList 去重得到；SQLite 中的 chunk 内容由 ChunkManager 独占管理。
// 本组件不持有 Mapper/ChunkManager，不落库，不管理事务。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::error::error;
use crate::error::errorCode;
use crate::error::result;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::repository::others::metainfo::file;
use crate::module::Core::domain::repository::others::metainfo::folderStructure;
use crate::module::Core::domain::repository::others::metainfo::scanResult;
use crate::module::Core::domain::repository::others::metainfo::targetTreeScanner;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::pathUtil::resolvePath;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    Version 是"repo 的逻辑语义空间内的两大主业务对象之一"，与 Repo 同属一个语义空间。

    它是"某个 repo 之下，某个 versionId 所对应的那一个版本"的全部数据的所有者。
    它不持有 Mapper：本类只改内存，落库归编排方调 mapper.save(version)。

    本类也不持有"是否已初始化"或"是否允许写入"的状态：
    只要一个 Version 存在于数据库中，它就一定是完整的 —— 由事务保证。
*/
#[derive(Debug, Clone)]
pub struct version {
    /* 本版本所属的 Repo 的 id。 */
    repoId: i64,

    /* 本版本的 id。由 Mapper 分配。 */
    versionId: i64,

    /* 本版本的产生时间。 */
    generateTime: instant,

    /* 本版本的备份目标根路径。 */
    targetPath: PathBuf,

    /* 本版本的文件夹结构。还原时据此重建目录结构。 */
    folderStructure: Option<folderStructure>,

    /* 本版本内每个文件的内存投影。 */
    files: Vec<file>,

    /* 本实例装了多少东西。 */
    loadedScope: loadScope,

    /* 其所属 repo 当前时段下的全部 chunkHash 关联（忽略 versionId 去重读入）。
    由 Mapper.generateVersion 装载；File.initBackUp 以它判断 chunk 是否已入库。 */
    chunkHashsOfRepo: HashSet<String>,

    /* 仓库级的**历史身份识别表**：chunkHash -> 历史上命中过它的内部文件身份集合。
    由 Mapper.generateVersion 装载；载入历史版本时为空表。 */
    identityVerification: HashMap<String, HashSet<i64>>,

    /* 本次备份使用的临时 chunk 目录；由 initBackUp 按调用方传入的根目录解析并保存。 */
    tempChunkFolderPath: Option<PathBuf>,
}

/* 组件释意 :
    一个 Version 实例装了多少数据。
    三档由浅入深，故以声明顺序比较深浅：
        GENERATED -> IDENTITY -> META_INFO -> CONTENT。
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum loadScope {
    /* **刚被生成，等待备份**：只有身份 + 备份要用的 chunk 侧装载。
    它是**唯一可以备份**的档。 */
    generated,
    /* 只有身份：versionId , repoId , generateTime , targetPath。 */
    identity,
    /* 身份 + 文件夹结构 + 全部 File 的元信息，**但不含 chunk 顺序表**。 */
    metaInfo,
    /* 全部：元信息 + 每个文件的 chunk 顺序表。还原必须用它。 */
    content,
}

impl loadScope {
    pub fn name(self) -> &'static str {
        match self {
            loadScope::generated => "GENERATED",
            loadScope::identity => "IDENTITY",
            loadScope::metaInfo => "META_INFO",
            loadScope::content => "CONTENT",
        }
    }
}

impl std::fmt::Display for loadScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl version {
    /* 职责实现 :
        构造一个空壳版本对象。用于"已分配 id，备份尚在进行"的场合（IDENTITY 档）。
    */
    pub(crate) fn new(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
    ) -> Self {
        Self {
            repoId,
            versionId,
            generateTime,
            targetPath,
            folderStructure: None,
            files: Vec::new(),
            loadedScope: loadScope::identity,
            chunkHashsOfRepo: HashSet::new(),
            identityVerification: HashMap::new(),
            tempChunkFolderPath: None,
        }
    }

    /* 职责实现 :
        构造一个**刚生成、等待备份**的版本：身份 + chunk 侧的两样装载。
        一，所属 repo 当前时段下的全部 chunkHash 关联（去重集合）；
        二，仓库级历史身份识别表。
    */
    pub(crate) fn newGenerated(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
        chunkHashsOfRepo: HashSet<String>,
        identityVerification: HashMap<String, HashSet<i64>>,
    ) -> Self {
        let mut version = Self::new(repoId, versionId, generateTime, targetPath);
        version.chunkHashsOfRepo = chunkHashsOfRepo;
        version.identityVerification = identityVerification;
        version.loadedScope = loadScope::generated;
        version
    }

    /* 职责实现 :
        构造一个已持有元信息的版本对象。用于从数据库加载的场合。
    */
    pub(crate) fn newLoaded(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
        folderStructure: Option<folderStructure>,
        files: Vec<file>,
        loadedScope: loadScope,
    ) -> Self {
        let mut version = Self::new(repoId, versionId, generateTime, targetPath);
        version.folderStructure = folderStructure;
        version.files = files;
        version.loadedScope = loadedScope;
        version
    }

    /* 职责实现 :
        取得本实例装到了哪一档。
    */
    pub fn getLoadedScope(&self) -> loadScope {
        self.loadedScope
    }

    /* 职责实现 :
        校验本实例装够了 needed 所需的那一档；装得不够就当场失败。
    */
    fn requireScope(&self, needed: loadScope, act: &str) -> result<()> {
        if self.loadedScope < needed {
            return Err(error::illegalStateOf(format!(
                "{act} 需要 {needed} 档的实例 , 但 version {} 只装到 {} ; 请改用 Mapper 上对应的 getVersion* 接口载入 .",
                self.versionId, self.loadedScope
            )));
        }
        Ok(())
    }

    /* 职责实现 :
        校验本实例确实装到了元信息档（META_INFO）。
        这是“呈现版本内容 / 统计仓库体量”的前提；判定归版本自己，
        编排层只调用本接口，不再自行写档位条件分支。
    */
    pub fn requireMetaInfo(&self, action: &str) -> result<()> {
        if self.loadedScope < loadScope::metaInfo {
            return Err(error::illegalStateOf(format!(
                "{action} 需要 META_INFO 档的版本 , 但引擎交回的是 {} ( versionId={} ) . QueryMapper.getVersionMetaInfo 的实现必须交回元信息档的实例 .",
                self.loadedScope.name(),
                self.versionId
            )));
        }
        Ok(())
    }

    pub fn getTargetPath(&self) -> &Path {
        &self.targetPath
    }

    pub fn getRepoId(&self) -> i64 {
        self.repoId
    }

    pub fn getVersionId(&self) -> i64 {
        self.versionId
    }

    pub fn getGenerateTime(&self) -> instant {
        self.generateTime
    }

    /* 职责实现 :
        暴露本版本的文件夹结构。
        返回 None 是一个有意义的答案：它表示本版本备份的是一个**单个文件**。
    */
    pub fn getFolderStructure(&self) -> result<Option<&folderStructure>> {
        self.requireScope(loadScope::metaInfo, "getFolderStructure")?;
        Ok(self.folderStructure.as_ref())
    }

    /* 职责实现 :
        暴露本版本内的全部文件。
    */
    pub fn getFiles(&self) -> result<&[file]> {
        self.requireScope(loadScope::metaInfo, "getFiles")?;
        Ok(&self.files)
    }

    /* 职责实现 :
        扫描备份目标树，产出本版本的文件夹结构与全部尚未完成切分的 File。
    */
    fn scanTargetTree(targetRootPath: &Path, versionId: i64, repoId: i64) -> result<scanResult> {
        targetTreeScanner::scan(targetRootPath, versionId, repoId)
    }

    /* 职责实现 :
        填充本版本的文件夹结构与文件。
    */
    fn fill(&mut self, folderStructure: Option<folderStructure>, files: Vec<file>) {
        self.folderStructure = folderStructure;
        self.files = files;
    }

    /* 职责实现 :
        实现 Version 承诺的 initBackUp：扫描目标，在调用方传入的临时 chunk 根目录下
        建立 <versionId> 临时文件夹，多线程逐文件备份；
        File 只把仓库尚未拥有的 chunk 直接丢入该临时文件夹。
        版本自身不保留 versionChunkHash 台账。
    */
    pub fn initBackUp(&mut self, tempChunkRoot: &Path) -> result<()> {
        self.requireGenerated("备份")?;
        let targetRoot = self.requireInitializedTarget()?.to_path_buf();
        log::info!(
            "version 备份内容准备开始: repoId={}, versionId={}, targetPath={}",
            self.repoId,
            self.versionId,
            logging::safeFieldText(&targetRoot.display().to_string())
        );

        let scanned = Self::scanTargetTree(&targetRoot, self.versionId, self.repoId)?;
        let scannedFileCount = scanned.files.len();
        let scannedHasFolder = scanned.folderStructure.is_some();
        self.fill(scanned.folderStructure, scanned.files);
        log::debug!(
            "version 扫描目标树完成: repoId={}, versionId={}, files={scannedFileCount}, hasFolder={scannedHasFolder}",
            self.repoId, self.versionId
        );

        let tempChunkFolderPath = crate::module::Core::Infru::system::pathUtil::tempChunkFolderPath(
            tempChunkRoot,
            self.versionId,
        );
        self.tempChunkFolderPath = Some(tempChunkFolderPath.clone());
        if tempChunkFolderPath.exists() {
            std::fs::remove_dir_all(&tempChunkFolderPath).map_err(|e| {
                error::from(e)
                    .withCode(errorCode::backupStorageUnavailable)
                    .withFailedPath(&tempChunkFolderPath)
            })?;
        }
        std::fs::create_dir_all(&tempChunkFolderPath).map_err(|e| {
            error::from(e)
                .withCode(errorCode::backupStorageUnavailable)
                .withFailedPath(&tempChunkFolderPath)
        })?;
        let mut initGuard = initTempGuard {
            path: tempChunkFolderPath.clone(),
            cleanupOnDrop: true,
        };
        log::debug!(
            "version 临时 chunk 目录已准备: versionId={}, tempPath={}",
            self.versionId,
            logging::safeFieldText(&tempChunkFolderPath.display().to_string())
        );

        if !self.files.is_empty() {
            let files = std::mem::take(&mut self.files);
            let parallelism = files.len().min(
                std::thread::available_parallelism()
                    .map(|v| v.get())
                    .unwrap_or(1)
                    .max(1),
            );
            let queue: std::sync::Mutex<Vec<(usize, file)>> =
                std::sync::Mutex::new(files.into_iter().enumerate().collect());
            let results: std::sync::Mutex<Vec<Option<file>>> = std::sync::Mutex::new(
                (0..queue.lock().unwrap_or_else(|p| p.into_inner()).len())
                    .map(|_| None)
                    .collect(),
            );
            let error: std::sync::Mutex<Option<error>> = std::sync::Mutex::new(None);
            let targetRootRef: &Path = &targetRoot;
            let chunkHashsRef: &HashSet<String> = &self.chunkHashsOfRepo;
            let identityRef: &HashMap<String, HashSet<i64>> = &self.identityVerification;
            let tempChunkFolderRef: &Path = &tempChunkFolderPath;

            let workerContext = logging::captureContext();
            let scopeOutcome: result<()> = std::thread::scope(|scope| -> result<()> {
                let mut handles = Vec::with_capacity(parallelism);
                for workerIndex in 0..parallelism {
                    let queue = &queue;
                    let results = &results;
                    let error = &error;
                    let context = workerContext.clone();
                    match std::thread::Builder::new()
                        .name(format!("versionWorker-{workerIndex}"))
                        .spawn_scoped(scope, move || {
                            logging::withCapturedContext(context, || loop {
                                if error.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
                                    break;
                                }
                                let item = {
                                    let mut q = queue.lock().unwrap_or_else(|p| p.into_inner());
                                    q.pop()
                                };
                                let (index, mut file) = match item {
                                    Some(v) => v,
                                    None => break,
                                };
                                let source = resolvePath(targetRootRef, file.getRelativePath());
                                let outcome = file.initBackUp(
                                    &source,
                                    chunkHashsRef,
                                    identityRef,
                                    tempChunkFolderRef,
                                );
                                match outcome {
                                    Ok(()) => {
                                        results.lock().unwrap_or_else(|p| p.into_inner())[index] =
                                            Some(file);
                                    }
                                    Err(e) => {
                                        let mut err =
                                            error.lock().unwrap_or_else(|p| p.into_inner());
                                        if err.is_none() {
                                            *err = Some(e);
                                        } else {
                                            log::warn!(
                                                "version worker 并发失败: reason={}",
                                                logging::safeFieldText(&e.to_string())
                                            );
                                        }
                                        break;
                                    }
                                }
                            })
                        }) {
                        Ok(handle) => handles.push(handle),
                        Err(ioErr) => {
                            let spawnError = error::from(ioErr).withCode(errorCode::internal);
                            let mut slot = error.lock().unwrap_or_else(|p| p.into_inner());
                            if slot.is_none() {
                                *slot = Some(spawnError);
                            } else {
                                log::warn!(
                                    "version worker 线程创建失败: reason={}",
                                    logging::safeFieldText(&spawnError.to_string())
                                );
                            }
                            break;
                        }
                    }
                }
                for handle in handles {
                    if let Err(payload) = handle.join() {
                        let raw = payload
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
                            .unwrap_or_else(|| "unknown panic".to_string());
                        let reason = logging::safeFieldText(&raw);
                        log::warn!("version worker 线程异常: reason={reason}");
                        let mut slot = error.lock().unwrap_or_else(|p| p.into_inner());
                        if slot.is_none() {
                            *slot = Some(error::otherOf(format!("version worker panic: {reason}")));
                        }
                    }
                }
                Ok(())
            });

            if let Some(e) = error.into_inner().unwrap_or_else(|p| p.into_inner()) {
                log::debug!(
                    "version 备份内容准备失败，清理临时目录: repoId={}, versionId={}, reason={}",
                    self.repoId,
                    self.versionId,
                    logging::safeFieldText(&e.to_string())
                );
                return Err(e);
            }
            scopeOutcome?;
            self.files = results
                .into_inner()
                .unwrap_or_else(|p| p.into_inner())
                .into_iter()
                .map(|f| f.ok_or_else(|| error::otherOf("version worker 未产出备份结果")))
                .collect::<result<Vec<file>>>()?;
        }

        /* 本实例自此装满了内容：chunk 顺序表与内部身份都已在各 File 身上。 */
        self.loadedScope = loadScope::content;
        log::info!(
            "version 备份内容准备完成: repoId={}, versionId={}, files={}",
            self.repoId,
            self.versionId,
            self.files.len()
        );
        initGuard.cleanupOnDrop = false;
        Ok(())
    }

    /* 职责实现 :
        本次备份的临时 chunk 文件夹路径（由 initBackUp 按调用方传入的根目录确定）。
    */
    pub fn getTempChunkFolderPath(&self) -> PathBuf {
        self.tempChunkFolderPath
            .clone()
            .expect("版本尚未初始化备份临时目录")
    }

    /* 职责实现 :
        交出 generateVersion 装载进来的所属 repo 当前 chunkHash 关联集合。
    */
    pub fn getChunkHashsOfRepo(&self) -> &HashSet<String> {
        &self.chunkHashsOfRepo
    }

    /* 职责实现 :
        交出本次装载进来的历史身份识别表。
    */
    pub fn getIdentityVerification(&self) -> &HashMap<String, HashSet<i64>> {
        &self.identityVerification
    }

    /* 职责实现 :
        校验本实例确实是"刚生成，等待备份"的那一档。
    */
    fn requireGenerated(&self, act: &str) -> result<()> {
        if self.loadedScope != loadScope::generated {
            return Err(error::illegalStateOf(format!(
                "{act} 只接受刚生成的版本 ( GENERATED 档 ) , 但 version {} 处于 {} ; 载入来的历史版本不该被再备份一次 .",
                self.versionId, self.loadedScope
            )));
        }
        Ok(())
    }

    /* 职责实现 :
        取得备份目标根；这个字段由 Mapper.generateVersion 在造出本实例时写入。
    */
    fn requireInitializedTarget(&self) -> result<&Path> {
        Ok(self.targetPath.as_path())
    }

    /* 职责实现 :
        实现 Version 承诺的将 Version 整体还原到指定路径下。
        **两种形态共用同一个入口，由文件夹结构是否为 None 区分**。
    */
    pub fn restoreTo(&self, targetPath: &Path, chunkManager: &dyn chunkManager) -> result<()> {
        log::info!(
            "version 还原开始: repoId={}, versionId={}, targetPath={}, singleFile={}",
            self.repoId,
            self.versionId,
            logging::safeFieldText(&targetPath.display().to_string()),
            self.folderStructure.is_none()
        );
        self.requireScope(loadScope::content, "restoreTo")?;
        if self.folderStructure.is_none() {
            if self.files.len() != 1 {
                return Err(error::illegalStateOf(format!(
                    "单文件版本应恰好有一个文件 , 实际 {} 个: version {}",
                    self.files.len(),
                    self.versionId
                )));
            }
            self.files[0].outPutFileToPath(targetPath, chunkManager)?;
            log::info!(
                "version 还原完成(单文件): repoId={}, versionId={}, targetPath={}",
                self.repoId,
                self.versionId,
                logging::safeFieldText(&targetPath.display().to_string())
            );
            return Ok(());
        }
        std::fs::create_dir_all(targetPath)?;
        let structure = self.folderStructure.as_ref().unwrap();
        structure.outPutFolderStructureTo(targetPath)?;
        for file in &self.files {
            file.outPutFileToFolder(targetPath, chunkManager)?;
        }
        structure.outPutFolderMetaData(targetPath)?;
        log::info!(
            "version 还原完成(目录): repoId={}, versionId={}, targetPath={}, files={}",
            self.repoId,
            self.versionId,
            logging::safeFieldText(&targetPath.display().to_string()),
            self.files.len()
        );
        Ok(())
    }
}

struct initTempGuard {
    path: PathBuf,
    cleanupOnDrop: bool,
}

impl Drop for initTempGuard {
    fn drop(&mut self) {
        if self.cleanupOnDrop && self.path.exists() {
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
