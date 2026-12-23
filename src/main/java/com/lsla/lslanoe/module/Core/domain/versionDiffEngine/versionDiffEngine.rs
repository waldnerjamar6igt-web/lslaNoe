// 组件释意 :
//    **版本对比的函数类** .
//    它只有一个用途 : 把两份 VersionVO 变成一份 VersionDiff .
//    原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用 , 不提供状态和数据存储" .
//    故 : 构造器私有 , 类 final , 全部方法 static , 一个字段也没有 .
//
// 影射的数据 :
//    无 . 它不持有任何数据 —— 输入是参数 , 输出是返回值 ,
//    中间状态只活在一次调用自己的栈上 .
//
// 拥有的状态 :
//    无 . 连一个 static 字段都没有 ( 唯一的常量是"最多报几个差异下标" ) .
//
// 职责和边界 :
//    1. **只比对 , 不取数** : 它不认识 Mapper , 不知道 Version 怎么装载 ,
//       拿到的就是两份已经装齐的 VO .
//    2. **只读 VO , 不碰任何业务对象** : 不调用 File 或 Version 的任何方法 ,
//       故本类可以在任何地方随手调用 .
//    3. **判定全部在此** : 什么叫"同一个文件" , 什么叫"改名" ,
//       什么叫"内容变了" —— 判据都写在本类里 , 不下放给 VO .
//    4. **不管文件夹的迁移与属性** : 文件夹只按路径判"有 / 没有" .
//    5. 边界 : 不格式化 , 不打印 , 不写库 .
//
//    **它对备份与切分机制不作任何要求** :
//    本类是"两份 VO 之间"的纯函数 , 两个输入是既成事实 .
//    它**不假定** chunkHashList 是怎么切出来的 , 也**不假定** intnlFileId 是怎么定下来的 ;
//    那些是 Version 与 File 在备份时的事 , 本类一概不参与、不评判、不要求改变 .
//
//    **判定口径 ( 本类的全部知识 , 全部只针对入参数据 )** :
//    一 , **同一个文件** : 两版 intnlFileId 相同 , 即认定为同一个文件 .
//        这是主键 ; 路径只是它的一个属性 ( 路径变了 = 移动或改名 ) .
//        **身份不同 , 哪怕路径相同 , 也是两个文件** —— 于是得到"一条删除 + 一条新增" .
//    二 , **内容是否相同** : 比两块清单 ( chunkHashList ) 是否逐项一致 .
//        清单是内容指纹 : 同一份内容切两次得到同一张清单 , 故清单一致即视为内容一致 .
//        **指纹不可用时降级** : 若某一侧清单为空而大小非零 ( 没装内容 ) ,
//        改按 ( 大小 , 修改时刻 ) 判断 , 并在 ContentChange.basis 与 notes 里写明 .
//    三 , **移动还是改名** : 比新旧路径的两截 ——
//        父目录同而文件名变 → 改名 ; 文件名同而父目录变 → 移动 ;
//        两截都变 → 归入"改名且移动" , 不硬塞进任何一个 .
//    四 , **文件夹 : 只看路径在不在** .
//        两版都有的路径不出记录 ; 只在一侧有的 , 分别记"新增"与"删除" .
//        **不判目录的迁移** , 也不比目录的属性 .
//    五 , 身份缺失 ( null ) 的那些文件 , 才退回按路径配对 , 并写进 notes ——
//        宁可少说 , 不可猜错 .
//
// 一致性 :
//    竞写 : **不存在** . 本类无状态 , 不写任何共享数据 ,
//           同一组输入在任何线程上并发调用都得到相同结果 ( 纯函数 ) .
//    原子性 : 一次调用要么交出完整的 VersionDiff , 要么抛异常 ,
//           不会交出半份结论 .
//
// 清单比对时最多报出前几个不同位置的下标 , 免得差异列表过长 .
//
// 路径排序一律用它 , 使输出次序与平台无关且稳定 .
//
// 职责实现 :
//        **用例八 的核心** : 比对两份版本快照 , 交出全部差别 .
//
//
// 接口释意 :
//        输入前一版 ( before ) 与后一版 ( after ) 的 VersionVO ; 输出一份 VersionDiff .
//
//
// 接口职责 :
//        按三条主键次序做 :
//            一 , **按身份配对** ( 有身份的 ) : 同身份即同一个文件 ,
//                 再看路径变没变 ( 移动 / 改名 ) 、内容变没变 ;
//            二 , **按路径兜底** ( 身份缺失的 ) : 只在这些文件上退回路径配对 ;
//            三 , **按路径判文件夹** : 只判有 / 没有 .
//        最后算两笔总账 : 条数与字节 ( DiffSummary ) , 块层面的空间账 ( ChunkDelta ) .
//        **次序固定** : 先身份后路径 , 否则一次搬家会被先按路径认成"删一个加一个" .
//        原话 : "重点在显示文件的变化 , intnlFileId 相同的文件认为是同一个文件" .
//
//
// 一致性 :
//        竞写 : 无 ( 本类无状态 ) .
//        原子性 : 纯计算 , 要么全部完成 , 要么抛异常 .
//
//
// 同一版内路径必须唯一 : 否则"这个路径上是哪个文件"无从回答 ,
//           配对与呈现都会失真 —— 故宁可当场失败 .
//
// ---- 一 , 按身份配对 ----
//
// ---- 二 , 身份缺失的才按路径兜底 ----
//
// ---- 三 , 文件夹 : 只看路径在不在 ----
//
// 职责实现 :
//        把同一个身份在两侧的文件配成对 , 逐个产出结论 ; 配剩的是删与增 .
//
//
// 接口职责 :
//        **配对次序固定** :
//            一 , 先认"路径完全没变"的那一对 —— 那是同一个文件原地演进 , 最没有歧义 ;
//            二 , 剩下的按路径排序依次配 —— 配上的就是"移动 / 改名" ;
//            三 , 还配不上的 , 前一版侧记删除 , 后一版侧记新增 .
//        身份被多个路径共用时 , 第二条只是就近配对 , 已在 notes 里声明 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 一 , 路径没变的先配 .
//
// 全同 : 不出记录 , 只计数
//
// 二 , 剩下的 : 路径变了 , 配上的都算移动 ( 改名 / 换目录 ) .
//
// 职责实现 :
//        身份缺失时 , 退回按路径配对 —— 只在这些文件上退 .
//
//
// 接口职责 :
//        同路径 → 按内容 / 属性比 ( 与身份无关的那部分结论仍然成立 ) ;
//        只在一侧 → 删 / 增 .
//        **不把身份缺失的文件与有身份的文件互相配对** :
//        那会凭空造出"搬家" .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        同一个文件、**路径没变** : 先比内容 , 再比属性 .
//
//
// 接口职责 :
//        一 , 内容不同 → CONTENT_CHANGED ;
//        二 , 内容相同而属性不同 → METADATA_CHANGED ;
//        三 , 全同 → **返回 null** ( 不出记录 , 由调用方计入 unchanged ) .
//        本条与身份无关 : 身份只决定"是不是同一个文件" ,
//        一旦认定是同路径的同一个文件 , 剩下的就是内容与属性 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        同一个文件、**路径变了** : 判是改名还是移动 , 并看内容是否同时变了 .
//
//
// 接口职责 :
//        路径两截各比一次 : 父目录同而文件名变 → 改名 ;
//        文件名同而父目录变 → 移动 ; 两截都变 → 改名且移动 .
//        内容是否变 , 与原地演进用同一套判据 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        造一条"新增"的记录 .
//
//
// 接口职责 :
//        新增的文件只有后一版那一份数据 ; 身份可能是 null ( 未完成识别 ) .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        造一条"删除消失"的记录 .
//
//
// 接口职责 :
//        删除的文件只有前一版那一份数据 ; 身份可能是 null .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        比对两个文件的**内容** .
//
//
// 接口职责 :
//        一 , 依据优先用块清单 ( 逐项比对 , 最精确 ) ;
//        二 , 清单不可用时**降级**为 大小 + 修改时刻 , 并记进 notes ;
//        三 , 无论哪种依据 , 都同时给出集合账与位置账 .
//        **不可验证时不得声称"未变"** : 那等于替备份机制假设"空清单就代表空内容" .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        比对两个文件的**属性** .
//
//
// 接口职责 :
//        四项 : 修改时刻 , 权限位 , 属主 , 属组 .
//        **大小不在此列** : 大小是内容的事 , 见 ContentChange.sizeChanged .
//        只报真的变了的项 , 未变的不占位置 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        比对两棵目录树 —— **只判路径在不在** .
//
//
// 接口职责 :
//        先各自摊平成"路径 → 节点" , 再求路径并集 :
//        只在前一版 → REMOVED ; 只在后一版 → ADDED ; 两版都有 → **不出记录** .
//        **不判迁移** ( 目录没有身份 ) , **不比属性** ( 那不属于本用例呈现的差异 ) .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 两版都有 : 不出记录 .
//
// 职责实现 :
//        算文件的条数与字节总账 .
//
//
// 接口职责 :
//        条数按 FileDiff.operation 分类累加 , **互不重叠** ;
//        搬家即使同时改了内容也只计入 moved .
//        字节三栏 : 新增 ( 后一版大小 ) / 可回收 ( 前一版大小 ) / 改写 ( 后一版大小 ) ;
//        **搬家不计入三栏** —— 它的内容大多本来就已在库里 , 算进来会虚报新存量 .
//        unchanged 是"两版都在且全同"的文件数 , 由配对时累计 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 职责实现 :
//        算两版在 chunk 层面的账 .
//
//
// 接口职责 :
//        把每一版所有文件的 chunk 哈希汇总去重 , 再求交与差 .
//        恒等式 chunksAfter = shared + onlyInAfter 由此自然成立 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// ---- 小工具 : 全部无状态 ----
//
// 职责实现 :
//        校验同一版内没有两个文件占同一个相对路径 .
//
//
// 接口职责 :
//        **报错而非静默合并** : 路径重复意味着这份快照本身自相矛盾 ,
//        继续比对只会给出"看起来像"的结论 .
//
//
// 一致性 :
//        竞写 : 无 . 纯函数 .
//        原子性 : 无 .
//
//
// 取走 ( 并从列表里移除 ) 路径相同的那一个 ; 没有则 null .
//
// 组件释意 :
//        一次调用自己的工作台 : 收结论 , 收说明 , 数"未变"的条数 .
//        **它不是引擎的状态** : 每次 cmpDiff 现造一个 , 调用结束即丢 .
//        之所以要有它 , 是因为"未变"不产出记录 —— 而总账又需要这个数 ,
//        故只能在一处累计 .
//
//
// 拥有的状态 :
//        files : 已产出的结论 ; notes : 降级与存疑说明 ; unchanged : 未变文件计数 .
//
//
// 职责和边界 :
//        1. 只在 cmpDiff 的一次调用内存在 , 不跨线程 , 不跨调用 .
//        2. 边界 : 不含任何判定逻辑 .
//
//
// 一致性 :
//        竞写 : 不存在 —— 它从不离开创建它的那次调用的栈 .
//        原子性 : 不涉及 .
//

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::error::error;
use crate::error::result;
use crate::module::Core::applicationService::queryService::fileVO;
use crate::module::Core::applicationService::queryService::folderNodeVO;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::versionDiffEngine::others::chunkDelta;
use crate::module::Core::domain::versionDiffEngine::others::contentBasis;
use crate::module::Core::domain::versionDiffEngine::others::contentChange;
use crate::module::Core::domain::versionDiffEngine::others::diffSummary;
use crate::module::Core::domain::versionDiffEngine::others::fileDiff;
use crate::module::Core::domain::versionDiffEngine::others::fileOperation;
use crate::module::Core::domain::versionDiffEngine::others::folderChangeKind;
use crate::module::Core::domain::versionDiffEngine::others::folderDiff;
use crate::module::Core::domain::versionDiffEngine::others::metadataChange;
use crate::module::Core::domain::versionDiffEngine::others::moveKind;
use crate::module::Core::domain::versionDiffEngine::others::versionDiff;
use crate::module::Core::Infru::system::pathUtil::javaFileName;
use crate::module::Core::Infru::system::pathUtil::javaParent;
use crate::module::Core::Infru::system::pathUtil::pathSortKey;
use crate::module::Core::Infru::system::pathUtil::pathText as pathTextRaw;
use crate::module::Core::Infru::system::posix;
use crate::module::Core::Infru::system::time::instantToString;

