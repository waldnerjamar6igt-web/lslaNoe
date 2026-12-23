// 组件释意 :
//    **一个文件在两版之间发生的那一件事** , 一条记录一件事 .
//    原话 : "重点在显示文件的变化 , intnlFileId 相同的文件认为是同一个文件 ,
//            要能表明其 路径移动 , 重新命名 , 出现内容改变 , 和 删除 消失 , 新增等 操作" .
//
//    **配对的唯一主键是 intnlFileId** :
//    两版身份相同 → 同一个文件 , 于是"路径变了没有"与"内容变了没有"分别回答 ;
//    身份只在一侧 → 那个文件被删了 , 或新出现 .
//    **故同一个路径上换了身份 , 会得到两条记录 ( 一条删 、一条增 )** :
//    按本类的口径 , 那不是"同一个文件被改写" , 而是"一个文件消失了 , 另一个来了" .
//
// 影射的数据 :
//    一 , **operation** : 发生的是哪一种操作 , 见 FileOperation .
//    二 , **path** : 结论落在的路径 —— 新增 / 内容变 : 后一版路径 ;
//        删除 : 前一版路径 ; 移动 : **后一版 ( 新 ) 路径** .
//    三 , **previousPath** : 仅移动时有值 , 是前一版 ( 旧 ) 路径 ; 其余为 null .
//    四 , **moveKind** : 仅移动时有值 , 是"改名"还是"换了目录" , 见 MoveKind .
//    五 , **contentChanged** : 内容是否也变了 .
//        对移动 : 它在回答"搬家的同时改了内容没有" ;
//        对其它操作 : 恒为 false ( 新增 / 删除无所谓"变" , 内容变本身就是一个操作 ) .
//    六 , **intnlFileId** : 判定这是同一个文件所依据的身份 ; 身份缺失时有可能是 null .
//    七 , **before / after** : 两侧的 FileVO ; 缺失的一侧为 null .
//    八 , **content** : 内容差异明细 ; 两侧都在时才有 .
//    九 , **metadata** : 属性差异 ; 两侧都在时才有 .
//    十 , **explanation** : 一句中文结论 .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 , 构造后不可变 .
//
// 职责和边界 :
//    1. 只承载数据 ; 判定与措辞全在 versionDiffEngine 模块 .
//    2. **一条记录只讲一件事** : 搬家同时改了内容 , 也只出一条 ( operation = MOVED ,
//       contentChanged = true ) , 不拆成两条 , 因为那还是"同一个文件的一次搬家" .
//    3. 边界 : 不谈目录 , 不谈跨版本历史 , 不格式化 .
//
// 一致性 :
//    竞写 : 不存在 ( 不可变 ) .
//    原子性 : 构造一次即成定格 .
//
// 组件释意 :
//        一个文件在两版之间发生的那**一件事** .
//        它刻意不含"未变" —— 未变的文件不出记录 , 只进总账计数 .
//
//
// 职责和边界 :
//        1. 五种 ; 互斥 , 一条记录只取一个 .
//        2. **没有"被顶替"这一种** : 身份不同即不是同一个文件 ,
//           于是那个路径上会得到"一条删除 + 一条新增" .
//
//
// 一致性 :
//        竞写 : 不涉及 ( 枚举常量 ) .
//        原子性 : 不涉及 .
//
//
// 后一版有 , 前一版没有 ( 该身份此前不存在 ) .
//
// 前一版有 , 后一版没有 ( 该身份此后不存在 ) .
//
// 同一个身份 , **路径变了** . 内容变没变另见 contentChanged .
//           改名与换目录的区别见 MoveKind .
//
// 同一个身份 , 路径没变 , **内容变了** .
//
// 同一个身份 , 路径与内容都没变 , **只有属性变了** ( 权限 / 属主 / 属组 / 修改时刻 ) .
//
// 组件释意 :
//        移动的两种形态 , 由"路径里变的是哪一截"决定 :
//        目录不变而文件名变 → 改名 ; 文件名不变而目录变 → 换目录 .
//        **两种都变**时归入 RENAMED_AND_RELOCATED , 不硬塞进任何一个 .
//
//
// 职责和边界 :
//        1. 只描述路径的哪一截变了 , 不涉及原因 .
//        2. 边界 : 不认识目录树 , 也不推断目录搬家 ( 那不在本模块的范围内 ) .
//
//
// 一致性 :
//        竞写 : 不涉及 .
//        原子性 : 不涉及 .
//
//
// 同一个父目录 , 文件名变了 : 重命名 .
//
// 文件名没变 , 父目录变了 : 移动位置 .
//
// 文件名与父目录都变了 .

