// 文件元信息与内容模型（metainfo::file）。
// 持有 fileId、intnlFileId、相对路径、大小、时间、权限、属主属组与 chunkHashList。
//
// 备份：initBackUp(sourceFilePath, chunkHashsOfRepo, identityVerification, tempChunkFolderPath)
//   - 读取并切分源文件，计算 chunkHash，参与历史身份投票；
//   - 仅当 chunk 不在 chunkHashsOfRepo 中时写入调用方传入的 temp/<versionId>/<chunkHash>；
//     通过 create_new 在并发下跳过相同 chunk，不持有版本级共享集合；
//   - 不调用 ChunkManager，不直接落库。
// 还原：outPutFileToPath / outPutFileToFolder / readContent
//   通过 chunkManager.readChunk 读取内容并写回目标路径。
// 元信息与表1/表2 由 Mapper.finishGenerateVersion 持久化；
// 本组件不持有 Mapper，不管理事务。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::error::error;
use crate::error::errorCode;
use crate::error::result;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::repository::others::metainfo::chunkBoundaryDetector;
use crate::module::Core::domain::repository::others::metainfo::rollingHashBoundaryDetector;
use crate::module::Core::domain::repository::others::metainfo::voteCounter;
use crate::module::Core::Infru::hash::chunkHashes;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::pathUtil::javaParent;
use crate::module::Core::Infru::system::pathUtil::pathText;
use crate::module::Core::Infru::system::pathUtil::resolvePath;
use crate::module::Core::Infru::system::posix;
use crate::module::Core::Infru::system::posix::permissionSet;
use crate::module::Core::Infru::system::time::instant;
use crate::module::Core::Infru::system::time::toSystemTime;

/* 组件释意 :
    File 是某个 Version 下的**单个**文件在内存中的实例投影，
    同时是**备份动作的执行单元**。
    切分与投票是 File 自身的机制，且对外一律不暴露；
    外部只该看见两件事：备份（initBackUp）与还原（outPutFileTo*）。
*/
/* 默认最小块大小：64KB。 */
const defaultMinChunkSize: usize = 64 * 1024;

/* 默认最大块大小：1MB。 */
const defaultMaxChunkSize: usize = 1024 * 1024;

/* 默认目标块大小：256KB。 */
const defaultTargetChunkSize: usize = 256 * 1024;

/* 阈值：命中数占比严格大于此值，才判定为已有文件的演进。 */
const evolutionThresholdValue: f64 = 0.5;

#[derive(Debug, Clone)]
pub struct file {
    /* 该文件相对于备份目标根的相对路径。空路径表示本文件就是备份目标根本身。 */
    relativePath: PathBuf,

    /* 该文件在备份时刻的字节数。 */
    size: i64,

    /* 该文件在备份时刻的最后修改时间。 */
    lastModifiedTime: instant,

    /* 该文件的 POSIX 权限位。 */
    permissions: permissionSet,

    /* 该文件在备份时刻的属主用户名。 */
    owner: Option<String>,

    /* 该文件在备份时刻的属组组名。 */
    group: Option<String>,

    /* 该文件被切分后的 chunk 哈希顺序表。 */
    chunkHashList: Vec<String>,

    /* 该文件的身份。由 FileIdGenerator 依"当前时刻 + 相对路径"生成。 */
    fileId: i64,

    /* 该文件的内部身份。首次备份时为 None，由投票机制确定。 */
    intnlFileId: Option<i64>,

    /* 该文件所属的版本 id。 */
    versionId: i64,

    /* 该文件所属的 Repo 的 id。 */
    repoId: i64,

    /* 本文件的初始化是否完成。完成后不再接受身份的再次变更。 */
    isInitFinished: bool,
}