/* 组件释意 :
    **版本对比的函数类**。
    它只有一个用途：把两份 VersionVO 变成一份 VersionDiff。
    构造器私有，类 final，全部方法 static，一个字段也没有。

    判定口径：
        一，**同一个文件**：两版 intnlFileId 相同，即认定为同一个文件。
        二，**内容是否相同**：比两块清单（chunkHashList）是否逐项一致；
            指纹不可用时降级按（大小，修改时刻）判断，并写明。
        三，**移动还是改名**：比新旧路径的两截。
        四，**文件夹：只看路径在不在**。
        五，身份缺失的文件才退回按路径配对，并写进 notes。
*/
pub struct versionDiffEngine;

const maxReportedChunkIndexes: usize = 20;

/* 组件释意 :
    一次调用自己的工作台：收结论，收说明，数"未变"的条数。
    它不是引擎的状态：每次 cmpDiff 现造一个，调用结束即丢。
*/
struct tally {
    files: Vec<fileDiff>,
    notes: Vec<String>,
    unchanged: i32,
}

impl tally {
    fn new() -> Self {
        Self {
            files: Vec::new(),
            notes: Vec::new(),
            unchanged: 0,
        }
    }
}

impl versionDiffEngine {
    /* 职责实现 :
        **用例八 的核心**：比对两份版本快照，交出全部差别。
        次序固定：先按身份配对，再按路径兜底（身份缺失的），最后按路径判文件夹。
    */
    pub fn cmpDiff(before: &versionVO, after: &versionVO) -> result<versionDiff> {
        if before.repoId != after.repoId {
            return Err(error::illegalArgumentOf(format!(
                "两个版本不属于同一个 repo : {} 与 {} ; 跨仓库的文件身份不可比 , 故拒绝比对",
                before.repoId, after.repoId
            )));
        }

        let mut tally = tally::new();

        /* 同一版内路径必须唯一：否则户型失真 —— 宁可当场失败。 */
        Self::requireUniquePaths(before)?;
        Self::requireUniquePaths(after)?;

        /* ---- 一，按身份配对 ---- */
        let byIdentityBefore = Self::indexByIdentity(before);
        let byIdentityAfter = Self::indexByIdentity(after);

        let mut identities: BTreeSet<i64> = BTreeSet::new();
        identities.extend(byIdentityBefore.keys().copied());
        identities.extend(byIdentityAfter.keys().copied());

        for identity in identities {
            let bs =
                Self::sortedByPath(byIdentityBefore.get(&identity).cloned().unwrap_or_default());
            let asFiles =
                Self::sortedByPath(byIdentityAfter.get(&identity).cloned().unwrap_or_default());
            if bs.len() > 1 || asFiles.len() > 1 {
                tally.notes.push(format!(
                    "内部身份 #{identity} 在某一侧被 {} 个路径共用 ( 内容相同所致 ) , 配对只是按路径就近 , 不代表哪一对才是真实的那次移动 .",
                    bs.len().max(asFiles.len())
                ));
            }
            Self::pairByIdentity(identity, bs, asFiles, &mut tally)?;
        }

        /* ---- 二，身份缺失的才按路径兜底 ---- */
        let withoutIdentityBefore = Self::filesWithoutIdentity(before);
        let withoutIdentityAfter = Self::filesWithoutIdentity(after);
        if !withoutIdentityBefore.is_empty() || !withoutIdentityAfter.is_empty() {
            tally.notes.push(format!(
                "有 {} 个文件缺少历史内部身份 , 它们退回按路径配对 ; 同一路径换了身份的情况在其中无法判出 .",
                withoutIdentityBefore.len() + withoutIdentityAfter.len()
            ));
            Self::pairByPath(withoutIdentityBefore, withoutIdentityAfter, &mut tally)?;
        }

        /* ---- 三，文件夹：只看路径在不在 ---- */
        let beforeFolders = Self::flattenFolders(before.folderStructure.as_ref());
        let afterFolders = Self::flattenFolders(after.folderStructure.as_ref());
        let folders = Self::diffFolders(&beforeFolders, &afterFolders);

        tally
            .files
            .sort_by(|a, b| pathSortKey(&a.path).cmp(&pathSortKey(&b.path)));

        let summary = Self::summarize(&tally)?;
        let chunkDelta = Self::chunkDelta(before, after);
        Ok(versionDiff::new(
            before.repoId,
            before.clone(),
            after.clone(),
            summary,
            chunkDelta,
            tally.files,
            folders,
            tally.notes,
        ))
    }