use std::path::PathBuf;

use crate::error::error;
use crate::error::result;
use crate::module::Core::applicationService::queryService::fileVO;
use crate::module::Core::domain::versionDiffEngine::others::contentChange;
use crate::module::Core::domain::versionDiffEngine::others::metadataChange;

/* 组件释意 :
    **一个文件在两版之间发生的那一件事**，一条记录一件事。
    **配对的唯一主键是 intnlFileId**：
    两版身份相同 → 同一个文件，于是"路径变了没有"与"内容变了没有"分别回答；
    身份只在一侧 → 那个文件被删了，或新出现。

    故同一个路径上换了身份，会得到两条记录（一条删、一条增）。
*/
#[derive(Debug, Clone)]
pub struct fileDiff {
    pub operation: fileOperation,
    pub path: PathBuf,
    pub previousPath: Option<PathBuf>,
    pub moveKind: Option<moveKind>,
    pub contentChanged: bool,
    pub intnlFileId: Option<i64>,
    pub before: Option<fileVO>,
    pub after: Option<fileVO>,
    pub content: Option<contentChange>,
    pub metadata: Vec<metadataChange>,
    pub explanation: String,
}

impl fileDiff {
    /* 职责实现 :
        构造一条文件结论。
        MOVED 必须带旧路径与移动种类；非 MOVED 不得带这两样。
    */
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        operation: fileOperation,
        path: PathBuf,
        previousPath: Option<PathBuf>,
        moveKind: Option<moveKind>,
        contentChanged: bool,
        intnlFileId: Option<i64>,
        before: Option<fileVO>,
        after: Option<fileVO>,
        content: Option<contentChange>,
        metadata: Vec<metadataChange>,
        explanation: String,
    ) -> result<Self> {
        if operation == fileOperation::moved {
            if previousPath.is_none() {
                return Err(error::illegalArgumentOf(
                    "previousPath ( 移动必须有旧路径 )",
                ));
            }
            if moveKind.is_none() {
                return Err(error::illegalArgumentOf(
                    "moveKind ( 移动必须说明是改名还是换目录 )",
                ));
            }
        } else if previousPath.is_some() || moveKind.is_some() {
            return Err(error::illegalArgumentOf(format!(
                "只有 MOVED 才带旧路径与移动种类 ; 本记录是 {operation:?}"
            )));
        }
        Ok(Self {
            operation,
            path,
            previousPath,
            moveKind,
            contentChanged,
            intnlFileId,
            before,
            after,
            content,
            metadata,
            explanation,
        })
    }
}

/* 组件释意 :
    一个文件在两版之间发生的那**一件事**。
    它刻意不含"未变" —— 未变的文件不出记录，只进总账计数。
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum fileOperation {
    /* 后一版有，前一版没有（该身份此前不存在）。 */
    added,
    /* 前一版有，后一版没有（该身份此后不存在）。 */
    removed,
    /* 同一个身份，**路径变了**。内容变没变另见 contentChanged。 */
    moved,
    /* 同一个身份，路径没变，**内容变了**。 */
    contentChanged,
    /* 同一个身份，路径与内容都没变，**只有属性变了**。 */
    metadataChanged,
}

/* 组件释意 :
    移动的两种形态，由"路径里变的是哪一截"决定：
    目录不变而文件名变 → 改名；文件名不变而目录变 → 换目录。
    两种都变时归入 RENAMED_AND_RELOCATED，不硬塞进任何一个。
*/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum moveKind {
    /* 同一个父目录，文件名变了：重命名。 */
    renamed,
    /* 文件名没变，父目录变了：移动位置。 */
    relocated,
    /* 文件名与父目录都变了。 */
    renamedAndRelocated,
}
