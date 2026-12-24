// 领域对象 Repo：一个被备份仓库的运行时投影。
// 基础字段：repoId、targetPath/repoType、generateTime、pathStatus、versionIds。
// 清理无头 chunk 时声明式装载以下状态：
//   - chunkHashsOfRepo：表1 忽略 versionId 去重得到的当前引用 chunkHash 集合；
//   - chunkHashOfRepoHistory：表2 忽略 intnlFileId 去重得到的历史 chunkHash 集合；
//   - chunksWaitingDlt：历史存在但当前未引用的待删除集合，初始为空；
//   - chunkFactsLoaded：是否由 Mapper.getRepoForCleanChunk 完成装载的标志。
//
// 职责：init / maintPathStatus / cleanHeadlessChunk 以及各只读访问器。
// 本对象不持有 Mapper 或 ChunkManager，不落库、不删除 SQLite 中的 chunk 内容、不加锁。
// 清理分工：Repo 只做集合差判定并写入 chunksWaitingDlt；
// Mapper.saveForCleanHeadLessChunk 清除表2命中行；
// ChunkManager.saveForCleanHeadLessChunk 在同一事务中删除对应 chunk 内容。
// 未装载事实时 cleanHeadlessChunk 返回 illegalState，避免空集合误判全库。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::error::error;
use crate::error::result;
use crate::module::Core::domain::repository::repo::backupPathUnreachableException;
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::domain::repository::repo::pathStatusChange;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::pathUtil::pathText;
use crate::module::Core::Infru::system::pathUtil::resolvePath;
use crate::module::Core::Infru::system::posix;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    Repo 是"一个被备份的目标"在内存中的**完整投影**。
    它把自己名下的一切都映射在内存里：身份、目标、名下的版本、
    以及目标路径当前是否可达。

    本对象不持有任何锁，也不承担任何竞写；
    它只做三件纯内存的事：init / maintPathStatus / cleanHeadlessChunk。
    落库归编排方经 Mapper 上对应的持久化接口。
*/
#[derive(Debug, Clone)]
pub struct repo {
    /* 目标形态：目录型还是文件型。 */
    /* 本 Repo 的 id。 */
    repoId: i64,

    /* 要备份的目标本体路径。target_path 是否为 None，就是"是否已完成初始化"本身。 */
    targetPath: Option<PathBuf>,

    /* 本 Repo 的目标形态。由 targetPath 的实际形态推得，未初始化时为 None。 */
    repoType: Option<repoType>,

    /* 本 Repo 的创建时刻。 */
    generateTime: instant,

    /* 本 Repo 记录的**路径可达状态** —— 是"上一次检查的结论"，不是实时事实。 */
    pathStatus: pathStatus,

    /* 本 Repo 名下全部 version 的 id 引用（假持有）。 */
    versionIds: Vec<i64>,

    /* 当前仓库全部版本仍在引用的 chunkHash 集合（表1 忽略 versionId 去重装载）。 */
    chunkHashsOfRepo: HashSet<String>,

    /* 本仓库历史身份识别表中出现过的 chunkHash 集合（表2 忽略 intnlFileId 去重装载）。 */
    chunkHashOfRepoHistory: HashSet<String>,

    /* 本次扫描得到的待删除 chunkHash 集合；初始为空。 */
    chunksWaitingDlt: HashSet<String>,

    /* 是否已经由 Mapper.getRepoForCleanChunk 装载清理所需的两份集合。 */
    chunkFactsLoaded: bool,
}

/* 目标形态：目录型还是文件型。 */
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum repoType {
    /* 目标是一个文件夹。 */
    directory,
    /* 目标是一个文件。 */
    file,
}

impl repoType {
    pub fn name(self) -> &'static str {
        match self {
            repoType::directory => "DIRECTORY",
            repoType::file => "FILE",
        }
    }
}

impl std::fmt::Display for repoType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl repo {
    /* 职责实现 :
        装配一个 Repo 投影。
        构造器是包级私有的（Rust 中为 pub(crate)）：本类的实例只经由 Mapper / RepoFactory 产出。
    */
    pub(crate) fn new(
        repoId: i64,
        targetPath: Option<PathBuf>,
        generateTime: instant,
        versionIds: Option<Vec<i64>>,
        pathStatus: pathStatus,
    ) -> Self {
        let repoType = Self::repoTypeOf(&targetPath);
        Self {
            repoId,
            targetPath,
            repoType,
            generateTime,
            pathStatus,
            versionIds: versionIds.unwrap_or_default(),
            chunkHashsOfRepo: HashSet::new(),
            chunkHashOfRepoHistory: HashSet::new(),
            chunksWaitingDlt: HashSet::new(),
            chunkFactsLoaded: false,
        }
    }