    /* 职责实现 :
        把同一个身份在两侧的文件配成对，逐个产出结论；配剩的是删与增。
        配对次序固定：
            一，先认"路径完全没变"的那一对；
            二，剩下的按路径排序依次配 —— 配上的就是移动 / 改名；
            三，还配不上的，前一版侧记删除，后一版侧记新增。
    */
    fn pairByIdentity(
        identity: i64,
        bs: Vec<fileVO>,
        asFiles: Vec<fileVO>,
        tally: &mut tally,
    ) -> result<()> {
        let mut leftBefore: Vec<fileVO> = Vec::new();
        let mut leftAfter: Vec<fileVO> = asFiles;

        /* 一，路径没变的先配。 */
        for b in bs {
            match Self::takeByPath(&mut leftAfter, &b.relativePath) {
                Some(samePath) => {
                    match Self::samePathOrNone(Some(identity), &b, &samePath, &mut tally.notes)? {
                        Some(diff) => tally.files.push(diff),
                        None => tally.unchanged += 1, /* 全同：不出记录，只计数 */
                    }
                }
                None => leftBefore.push(b),
            }
        }

        /* 二，剩下的：路径变了，配上的都算移动（改名 / 换目录）。 */
        let paired = leftBefore.len().min(leftAfter.len());
        for i in 0..paired {
            let diff = Self::moved(
                Some(identity),
                &leftBefore[i],
                &leftAfter[i],
                &mut tally.notes,
            )?;
            tally.files.push(diff);
        }
        for b in leftBefore.into_iter().skip(paired) {
            tally.files.push(Self::removed(&b)?);
        }
        for a in leftAfter.into_iter().skip(paired) {
            tally.files.push(Self::added(&a)?);
        }
        Ok(())
    }

