// 组件释意 :
//    FolderStructure 是 Repo 的某个特定 Version 下的**文件夹结构**在内存中的实例投影 .
//    它是 Version 的子组件 : 一个 Version 由一棵 FolderStructure 与若干个 File 共同构成 ,
//    二者合起来构成"一个历史版本的全貌" , 使该 Version 具备还原的能力 .
//    原话 : "folderStruction : data struction is a tree , every Node is a symbol of each folder ,
//    node have the folder's meta data . tree's struction and order are the folder's struction and order" .
//    因此本类是一棵树 , 每个节点(即每个文件夹)各自持有自己的原文件属性 .
//
// 影射的数据 :
//    一 , 该文件夹在备份时刻的原文件属性
//        即这个目录本身是什么样 : 最后修改时间 , POSIX 权限位 , 属主与属组 .
//
//    二 , 该文件夹在目录树中的位置与层次
//        即这个目录叫什么 , 下面挂着哪些子目录 .
//        原话 : "tree's struction and order are the folder's struction and order" .
//        保留逐层的子节点对象 , 而不是拍平成一维的路径列表 , 是因为每个节点都必须持有自己的 metaData .
//
//    **根节点的相对路径为空** : 目标树扫描产出的根节点代表备份目标根本身 ,
//    它不是目标树中的某个子目录 , 而是被扫描的起点 .
//    其下各级子目录的相对路径以目标根本身为基准 , 不含目标根的目录名 .
//
// 拥有的状态 :
//    无 .
//
// 职责和边界 :
//    职责 :
//    1. 为 Version 的还原提供文件夹结构与各文件夹的原文件属性 ,
//       使 Version 能够重建出与备份时刻一致的目录形态 .
//    2. 承载目录的层次与顺序 , 供 Version 按层次重建目录 .
//    3. 把自身的目录结构输出到指定的路径下 . 这是它参与"整体 Version 还原"的方式 ,
//       由 Version 先调用本类的输出接口 , 再逐个调用各 File 的输出接口 , 从而完成整个版本的还原 .
//    边界 :
//    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 ,
//       由 Version 的静态扫描方法产出 , 并被 Version 调用以实现整体的版本还原 .
//    2. 本类的输出动作限于目录本身 . 它不写文件 , 也不触碰 chunk .
//    3. 本类不读写数据库 , 不认识 Repo .
//    4. 本类不认识 chunk , 不涉及 chunk 的引用与存储 .
//    5. 本类不含文件 . 文件由 Version 与 File 承载 , 二者在还原时按相对路径对齐 .
//    6. 本类不负责扫描 . 它只承载扫描的结果 ,
//       遍历目标树并组装本结构是 Version 的静态扫描方法的职责 .
//
// 一致性 :
//    **本类是一次只读的** , 它不持有任何运行期变化的状态 ,
//    故并发上没有可争的东西 .
//    一 , **它没有竞写问题** :
//        其全部字段在构造时定下 , 此后只读 ;
//        各 FolderStructure 节点互不引用 , 各自独立 .
//    二 , **但它参与还原的原子性** :
//        还原时 , 本类的输出分成两步 ——
//        先建立各级目录 , 再在全部文件写完之后恢复目录属性 .
//        **这两步必须分开** :
//        若建目录时就恢复属性 , 只读目录会妨碍其下文件的写入 ;
//        故先建结构 , 后恢复属性 , 且恢复的顺序是由深至浅 .
//        原话 : "目录属性在此一次性恢复完毕 —— 因为本接口只建立目录 ,
//                之后写入文件时若目录为只读会妨碍写入" .
//    三 , **本类不保证还原的原子性** :
//        还原是往目标目录逐层建目录 , 中途失败会留下还原了一半的目录 ;
//        这与"删除"不同 : 删除在库里一次做完 ,
//        而还原本就是往目标目录写 , 失败时重跑一次即可 .
//
// 该文件夹相对于备份目标根的相对路径 .
//
// 该文件夹在备份时刻的最后修改时间 . 还原时据此恢复 .
//
// 该文件夹的 POSIX 权限位 . 还原时据此恢复 . 不支持 POSIX 时为空集 .
//
// 该文件夹在备份时刻的属主用户名 . 不支持属主的系统上为 null .
//
// 该文件夹在备份时刻的属组组名 . 不支持属组的系统上为 null .
//
// 该文件夹直属子文件夹的实例投影列表 . 保持顺序 , 顺序即树的顺序 . 每个子节点各自持有自己的原文件属性 .
//
// 职责实现 :
//        构造一个文件夹结构的内存投影 .
//
//
// 接口释意 :
//        输入该文件夹的相对路径 , 原文件属性 , 直属子文件夹的实例投影列表 .
//
//
// 接口职责 :
//        建立本文件夹的结构依据 , 使 Version 得以按层次重建目录并恢复各目录的原文件属性 .
//
//
// 职责实现 :
//        暴露该文件夹的 POSIX 权限位 .
//
//
// 接口释意 :
//        无输入 , 输出权限位集合的只读视图 .
//
//
// 接口职责 :
//        供 Version 在还原时恢复权限 .
//
//
// 职责实现 :
//        暴露本文件夹的直属子文件夹 .
//
//
// 接口释意 :
//        无输入 , 输出直属子文件夹实例投影的只读视图 .
//
//
// 接口职责 :
//        供 Version 按层次重建目录结构 , 并逐层恢复各目录的原文件属性 .
//
//
// 职责实现 :
//        把本目录结构输出到指定的路径下 .
//
//
// 接口释意 :
//        输入该版本文件夹结构的输出根目录 .
//
//
// 接口职责 :
//        逐层建立各个文件夹 , 并恢复各文件夹在备份时刻的原文件属性 .
//        目录属性在此一次性恢复完毕 —— 因为本接口只建立目录 , 之后写入文件时若目录为只读会妨碍写入 ,
//        故属性的恢复交由 outPutFolderMetaData 在全部文件写入之后执行 .
//
//
// 职责实现 :
//        逐层建立各个文件夹 , 不恢复其属性 .
//
//
// 接口释意 :
//        输入该版本文件夹结构的输出根目录 .
//
//
// 接口职责 :
//        递归建立本文件夹及其各级子文件夹 .
//
//
// 职责实现 :
//        恢复本目录结构中各文件夹的原文件属性 .
//
//
// 接口释意 :
//        输入该版本文件夹结构的输出根目录 .
//
//
// 接口职责 :
//        在全部文件写入完毕之后 , 由深至浅地恢复各目录的属性 ,
//        使只读目录不会妨碍其下文件的写入 , 而最终结果与原目录一致 .
//        递归顺序为先子后己 , 即由深至浅 .
//
//
// 权限恢复失败不影响还原的其余部分 .

