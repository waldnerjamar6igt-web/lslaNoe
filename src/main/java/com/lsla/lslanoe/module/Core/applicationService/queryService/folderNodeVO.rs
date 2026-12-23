// 组件释意 :
//    文件夹结构中的**一个节点** , 只读数据体 .
//    它是 FolderStructure 在查询 / 对比这一侧的 record 形态 , **不带行为** .
//    原话 : "folderStructionVO 是 folderStruction 的 record形式 , 是没有行为的 record数据体" .
//
//    **一个节点就是一层目录** : 它自己带这一层目录的属性 ,
//    子目录是它的 children . 整棵树由 VersionVO 的根节点代表 .
//
// 影射的数据 :
//    逐项照抄 FolderStructure :
//    一 , **relativePath** : 该目录相对备份目标根的位置 ; 根节点是空路径 .
//    二 , **lastModifiedTime** : 该目录的最后修改时刻 .
//    三 , **permissions** : POSIX 权限位 .
//    四 , **owner / group** : 属主与属组 .
//    五 , **children** : 子目录节点 , 保持原有次序 .
//    **不影射该目录下有哪些文件** : 文件是平的清单 ( VersionVO.files ) ,
//    每个文件用 relativePath 声明自己在树中的位置 ;
//    树形与文件清单是两份数据 , 不互相嵌套 .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 , 构造后不可变 .
//
// 职责和边界 :
//    1. **只承载数据** : 不遍历 , 不查找 , 不比较 .
//    2. 不可变性 : children 在构造时复制成不可变副本 .
//    3. 边界 : 不认识 File , 不认识 Version , 不认识数据库 .
//
// 一致性 :
//    竞写 : **不存在** . 不可变 , 并发读永远看到同一份数据 .
//    原子性 : 构造一次即成定格 .

use std::path::PathBuf;

use crate::module::Core::Infru::system::posix::permissionSet;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    文件夹结构中的**一个节点**，只读数据体。
    它是 FolderStructure 在查询 / 对比这一侧的 record 形态，**不带行为**。
    一个节点就是一层目录：它自己带这一层目录的属性，子目录是它的 children。
*/
#[derive(Debug, Clone)]
pub struct folderNodeVO {
    pub relativePath: PathBuf,
    pub lastModifiedTime: instant,
    pub permissions: permissionSet,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub children: Vec<folderNodeVO>,
}

impl folderNodeVO {
    pub fn new(
        relativePath: PathBuf,
        lastModifiedTime: instant,
        permissions: permissionSet,
        owner: Option<String>,
        group: Option<String>,
        children: Vec<folderNodeVO>,
    ) -> Self {
        Self {
            relativePath,
            lastModifiedTime,
            permissions,
            owner,
            group,
            children,
        }
    }
}