    /* 职责实现 :
        身份缺失时，退回按路径配对 —— 只在这些文件上退。
        不把身份缺失的文件与有身份的文件互相配对。
    */
    fn pairByPath(before: Vec<fileVO>, after: Vec<fileVO>, tally: &mut tally) -> result<()> {
        let mut afterByPath: BTreeMap<std::path::PathBuf, fileVO> = BTreeMap::new();
        for a in Self::sortedByPath(after) {
            afterByPath.insert(a.relativePath.clone(), a);
        }
        for b in Self::sortedByPath(before) {
            match afterByPath.remove(&b.relativePath) {
                None => tally.files.push(Self::removed(&b)?),
                Some(a) => match Self::samePathOrNone(None, &b, &a, &mut tally.notes)? {
                    Some(diff) => tally.files.push(diff),
                    None => tally.unchanged += 1,
                },
            }
        }
        for (_, a) in afterByPath {
            tally.files.push(Self::added(&a)?);
        }
        Ok(())
    }

    /* 职责实现 :
        同一个文件、**路径没变**：先比内容，再比属性。
        内容不同 → CONTENT_CHANGED；内容相同而属性不同 → METADATA_CHANGED；
        全同 → 返回 None（不出记录，由调用方计入 unchanged）。
    */
    fn samePathOrNone(
        identity: Option<i64>,
        b: &fileVO,
        a: &fileVO,
        notes: &mut Vec<String>,
    ) -> result<Option<fileDiff>> {
        let content = Self::contentChange(b, a, notes);
        let metadata = Self::metadataChanges(b, a);

        if !content.equal {
            let explanation = format!(
                "内容改变 ( 内部身份 #{} ) : 新增 {} 块 , 消失 {} 块 , 复用 {} 块 ; 大小 {} → {} 字节",
                Self::idText(identity),
                content.onlyInAfter,
                content.onlyInBefore,
                content.sharedChunks,
                content.sizeBefore,
                content.sizeAfter
            );
            let diff = fileDiff::new(
                fileOperation::contentChanged,
                a.relativePath.clone(),
                None,
                None,
                true,
                identity,
                Some(b.clone()),
                Some(a.clone()),
                Some(content),
                metadata,
                explanation,
            )?;
            return Ok(Some(diff));
        }
        if !metadata.is_empty() {
            let explanation = format!(
                "内容未变 ; 仅属性变化 : {}",
                Self::metadataSummary(&metadata)
            );
            let diff = fileDiff::new(
                fileOperation::metadataChanged,
                a.relativePath.clone(),
                None,
                None,
                false,
                identity,
                Some(b.clone()),
                Some(a.clone()),
                Some(content),
                metadata,
                explanation,
            )?;
            return Ok(Some(diff));
        }
        Ok(None)
    }