use std::path::{Path, PathBuf};

use crate::error::result;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::pathUtil::pathText;
use crate::module::Core::Infru::system::pathUtil::resolvePath;
use crate::module::Core::Infru::system::posix;
use crate::module::Core::Infru::system::posix::permissionSet;
use crate::module::Core::Infru::system::time::instant;
use crate::module::Core::Infru::system::time::toSystemTime;

/* 组件释意 :
    FolderStructure 是某个 Version 下的**文件夹结构**在内存中的实例投影。
    它是一棵树，每个节点各自持有自己的原文件属性。

    **根节点的相对路径为空**：根节点代表备份目标根本身。
    一级子目录的相对路径以目标根本身为基准，不含目标根的目录名。
*/
#[derive(Debug, Clone)]
pub struct folderStructure {
    /* 该文件夹相对于备份目标根的相对路径。 */
    relativePath: PathBuf,

    /* 该文件夹在备份时刻的最后修改时间。还原时据此恢复。 */
    lastModifiedTime: instant,

    /* 该文件夹的 POSIX 权限位。不支持 POSIX 时为空集。 */
    permissions: permissionSet,

    /* 该文件夹在备份时刻的属主用户名。 */
    owner: Option<String>,

    /* 该文件夹在备份时刻的属组组名。 */
    group: Option<String>,

    /* 直属子文件夹，保持顺序，顺序即树的顺序。 */
    children: Vec<folderStructure>,
}

impl folderStructure {
    /* 职责实现 :
        构造一个文件夹结构的内存投影。
    */
    pub fn new(
        relativePath: PathBuf,
        lastModifiedTime: instant,
        permissions: permissionSet,
        owner: Option<String>,
        group: Option<String>,
        children: Vec<folderStructure>,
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

    pub fn getRelativePath(&self) -> &Path {
        &self.relativePath
    }

    pub fn getLastModifiedTime(&self) -> instant {
        self.lastModifiedTime
    }

    /* 职责实现 :
        暴露该文件夹的 POSIX 权限位。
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
        暴露本文件夹的直属子文件夹。
    */
    pub fn getChildren(&self) -> &[folderStructure] {
        &self.children
    }

    /* 职责实现 :
        把本目录结构输出到指定的路径下。
        先建立各级目录，不恢复属性 —— 属性由 out_put_folder_meta_data 在全部文件写入之后恢复。
    */
    pub fn outPutFolderStructureTo(&self, path: &Path) -> result<()> {
        self.outPutStructureTo(path)
    }

    /* 职责实现 :
        恢复本目录结构中各文件夹的原文件属性。
        递归顺序为先子后己，即由深至浅，使只读目录不会妨碍其下文件的写入。
    */
    pub fn outPutFolderMetaData(&self, path: &Path) -> result<()> {
        for child in &self.children {
            child.outPutFolderMetaData(path)?;
        }
        let dir = resolvePath(path, &self.relativePath);
        if let Ok(meta) = std::fs::metadata(&dir) {
            let _ = meta;
            filetime::set_file_mtime(
                &dir,
                filetime::FileTime::from_system_time(toSystemTime(self.lastModifiedTime)),
            )?;
        } else {
            filetime::set_file_mtime(
                &dir,
                filetime::FileTime::from_system_time(toSystemTime(self.lastModifiedTime)),
            )?;
        }
        if !self.permissions.is_empty() {
            /* 权限恢复失败不影响还原的其余部分。 */
            if let Err(e) = posix::setPermissions(&dir, &self.permissions) {
                log::debug!(
                    "POSIX 权限恢复跳过: path={}, reason={}",
                    logging::safeFieldText(&dir.display().to_string()),
                    logging::safeFieldText(&e.to_string())
                );
            }
        }
        Ok(())
    }
}

impl folderStructure {
    /* 职责实现 :
        逐层建立各个文件夹，不恢复其属性。
        递归建立本文件夹及其各级子文件夹。
    */
    fn outPutStructureTo(&self, path: &Path) -> result<()> {
        let dir = resolvePath(path, &self.relativePath);
        std::fs::create_dir_all(&dir)?;
        for child in &self.children {
            child.outPutStructureTo(path)?;
        }
        Ok(())
    }
}

/* 不允许 path 为空以外的误用：若相对路径为空，resolve_path 返回根目录本身。 */
#[allow(dead_code)]
fn displayPath(p: &Path) -> String {
    pathText(p)
}
