// 组件释意 :
//    **一次版本对比的全部产出** .
//    它把"两版之间到底差在哪"分作三块 , 口径互不重叠 :
//        一 , **files** —— 每个文件发生的那一件事 ( 新增 / 删除 / 移动 / 内容变 / 属性变 ) ;
//            配对的唯一主键是 intnlFileId .
//        二 , **folders** —— 文件夹路径的出现与消失 , **仅此两种** ,
//            不管迁移、不管属性变化 .
//        三 , **summary / chunkDelta** —— 两笔总账 .
//    原话 : "重点在显示文件的变化" ;
//           "intnlFileId 相同的文件认为是同一个文件" ;
//           "cmpDiff 不应该管文件夹的迁移和任何变化" .
//
//    **为什么以身份而不是路径为主键** :
//    "同一个文件的后来者"这件事只有身份答得出 ;
//    以路径为主键时 , 一次搬家会长成"删了一个 , 又加了一个" —
//    与真的删一个加一个毫无区别 . 以身份为键 , 搬家就是同一条记录的路径属性 ,
//    而真的删增就是两条记录 .
//    文件没有身份 ( 未完成身份识别 ) 时 , 才退回按路径配对 , 并在 notes 里写明 .
//
// 影射的数据 :
//    一 , **repoId** : 两版共属的 repo ( 对比要求同仓 , 见 VersionDiffEngine ) .
//    二 , **before / after** : 参与对比的两份 VersionVO , 原样留一份供调用方取用 .
//    三 , **summary / chunkDelta** : 两笔总账 .
//    四 , **files / folders** : 两块明细 .
//    五 , **notes** : 对比过程中退化或存疑之处 , 一句话一条 .
//        例如"某一侧缺少历史内部身份 , 部分文件退回按路径配对" ;
//             "某个身份被多个路径复用 , 配对只是就近 , 不代表真实归属" ;
//             "内容是否相同无法按指纹验证 , 已降级按大小与修改时刻判断" .
//        它存在的理由 : 让"答不准的差别"不被静悄悄地当成"没有差别" .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 .
//
// 职责和边界 :
//    1. 只承载数据 . 计算全在 VersionDiffEngine .
//    2. 列表次序确定 : 一律按路径排序 , 便于稳定呈现与测试 .
//    3. 边界 : 不格式化 , 不输出 , 不写库 , 不改任何一版 .
//
// 一致性 :
//    竞写 : 不存在 ( 不可变 ) .
//    原子性 : 构造一次即成定格 ;
//           但两份 VO 是两次查询的结果 , 未必同一瞬间 ( 见 VersionVO 的一致性 ) .

use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::versionDiffEngine::others::chunkDelta;
use crate::module::Core::domain::versionDiffEngine::others::diffSummary;
use crate::module::Core::domain::versionDiffEngine::others::fileDiff;
use crate::module::Core::domain::versionDiffEngine::others::folderDiff;

/* 组件释意 :
    **一次版本对比的全部产出**。
    它把"两版之间到底差在哪"分作三块，口径互不重叠：
        一，**files** —— 每个文件发生的那一件事；
        二，**folders** —— 文件夹路径的出现与消失，**仅此两种**；
        三，**summary / chunkDelta** —— 两笔总账。

    以身份而不是路径为主键：搬家就是同一条记录的路径属性，真的删增就是两条记录。
*/
#[derive(Debug, Clone)]
pub struct versionDiff {
    pub repoId: i64,
    pub before: versionVO,
    pub after: versionVO,
    pub summary: diffSummary,
    pub chunkDelta: chunkDelta,
    pub files: Vec<fileDiff>,
    pub folders: Vec<folderDiff>,
    pub notes: Vec<String>,
}

impl versionDiff {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        repoId: i64,
        before: versionVO,
        after: versionVO,
        summary: diffSummary,
        chunkDelta: chunkDelta,
        files: Vec<fileDiff>,
        folders: Vec<folderDiff>,
        notes: Vec<String>,
    ) -> Self {
        Self {
            repoId,
            before,
            after,
            summary,
            chunkDelta,
            files,
            folders,
            notes,
        }
    }
}
