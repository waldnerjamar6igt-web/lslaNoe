// 组件释意 :
//    **一个版本的只读全貌** , 供对比与呈现 .
//    它是 Version 在查询侧的 record 形态 , **不带行为** .
//    原话 : "versionVO 也是 record 数据体" ;
//           "VersionVO被载入了 fileVO 和 folderStructionVO" .
//
//    **它为什么装得下"全部差别"** :
//    一次版本对比要回答的三个问题 , 数据都在这份 VO 里 :
//        一 , **文件结构变了没有** → folderStructure ( 树 )
//        二 , **哪些文件来了 / 走了 / 换了位置** → files 的 relativePath 与 intnlFileId
//        三 , **内容变了没有** → files 的 chunkHashList 与 size
//    故对比不必回库 , 只在这两份 VO 之间做 .
//
// 影射的数据 :
//    一 , **repoId / versionId** : 身份 .
//    二 , **generateTime** : 该版本的备份时刻 .
//    三 , **targetPath** : 该版本守护的目标本体路径 .
//    四 , **files** : 该版本的全部文件 , 平的清单 ;
//        每个文件的 relativePath 声明它在树中的位置 .
//    五 , **folderStructure** : 文件夹结构的根节点 ( FolderNodeVO ) .
//        **单文件型 repo 下为 null** —— 与 Version 自身的形态判定一致 :
//        folderStructure 为 null 即"该版本只备份了一个文件" ,
//        此时 files 恰有一个元素 , 其 relativePath 为空路径 .
//    **装载量是 CONTENT 档** : 含每个文件的 chunk 顺序表 ,
//    否则无法回答"内容变了没有" .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 , 构造后不可变 .
//
// 职责和边界 :
//    1. **只承载数据** : 不比较 , 不遍历 , 不格式化 ,
//       也不替调用方判断"这是不是单文件型" ( 判据是 folderStructure == null ,
//       读法见字段说明 ) . 本类型里**没有任何方法** .
//    2. 不可变 : files 在构造时复制成不可变副本 .
//    3. 边界 : 不认识 Version 实例 , 不认识 Mapper , 不认识数据库 .
//    4. **它不是权威** : 是一次查询时刻的快照 , 查询之后库里的版本可能已变 .
//
// 一致性 :
//    竞写 : **不存在于本类型内部** ( 不可变 ) ;
//           但"这份快照与库中当前数据是否一致"是**读侧的陈旧问题** ,
//           而查询只读 , 陈旧不构成错误 , 只需在呈现时说明是哪个时刻的视图 .
//    原子性 : 构造一次即成定格 ; 两个版本各是一份独立快照 ,
//           故它们未必来自同一瞬间 —— 同一 repo 上若有备份在跑 ,
//           两份快照之间可能隔着一次写入 . 本阶段不处理 .

use std::path::PathBuf;

use crate::module::Core::applicationService::queryService::fileVO;
use crate::module::Core::applicationService::queryService::folderNodeVO;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    **一个版本的只读全貌**，供对比与呈现。
    它是 Version 在查询侧的 record 形态，**不带行为**。

    装载量是 CONTENT 档：含每个文件的 chunk 顺序表。
*/
#[derive(Debug, Clone)]
pub struct versionVO {
    pub repoId: i64,
    pub versionId: i64,
    pub generateTime: instant,
    pub targetPath: PathBuf,
    pub files: Vec<fileVO>,
    /* 文件夹结构的根节点；单文件型 repo 下为 None。 */
    pub folderStructure: Option<folderNodeVO>,
}

impl versionVO {
    pub fn new(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
        files: Vec<fileVO>,
        folderStructure: Option<folderNodeVO>,
    ) -> Self {
        Self {
            repoId,
            versionId,
            generateTime,
            targetPath,
            files,
            folderStructure,
        }
    }
}