    /* 职责实现 :
        实现 Repo 承诺的初始化：填入备份目标本体路径。
        一，拒绝二次初始化；
        二，校验目标真实可达（存在且可读），不可达时直接抛出 BackupPathUnreachableException；
        三，填入目标并推得形态。
    */
    pub fn init(&mut self, targetPath: &Path) -> result<()> {
        log::info!(
            "repo 初始化开始: repoId={}, targetPath={}",
            self.repoId,
            logging::safeFieldText(&targetPath.display().to_string())
        );
        if let Some(existing) = &self.targetPath {
            return Err(error::illegalStateOf(format!(
                "repo 已初始化 , targetPath 一经填写不可改变: repo {} , 现有 {} , 试图改为 {}",
                self.repoId,
                pathText(existing),
                pathText(targetPath)
            )));
        }
        if !(targetPath.exists() && posix::isReadable(targetPath)) {
            return Err(backupPathUnreachableException::new(
                self.repoId,
                format!(
                    "备份目标路径不可达 ( 不存在或不可读 ) : {}",
                    pathText(targetPath)
                ),
            )
            .into());
        }
        self.targetPath = Some(targetPath.to_path_buf());
        self.repoType = Self::repoTypeOf(&self.targetPath);
        log::info!(
            "repo 初始化完成: repoId={}, targetPath={}, repoType={:?}",
            self.repoId,
            logging::safeFieldText(&targetPath.display().to_string()),
            self.repoType
        );
        Ok(())
    }

    /* 职责实现 :
        由目标路径推得本 Repo 的形态；targetPath 为 None 时给出 None。
    */
    fn repoTypeOf(targetPath: &Option<PathBuf>) -> Option<repoType> {
        let target = targetPath.as_ref()?;
        if target.is_dir() {
            Some(repoType::directory)
        } else {
            Some(repoType::file)
        }
    }

    /* 职责实现 :
        判定本 Repo 还原时的输出根目录。
        目录型 Repo 输出 <指定位置>/<原目录名>；文件型 Repo 输出 <指定位置>/<原文件名>。
    */
    pub fn resolveOutputRoot(&self, path: &Path) -> result<PathBuf> {
        let target = self.requireInitialized("resolveOutputRoot")?;
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(resolvePath(path, Path::new(&name)))
    }

    pub fn getRepoId(&self) -> i64 {
        self.repoId
    }

    pub fn getTargetPath(&self) -> Option<&Path> {
        self.targetPath.as_deref()
    }

    pub fn getGenerateTime(&self) -> instant {
        self.generateTime
    }

    /* 职责实现 :
        交出本 Repo 记录的路径可达状态（是"记录"，不是"现在"）。
    */
    pub fn getPathStatus(&self) -> pathStatus {
        self.pathStatus
    }

    /* 未初始化时为 None —— 那是"还没有目标，故还没有形态"的正常答案。 */
    pub fn getRepoType(&self) -> Option<repoType> {
        self.repoType
    }

    /* 职责实现 :
        **备份前置校验**：本 Repo 必须已认下备份目标，且记录的路径状态必须是正常的。
        这是"这个 repo 现在能不能被备份"的判定；判定留在业务对象自己身上，
        编排层只调用本接口，不再自行写条件判断。
        未初始化 , 或上一次检查记为不可达时 , 返回 IllegalState。
    */
    pub fn requirePathStatusNormal(&self) -> result<()> {
        let target = self.requireInitialized("备份")?;
        if self.pathStatus != pathStatus::reachable {
            return Err(backupPathUnreachableException::new(
                self.repoId,
                format!(
                    "repo {} 的备份目标路径不可达 , 无法备份: {}",
                    self.repoId,
                    pathText(target)
                ),
            )
            .into());
        }
        Ok(())
    }

    /* 职责实现 :
        取得"已初始化"这一前提，未初始化即报错。
    */
    fn requireInitialized(&self, action: &str) -> result<&Path> {
        match &self.targetPath {
            Some(path) => Ok(path.as_path()),
            None => Err(error::illegalStateOf(format!(
                "{action} 需要已初始化的 repo , 但 repo {} 尚未 init(targetPath)",
                self.repoId
            ))),
        }
    }