    /* 职责实现 :
        同一个文件、**路径变了**：判是改名还是移动，并看内容是否同时变了。
    */
    fn moved(
        identity: Option<i64>,
        b: &fileVO,
        a: &fileVO,
        notes: &mut Vec<String>,
    ) -> result<fileDiff> {
        let from = b.relativePath.clone();
        let to = a.relativePath.clone();

        let moveKind = if javaFileName(&from) == javaFileName(&to) {
            moveKind::relocated
        } else if javaParent(&from) == javaParent(&to) {
            moveKind::renamed
        } else {
            moveKind::renamedAndRelocated
        };

        let content = Self::contentChange(b, a, notes);
        let what = match moveKind {
            moveKind::renamed => "重命名",
            moveKind::relocated => "路径移动",
            moveKind::renamedAndRelocated => "重命名并移动",
        };
        let explanation = format!(
            "{what} ( 内部身份 #{} ) : {} → {}{}",
            Self::idText(identity),
            Self::pathText(&from),
            Self::pathText(&to),
            if content.equal {
                " , 内容未变"
            } else {
                " , 且内容同时改变"
            }
        );
        fileDiff::new(
            fileOperation::moved,
            to,
            Some(from),
            Some(moveKind),
            !content.equal,
            identity,
            Some(b.clone()),
            Some(a.clone()),
            Some(content),
            Self::metadataChanges(b, a),
            explanation,
        )
    }