impl file {
    /* 职责实现 :
        构造一个文件的内存投影。
        本构造器不接收任何 chunk 部件；
        chunkHashsOfRepo、身份识别表与临时 chunk 目录都是在 initBackUp(...) 执行期间临时借入的。
    */
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        relativePath: PathBuf,
        size: i64,
        lastModifiedTime: instant,
        permissions: permissionSet,
        owner: Option<String>,
        group: Option<String>,
        chunkHashList: Vec<String>,
        fileId: i64,
        versionId: i64,
        repoId: i64,
    ) -> Self {
        Self {
            relativePath,
            size,
            lastModifiedTime,
            permissions,
            owner,
            group,
            chunkHashList,
            fileId,
            intnlFileId: None,
            versionId,
            repoId,
            isInitFinished: false,
        }
    }

    pub fn getRelativePath(&self) -> &Path {
        &self.relativePath
    }

    pub fn getSize(&self) -> i64 {
        self.size
    }

    pub fn getLastModifiedTime(&self) -> instant {
        self.lastModifiedTime
    }

    /* 职责实现 :
        暴露该文件的 POSIX 权限位。
    */
    pub fn getPermissions(&self) -> &permissionSet {
        &self.permissions
    }

    pub fn getOwner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    pub fn getGroup(&self) -> Option<&str> {
        self.group.as_deref()
    }

    /* 职责实现 :
        暴露本文件被切分后的 chunk 哈希顺序表。
    */
    pub fn getChunkHashList(&self) -> &[String] {
        &self.chunkHashList
    }

    pub fn getFileId(&self) -> i64 {
        self.fileId
    }

    pub fn getIntnlFileId(&self) -> Option<i64> {
        self.intnlFileId
    }

    pub fn getVersionId(&self) -> i64 {
        self.versionId
    }

    pub fn getRepoId(&self) -> i64 {
        self.repoId
    }

    /* 职责实现 :
        切分一个文件，逐块交出其内容哈希与块内容。这是 File 的切分机制。
        简化形态：用默认块长区间走主干。
    */
    fn cutIntoChunks<f>(
        filePath: &Path,
        boundaryDetector: &mut dyn chunkBoundaryDetector,
        consumer: &mut f,
    ) -> result<Vec<String>>
    where
        f: FnMut(&str, &[u8]) -> result<()>,
    {
        Self::forEachChunk(
            filePath,
            boundaryDetector,
            defaultMinChunkSize,
            defaultMaxChunkSize,
            defaultTargetChunkSize,
            consumer,
        )
    }

    /* 职责实现 :
        以回调方式逐块交出切分结果，使块内容不被整体驻留。
        这是切分机制的主干：读取文件，依内容定义切分逐块切出，
        每切出一块即刻以"内容哈希 + 块内容"调用回调，并把该块的哈希按顺序累积。
    */
    fn forEachChunk<f>(
        filePath: &Path,
        boundaryDetector: &mut dyn chunkBoundaryDetector,
        minChunkSize: usize,
        maxChunkSize: usize,
        targetChunkSize: usize,
        consumer: &mut f,
    ) -> result<Vec<String>>
    where
        f: FnMut(&str, &[u8]) -> result<()>,
    {
        if minChunkSize == 0 || maxChunkSize < minChunkSize {
            return Err(error::illegalArgumentOf(format!(
                "非法块长区间: min={minChunkSize} max={maxChunkSize}"
            )));
        }
        let mut hashList: Vec<String> = Vec::new();
        /* 一块的字节不跨出窗口：窗口容量就是最大块长。 */
        let mut window = vec![0u8; maxChunkSize];
        let mut held: usize = 0;
        let mut eof = false;

        use std::io::Read;
        let mut input = std::fs::File::open(filePath).map_err(|e| {
            error::from(e)
                .withCode(errorCode::backupSourceUnreadable)
                .withFailedPath(filePath)
        })?;
        loop {
            /* 尽量把窗口填满（或填到文件结束）。 */
            while !eof && held < window.len() {
                match input.read(&mut window[held..]) {
                    Ok(0) => eof = true,
                    Ok(n) => held += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        return Err(error::from(e)
                            .withCode(errorCode::backupSourceUnreadable)
                            .withFailedPath(filePath));
                    }
                }
            }
            if held == 0 {
                break;
            }

            /* 本块的起点已定，故检测器从这里重新起算 ——
            切点只依赖本块内的内容，不受上一块影响。 */
            boundaryDetector.reset();
            let cut =
                boundaryDetector.nextBoundary(&window, minChunkSize.min(held) as i32, held as i32);

            let end: usize = if cut > 0 && (cut as usize) <= held {
                cut as usize /* 内容给出的切点 */
            } else {
                held /* 文件末尾或窗口已满：剩下的全算一块 */
            };

            let content = &window[..end];
            let chunkHash = chunkHashes::sha256(content);
            hashList.push(chunkHash.clone());
            consumer(&chunkHash, content)?;

            /* 把剩下的字节左移，成为下一块的起点前的内容。 */
            window.copy_within(end..held, 0);
            held -= end;
        }
        Ok(hashList)
    }

    /* 职责实现 :
        投票判定一个文件应沿用哪个内部身份。这是 File 的投票机制。
        判据：最高票者占 chunk 总数的比例严格大于 50%，则沿用该身份；
        否则本文件是全新文件，其内部身份取自身的 fileId。
    */
    fn voteOutIntnlFileId(chunkHashList: &[String], fileId: i64, hitIdentities: &[i64]) -> i64 {
        let chunkCount = chunkHashList.len();
        if chunkCount == 0 {
            return fileId; /* 空文件：无票可投，以自身身份为准。 */
        }
        let mut counter = voteCounter::new();
        for &hit in hitIdentities {
            counter.count(hit);
        }
        match counter.topIdentity() {
            None => fileId, /* 一块也没命中：全新文件。 */
            Some(best) => {
                let votes = counter.votesOf(best);
                if (votes as f64) / (chunkCount as f64) > evolutionThresholdValue {
                    best
                } else {
                    fileId
                }
            }
        }
    }

    /* 取得投票判定所用的阈值。 */
    #[allow(dead_code)]
    fn evolutionThresholdRatio() -> f64 {
        evolutionThresholdValue
    }

    /* 职责实现 :
        状态变更：确立本文件的内部身份，并使初始化完成。
        初始化完成之后，本接口的再次调用被视作无效。
    */
    fn setIntnlFileId(&mut self, intnlFileId: i64) {
        if self.isInitFinished {
            return;
        }
        self.intnlFileId = Some(intnlFileId);
        self.isInitFinished = true;
    }

    /* 职责实现 :
        实现原话中的 asFileIntnlFile()：让 intnlFileId 取 fileId，并使初始化完成。
    */
    #[allow(dead_code)]
    fn asFileIntnlFile(&mut self) -> &mut Self {
        if self.isInitFinished {
            return self;
        }
        self.intnlFileId = Some(self.fileId);
        self.isInitFinished = true;
        self
    }

    /* 暴露本文件的初始化是否完成。 */
    #[allow(dead_code)]
    fn isInitFinished(&self) -> bool {
        self.isInitFinished
    }

    /* 职责实现 :
        完成本文件的备份。即本文件的初始化动作。
        一，切分与投票；
        二，与 chunkHashsOfRepo 比对：仓库还没有的 chunk，直接放入 temp/versionId；
           同一临时文件夹内出现相同 chunk 时跳过（并发安全由 create_new 保证）；
        三，按历史身份识别表投票定身份。
    */
    pub fn initBackUp(
        &mut self,
        sourceFilePath: &Path,
        chunkHashsOfRepo: &HashSet<String>,
        identityVerification: &HashMap<String, HashSet<i64>>,
        tempChunkFolderPath: &Path,
    ) -> result<()> {
        use std::io::Write;

        log::debug!(
            "file 备份开始: repoId={}, versionId={}, fileId={}, path={}",
            self.repoId,
            self.versionId,
            self.fileId,
            logging::safeFieldText(&sourceFilePath.display().to_string())
        );
        std::fs::create_dir_all(tempChunkFolderPath).map_err(|e| {
            error::from(e)
                .withCode(errorCode::backupStorageUnavailable)
                .withFailedPath(tempChunkFolderPath)
        })?;

        let mut hitIdentities: Vec<i64> = Vec::new();
        let detector = rollingHashBoundaryDetector::new(defaultTargetChunkSize as i32)?;
        let mut detector = detector;
        let mut consumer = |chunkHash: &str, content: &[u8]| -> result<()> {
            if !chunkHashsOfRepo.contains(chunkHash) {
                let chunkPath = tempChunkFolderPath.join(chunkHash);
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&chunkPath)
                {
                    Ok(mut out) => out.write_all(content).map_err(|e| {
                        error::from(e)
                            .withCode(errorCode::backupStorageUnavailable)
                            .withFailedPath(&chunkPath)
                    })?,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => {
                        return Err(error::from(e)
                            .withCode(errorCode::backupStorageUnavailable)
                            .withFailedPath(&chunkPath));
                    }
                }
            }
            /* 这一块历史上属于哪些内部文件身份 —— 每块各自贡献一组票。 */
            if let Some(hits) = identityVerification.get(chunkHash) {
                hitIdentities.extend(hits.iter().copied());
            }
            Ok(())
        };
        let hashes = Self::cutIntoChunks(sourceFilePath, &mut detector, &mut consumer)?;

        /* 把本次切分的 chunk 顺序表填进本文件。 */
        self.chunkHashList.clear();
        self.chunkHashList.extend(hashes.iter().cloned());

        /* 定下内部身份：依投票判定。 */
        let identity = Self::voteOutIntnlFileId(&hashes, self.fileId, &hitIdentities);
        self.setIntnlFileId(identity);
        log::debug!(
            "file 备份完成: repoId={}, versionId={}, fileId={}, chunks={}, intnlFileId={identity}",
            self.repoId,
            self.versionId,
            self.fileId,
            self.chunkHashList.len()
        );
        Ok(())
    }

    /* 职责实现 :
        把本文件输出到指定的路径下。
        依本文件记录的 chunk 哈希顺序表，从数据库逐个读出 chunk 并依序拼接，
        写出到目标路径，并恢复本文件在备份时刻的原文件属性。
    */
    pub fn outPutFileToPath(&self, path: &Path, chunkManager: &dyn chunkManager) -> result<()> {
        if let Some(parent) = javaParent(path) {
            std::fs::create_dir_all(&parent)?;
        }
        let bytes = self.readContent(chunkManager)?;
        log::debug!(
            "file 还原写出: repoId={}, versionId={}, path={}, chunks={}, bytes={}",
            self.repoId,
            self.versionId,
            logging::safeFieldText(&path.display().to_string()),
            self.chunkHashList.len(),
            bytes.len()
        );
        std::fs::write(path, bytes)?;
        self.reStoreMetaData(path)?;
        Ok(())
    }

    /* 职责实现 :
        把本文件输出到指定目录结构下的它自己的位置。
        前置条件：本文件所在的那个目录必须已经存在。
    */
    pub fn outPutFileToFolder(
        &self,
        folderPath: &Path,
        chunkManager: &dyn chunkManager,
    ) -> result<()> {
        let target = resolvePath(folderPath, &self.relativePath);
        let parent = javaParent(&target);
        if parent.as_ref().is_none_or(|p| !p.is_dir()) {
            let parentText = parent
                .as_ref()
                .map(|p| pathText(p))
                .unwrap_or_else(|| "null".to_string());
            return Err(error::illegalStateOf(format!(
                "文件夹结构尚未输出 , 无法安放文件: {} , 期望其所在目录: {}",
                pathText(&self.relativePath),
                parentText
            )));
        }
        self.outPutFileToPath(&target, chunkManager)
    }

    /* 职责实现 :
        读出本文件的完整内容。
    */
    fn readContent(&self, chunkManager: &dyn chunkManager) -> result<Vec<u8>> {
        let mut buffer: Vec<u8> = Vec::new();
        for chunkHash in &self.chunkHashList {
            let bytes = chunkManager
                .readChunk(self.repoId, chunkHash)
                .map_err(|e| {
                    error::io(std::io::Error::other(format!(
                        "chunk 读取失败: repoId={}, versionId={}, chunkHash={chunkHash}: {e}",
                        self.repoId, self.versionId
                    )))
                })?;
            buffer.extend_from_slice(&bytes);
        }
        Ok(buffer)
    }

    /* 职责实现 :
        恢复本文件在备份时刻的原文件属性。
        恢复最后修改时间与 POSIX 权限位；权限恢复失败时不影响还原的其余部分。
    */
    fn reStoreMetaData(&self, target: &Path) -> result<()> {
        filetime::set_file_mtime(
            target,
            filetime::FileTime::from_system_time(toSystemTime(self.lastModifiedTime)),
        )?;
        if !self.permissions.is_empty() {
            if let Err(e) = posix::setPermissions(target, &self.permissions) {
                log::debug!(
                    "POSIX 权限恢复跳过: path={}, reason={}",
                    logging::safeFieldText(&target.display().to_string()),
                    logging::safeFieldText(&e.to_string())
                );
            }
        }
        Ok(())
    }
}