    /* 职责实现 :
        **用例七：维护本 repo 记录的路径可达状态**。
        一，探测：目标还在不在，我们还能不能读它；
        二，比对：把探测到的与自身记录的 pathStatus 比一比；
        三，记下：把新结论写进自己的 pathStatus，并交出变化方向。
    */
    pub fn maintPathStatus(&mut self) -> result<pathStatusChange> {
        let target = self
            .requireInitialized("maintainRepoPathStatus")?
            .to_path_buf();
        let probedNow = if target.exists() && posix::isReadable(&target) {
            pathStatus::reachable
        } else {
            pathStatus::unreachable
        };
        let recordedBefore = self.pathStatus;
        self.pathStatus = probedNow;
        log::debug!(
            "repo 路径状态探测: repoId={}, from={:?}, to={:?}",
            self.repoId,
            recordedBefore,
            probedNow
        );
        if recordedBefore == probedNow {
            return Ok(pathStatusChange::unchanged);
        }
        let change = if probedNow == pathStatus::unreachable {
            pathStatusChange::becameUnreachable
        } else {
            pathStatusChange::recoveredReachable
        };
        log::info!(
            "repo 路径状态变化: repoId={}, from={:?}, to={:?}, change={change:?}",
            self.repoId,
            recordedBefore,
            probedNow
        );
        Ok(change)
    }

    /* 职责实现 :
        取得本 Repo 名下全部 version 的 id。
    */
    pub fn getVersionIds(&self) -> &[i64] {
        &self.versionIds
    }

    /* 职责实现 :
        装载当前引用集合与历史身份集合，供"清理无头 chunk"判定使用。
        chunksWaitingDlt 初始为空；包级私有：只由 Mapper 的装配路径调用。
    */
    pub(crate) fn attachChunkFacts(
        &mut self,
        chunkHashsOfRepo: HashSet<String>,
        chunkHashOfRepoHistory: HashSet<String>,
    ) {
        self.chunkHashsOfRepo = chunkHashsOfRepo;
        self.chunkHashOfRepoHistory = chunkHashOfRepoHistory;
        self.chunksWaitingDlt.clear();
        self.chunkFactsLoaded = true;
    }

    /* 职责实现 :
        **扫出本 repo 的无头 chunk**，记进 chunksWaitingDlt。
        判据：在 chunkHashOfRepoHistory 中存在、但 chunkHashsOfRepo 中不存在。
        它只扫，不删；真正剔除的是 Mapper 与 ChunkManager 的 saveForCleanHeadLessChunk。
    */
    pub fn cleanHeadlessChunk(&mut self) -> result<usize> {
        self.requireChunkFactsLoaded("清理无头 chunk")?;
        log::debug!(
            "repo 无头 chunk 判定开始: repoId={}, current={}, history={}",
            self.repoId,
            self.chunkHashsOfRepo.len(),
            self.chunkHashOfRepoHistory.len()
        );
        let waiting: HashSet<String> = self
            .chunkHashOfRepoHistory
            .iter()
            .filter(|chunkHash| !self.chunkHashsOfRepo.contains(*chunkHash))
            .cloned()
            .collect();
        let count = waiting.len();
        self.chunksWaitingDlt = waiting;
        log::info!(
            "repo 无头 chunk 判定完成: repoId={}, chunksWaitingDlt={count}",
            self.repoId
        );
        Ok(count)
    }

    /* 职责实现 :
        交出本仓库当前仍在引用的 chunkHash 集合。
    */
    pub fn getChunkHashsOfRepo(&self) -> &HashSet<String> {
        &self.chunkHashsOfRepo
    }

    /* 职责实现 :
        交出本仓库历史身份识别表中的 chunkHash 集合。
    */
    pub fn getChunkHashOfRepoHistory(&self) -> &HashSet<String> {
        &self.chunkHashOfRepoHistory
    }

    /* 职责实现 :
        交出本次扫出的待删除 chunkHash 集合；尚未清理或初始时为空集合。
    */
    pub fn getChunksWaitingDlt(&self) -> &HashSet<String> {
        &self.chunksWaitingDlt
    }

    /* 职责实现 :
        校验两份 chunkHash 集合确实已被装载；让误用当场炸。
    */
    fn requireChunkFactsLoaded(&self, action: &str) -> result<()> {
        if !self.chunkFactsLoaded {
            return Err(error::illegalStateOf(format!(
                "{action} 需要先装载 chunkHashsOfRepo 与 chunkHashOfRepoHistory : 本 Repo 不是由 Mapper.getRepoForCleanChunk 装载的 . 若放任它在空集合上比对 , 会把全部历史 chunk 都判成无头 ."
            )));
        }
        Ok(())
    }
}