    /* 职责实现 :
        造一条"新增"的记录。
    */
    fn added(a: &fileVO) -> result<fileDiff> {
        let explanation = format!(
            "新增 : {} 字节 / {} 块{}",
            a.size,
            a.chunkHashList.len(),
            a.intnlFileId
                .map(|id| format!(" , 内部身份 #{id}"))
                .unwrap_or_default()
        );
        fileDiff::new(
            fileOperation::added,
            a.relativePath.clone(),
            None,
            None,
            false,
            a.intnlFileId,
            None,
            Some(a.clone()),
            None,
            Vec::new(),
            explanation,
        )
    }

    /* 职责实现 :
        造一条"删除消失"的记录。
    */
    fn removed(b: &fileVO) -> result<fileDiff> {
        let explanation = format!(
            "删除消失 : {} 字节 / {} 块{}",
            b.size,
            b.chunkHashList.len(),
            b.intnlFileId
                .map(|id| format!(" , 内部身份 #{id}"))
                .unwrap_or_default()
        );
        fileDiff::new(
            fileOperation::removed,
            b.relativePath.clone(),
            None,
            None,
            false,
            b.intnlFileId,
            Some(b.clone()),
            None,
            None,
            Vec::new(),
            explanation,
        )
    }

    /* 职责实现 :
        比对两个文件的**内容**。
        一，依据优先用块清单（逐项比对，最精确）；
        二，清单不可用时**降级**为 大小 + 修改时刻，并记进 notes；
        三，无论哪种依据，都同时给出集合账与位置账。
        **不可验证时不得声称"未变"**。
    */
    fn contentChange(b: &fileVO, a: &fileVO, notes: &mut Vec<String>) -> contentChange {
        let beforeHashes = &b.chunkHashList;
        let afterHashes = &a.chunkHashList;

        let fingerprintsUsable =
            !(beforeHashes.is_empty() && b.size > 0 || afterHashes.is_empty() && a.size > 0);

        let (equal, basis) = if fingerprintsUsable {
            (beforeHashes == afterHashes, contentBasis::chunkHashes)
        } else {
            notes.push(format!(
                "路径 {} 有一侧没装 chunk 顺序表 ( 清单为空但大小非零 ) , 内容改按 大小 + 修改时刻 判断 —— 精度低于逐块比对 .",
                Self::pathText(&b.relativePath)
            ));
            (
                b.size == a.size && b.lastModifiedTime == a.lastModifiedTime,
                contentBasis::sizeAndMtime,
            )
        };

        let beforeSet: BTreeSet<&String> = beforeHashes.iter().collect();
        let afterSet: BTreeSet<&String> = afterHashes.iter().collect();
        let shared = beforeSet.iter().filter(|h| afterSet.contains(*h)).count() as i32;

        let maxLen = beforeHashes.len().max(afterHashes.len());
        let mut changed: i32 = 0;
        let mut firstIndexes: Vec<i32> = Vec::new();
        for i in 0..maxLen {
            let x = beforeHashes.get(i);
            let y = afterHashes.get(i);
            if x != y {
                changed += 1;
                if firstIndexes.len() < maxReportedChunkIndexes {
                    firstIndexes.push(i as i32);
                }
            }
        }

        contentChange::new(
            equal,
            basis,
            b.size != a.size,
            b.size,
            a.size,
            beforeHashes.len() as i32,
            afterHashes.len() as i32,
            shared,
            beforeSet.len() as i32 - shared,
            afterSet.len() as i32 - shared,
            changed,
            firstIndexes,
        )
    }

    /* 职责实现 :
        比对两个文件的**属性**：修改时刻，权限位，属主，属组。
        大小不在此列（大小是内容的事）。
    */
    fn metadataChanges(b: &fileVO, a: &fileVO) -> Vec<metadataChange> {
        let mut changes: Vec<metadataChange> = Vec::new();
        if b.lastModifiedTime != a.lastModifiedTime {
            changes.push(metadataChange::new(
                "lastModifiedTime",
                Some(instantToString(b.lastModifiedTime)),
                Some(instantToString(a.lastModifiedTime)),
            ));
        }
        let permsBefore = posix::permissionsText(&b.permissions);
        let permsAfter = posix::permissionsText(&a.permissions);
        if permsBefore != permsAfter {
            changes.push(metadataChange::new(
                "permissions",
                Some(permsBefore),
                Some(permsAfter),
            ));
        }
        if b.owner != a.owner {
            changes.push(metadataChange::new(
                "owner",
                b.owner.clone(),
                a.owner.clone(),
            ));
        }
        if b.group != a.group {
            changes.push(metadataChange::new(
                "group",
                b.group.clone(),
                a.group.clone(),
            ));
        }
        changes
    }

    /* 职责实现 :
        比对两棵目录树 —— **只判路径在不在**。
        先各自摊平成"路径 → 节点"，再求路径并集：
        只在前一版 → REMOVED；只在后一版 → ADDED；两版都有 → 不出记录。
    */
    fn diffFolders(
        beforeFolders: &BTreeMap<std::path::PathBuf, folderNodeVO>,
        afterFolders: &BTreeMap<std::path::PathBuf, folderNodeVO>,
    ) -> Vec<folderDiff> {
        let mut out: Vec<folderDiff> = Vec::new();
        let mut allPaths: BTreeSet<std::path::PathBuf> = BTreeSet::new();
        allPaths.extend(beforeFolders.keys().cloned());
        allPaths.extend(afterFolders.keys().cloned());
        let mut sortedPaths: Vec<std::path::PathBuf> = allPaths.into_iter().collect();
        sortedPaths.sort_by_key(|x| pathSortKey(x));

        for path in sortedPaths {
            let b = beforeFolders.get(&path);
            let a = afterFolders.get(&path);
            match (b, a) {
                (None, Some(node)) => {
                    out.push(folderDiff::new(path, folderChangeKind::added, node.clone()));
                }
                (Some(node), None) => {
                    out.push(folderDiff::new(
                        path,
                        folderChangeKind::removed,
                        node.clone(),
                    ));
                }
                (Some(_), Some(_)) => { /* 两版都有：不出记录。 */ }
                (None, None) => {}
            }
        }
        out
    }

    /* 职责实现 :
        算文件的条数与字节总账。
        条数按 FileDiff.operation 分类累加，**互不重叠**；
        字节三栏：新增 / 可回收 / 改写；**搬家不计入三栏**。
    */
    fn summarize(tally: &tally) -> result<diffSummary> {
        let mut added: i32 = 0;
        let mut removed: i32 = 0;
        let mut moved: i32 = 0;
        let mut renamed: i32 = 0;
        let mut relocated: i32 = 0;
        let mut contentChanged: i32 = 0;
        let mut metadataChanged: i32 = 0;
        let mut bytesAdded: i64 = 0;
        let mut bytesRemoved: i64 = 0;
        let mut bytesModified: i64 = 0;

        for f in &tally.files {
            match f.operation {
                fileOperation::added => {
                    added += 1;
                    bytesAdded += f.after.as_ref().expect("新增带后一版").size;
                }
                fileOperation::removed => {
                    removed += 1;
                    bytesRemoved += f.before.as_ref().expect("删除带前一版").size;
                }
                fileOperation::moved => {
                    moved += 1;
                    match f.moveKind {
                        Some(moveKind::renamed) => renamed += 1,
                        Some(moveKind::relocated) => relocated += 1,
                        _ => {}
                    }
                }
                fileOperation::contentChanged => {
                    contentChanged += 1;
                    bytesModified += f.after.as_ref().expect("内容变带后一版").size;
                }
                fileOperation::metadataChanged => metadataChanged += 1,
            }
        }
        Ok(diffSummary::new(
            added,
            removed,
            moved,
            renamed,
            relocated,
            contentChanged,
            metadataChanged,
            tally.unchanged,
            bytesAdded,
            bytesRemoved,
            bytesModified,
        ))
    }

    /* 职责实现 :
        算两版在 chunk 层面的账：把每一版所有文件的 chunk 哈希汇总去重，再求交与差。
    */
    fn chunkDelta(before: &versionVO, after: &versionVO) -> chunkDelta {
        let beforeChunks = Self::allChunks(before);
        let afterChunks = Self::allChunks(after);
        let shared = beforeChunks
            .iter()
            .filter(|h| afterChunks.contains(*h))
            .count() as i32;
        chunkDelta::new(
            beforeChunks.len() as i32,
            afterChunks.len() as i32,
            shared,
            beforeChunks.len() as i32 - shared,
            afterChunks.len() as i32 - shared,
        )
    }

    /* 职责实现 :
        校验同一版内没有两个文件占同一个相对路径；路径重复即报错而非静默合并。
    */
    fn requireUniquePaths(vo: &versionVO) -> result<()> {
        let mut seen: BTreeSet<std::path::PathBuf> = BTreeSet::new();
        for f in &vo.files {
            if !seen.insert(f.relativePath.clone()) {
                return Err(error::illegalStateOf(format!(
                    "版本 {} 里出现重复路径: {}",
                    vo.versionId,
                    Self::pathText(&f.relativePath)
                )));
            }
        }
        Ok(())
    }

    fn indexByIdentity(vo: &versionVO) -> BTreeMap<i64, Vec<fileVO>> {
        let mut map: HashMap<i64, Vec<fileVO>> = HashMap::new();
        for f in &vo.files {
            if let Some(id) = f.intnlFileId {
                map.entry(id).or_default().push(f.clone());
            }
        }
        map.into_iter().collect()
    }

    fn filesWithoutIdentity(vo: &versionVO) -> Vec<fileVO> {
        vo.files
            .iter()
            .filter(|f| f.intnlFileId.is_none())
            .cloned()
            .collect()
    }

    fn sortedByPath(mut files: Vec<fileVO>) -> Vec<fileVO> {
        files.sort_by(|a, b| pathSortKey(&a.relativePath).cmp(&pathSortKey(&b.relativePath)));
        files
    }

    /* 取走（并从列表里移除）路径相同的那一个；没有则 None。 */
    fn takeByPath(candidates: &mut Vec<fileVO>, path: &std::path::Path) -> Option<fileVO> {
        let position = candidates
            .iter()
            .position(|f| f.relativePath.as_path() == path)?;
        Some(candidates.remove(position))
    }

    fn flattenFolders(root: Option<&folderNodeVO>) -> BTreeMap<std::path::PathBuf, folderNodeVO> {
        let mut map: BTreeMap<std::path::PathBuf, folderNodeVO> = BTreeMap::new();
        let Some(root) = root else {
            return map;
        };
        let mut stack: Vec<folderNodeVO> = vec![root.clone()];
        while let Some(node) = stack.pop() {
            map.insert(node.relativePath.clone(), node.clone());
            for child in &node.children {
                stack.push(child.clone());
            }
        }
        map
    }

    fn allChunks(vo: &versionVO) -> BTreeSet<String> {
        let mut all: BTreeSet<String> = BTreeSet::new();
        for f in &vo.files {
            all.extend(f.chunkHashList.iter().cloned());
        }
        all
    }

    fn metadataSummary(changes: &[metadataChange]) -> String {
        let mut out = String::new();
        for c in changes {
            if !out.is_empty() {
                out.push_str(" ; ");
            }
            out.push_str(&c.field);
            out.push(' ');
            out.push_str(c.before.as_deref().unwrap_or("null"));
            out.push_str(" → ");
            out.push_str(c.after.as_deref().unwrap_or("null"));
        }
        out
    }

    fn idText(id: Option<i64>) -> String {
        id.map(|v| v.to_string())
            .unwrap_or_else(|| "(未知)".to_string())
    }

    /* 对应引擎里的 pathText：空路径显示为 (根)。 */
    fn pathText(path: &std::path::Path) -> String {
        let s = pathTextRaw(path);
        if s.is_empty() {
            "(根)".to_string()
        } else {
            s
        }
    }
}
