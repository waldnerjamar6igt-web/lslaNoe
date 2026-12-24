// 组件释意 :
//    备份目标树的扫描 .
//    本模块是一组**无状态的自由函数** : 它不持有任何数据 ,
//    只提供"遍历一棵目标树 , 产出它的文件夹结构与全部文件"这一个纯动作 .
//    **它为何是模块自由函数 , 而非一个对象** :
//    扫描的产物完全由"目标树长什么样"与"这批文件属于哪个版本"决定 ,
//    与任何实例状态无关 , 故它是纯函数 ;
//    而纯函数无须被谁构造 , 谁持有 , 谁传递 .
//    原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
//    **它为何在 metainfo 包内** :
//    它的产物正是"一个版本的全貌" —— 文件夹结构与全部文件 ,
//    而那正是本包的全部内容 ;
//    放进本包 , 便不必让 Version 为一件工具性的事开一个对外的入口 .
//    原话 : "file 和 folderStruction 这两个是version的子组件 ,
//            其应该在 VersionMetaInfo这个包内" .
//    **它不对外暴露** :
//    扫描是"备份"这一步内部的工具 ,
//    外部只需调用 Version.backUp 这一个动作 ,
//    便完成从扫描到入库的全过程 .
//    原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
//            其本质上就是工具静态函数 ,
//            甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
//    **它不切分 , 不投票 , 不写仓库 , 不碰数据库** :
//    它只回答"这个版本里有哪些目录 , 有哪些文件 , 它们各自是什么样" ;
//    至于文件的内容如何切分入库 , 那是各 File 自身的职责 .
//    原话 : "chunkRepository ... 其职责紧密依附于其影射的数据 ,
//            而不管 chunk的切分 和 投票" .
//
// 影射的数据 :
//    无 . 本模块不持有任何数据 . 目标树的形态由调用方以参数给出 .
//
// 拥有的状态 :
//    无 .
//
// 职责和边界 :
//    1. 遍历备份目标树 , 产出它的文件夹结构与全部常规文件的内存投影 .
//    2. 边界 : **只读目标树 , 不写任何东西** .
//       它不切分文件 , 不写 chunk 文件 , 不改写缓存 , 不触碰数据库 .
//    3. 边界 : **不决定文件如何被切分 , 也不决定它归属哪个身份** .
//       那是各 File 自身的切分与投票机制 .
//    4. 边界 : 不认识 Version , 不认识 Repo , 不认识 chunk 引用关系 .
//
// 一致性 :
//    **本模块是纯函数 , 故它没有竞写问题** :
//    一 , 它不读任何共享状态 , 也不产生任何副作用 ;
//    二 , 它只读目标树 , 同一个目标树扫两次 , 得到的结构相同 ,
//        差别只在文件身份 —— 那由 fileIdGenerator 依"时刻 + 路径"生成 ,
//        不需要协调 , 故并发扫描也不必另行协调 ;
//    三 , **但它与备份之间存在时序上的先后** :
//        扫描必须发生在本次备份开始之前 ,
//        否则"这次备份看到了哪些文件"与"库里的上一次备份看到了哪些文件"
//        便不是同一时刻的两份清单 ,
//        身份投票的基准也就动摇了 .
//        原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
//                直到本次备份结束后才统一由Version层更新缓存" ;
//    四 , **目标树本身可能在扫描途中改变** :
//        文件被删 , 目录被移走 , 都可能使扫描抛错 ;
//        这不是本模块的竞写 , 而是"备份的目标是一个会动的活物"这一事实 ,
//        故失败即整次备份失败 , 由事务回滚 , 不留半个版本 .
//        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
//                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
//                只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
//
// 职责实现 :
//        扫描备份目标树 , 产出它的文件夹结构与全部文件 .
//
//
// 接口释意 :
//        输入备份目标根路径 , 本版本的 versionId , 以及本版本所属的 repoId ;
//        输出本次扫描的结果 .
//
//
// 接口职责 :
//        **它产出两样东西** :
//        一 , **文件夹结构** : 目标目录树的投影 . 根节点代表目标根本身 ,
//            它的相对路径为空 ; 其下各级子目录依相对路径定位 .
//            **若备份目标是一个文件而非目录 , 则没有文件夹结构 , 该项为 null** ;
//            那时文件列表里恰好有一个 File , 其相对路径为空 .
//        二 , **全部文件** : 目标树中每一个常规文件的内存投影 .
//            它们已持有相对路径 , 原文件属性 , 文件身份与所属版本 id ,
//            但 chunk 哈希顺序表为空 , 内部身份为 null ,
//            尚未完成切分与投票 .
//        **相对路径的基准是备份目标根本身** :
//        若目标为目录 /a/b/c , 则其中的 /a/b/c/x/y.txt 的相对路径是 x/y.txt ,
//        不含目录名 c —— 目录名由还原时的输出根承担 .
//        **若目标本身就是单个文件 /a/b/notes.txt , 则它唯一那个 File 的相对路径为空 .**
//        空路径指的是"目标根自己" , 而目标根本身就是那个文件 ;
//        这与文件夹结构根节点的约定一致 ( 根节点的相对路径也为空 ) .
//        于是"源文件 = 备份目标根.resolve(相对路径)"这一条对两种形态都成立 :
//        目录型得到 目标根/x/y.txt , 单文件型得到 目标根本身 .
//        **单文件目标时文件夹结构为 null , 且文件列表恰好一个** :
//        目标树退化成只有根 , 而根就是那个文件 , 没有目录层可投影 .
//        还原时以同一份判断反推形态 ( 见 Version.restoreTo ) .
//        文件身份由 fileIdGenerator 依"当前时刻 + 相对路径"生成 , 无需协调即可唯一 ,
//        故本函数无须向数据库取号 .
//        **产出的每个 File 都带有本 repo 的 id** :
//        它与 versionId 同类 , 二者共同标定本文件的归属 ,
//        使本文件在备份期间的每一次 chunk 读写都明确地落在本 repo 上 .
//        **符号链接直接跳过** : 不跟随 , 也不入清单 . 跟随链接会使同一份内容
//        以多条路径重复入账 , 且可能绕出目标根 , 破坏"备份范围 = 目标根"的约定 .
//        失败场景 : 目标路径不可达 , 或遍历过程中遇到不可读的条目 , 抛出 IOException .
//
//
// 单文件型 : 目标树退化成只有根 , 而根就是那个文件 —— 相对路径为空 .
//
// 目录型 : 根节点的相对路径为空 ( 它代表目标根本身 ) , 其下逐层展开 .
//
// 职责实现 :
//        装配一个目录节点 , 并递归展开它的子目录与直属文件 .
//
//
// 接口释意 :
//        输入该目录的实际路径 , 它相对于备份目标根的相对路径 ,
//        本版本与所属 repo 的 id , 以及收集文件的出口 .
//
//
// 接口职责 :
//        子项按名字排序后装入 , 使"同一个目标树扫两次得到相同的顺序" ——
//        顺序可复现 , 才谈得上把还原做得可比对 .
//        **符号链接跳过** : 不跟随 , 也不入清单 .
//
//
// 其余类型 ( 符号链接 , 设备 , 管道 ) 一律跳过 .
//
// 职责实现 :
//        装配一个文件节点 .
//
//
// 接口释意 :
//        输入该文件的实际路径 , 它相对于备份目标根的相对路径 ,
//        本版本与所属 repo 的 id .
//
//
// 接口职责 :
//        文件此时只持有原文件属性与身份 , 尚未切分 :
//        chunk 顺序表为空 , 内部身份为 null .
//        文件身份由 fileIdGenerator 依"当前时刻 + 相对路径"生成 , 无需向库取号 .
//
//
// 职责实现 :
//        按名字排序列出一个目录的直属子项 .
//
//
// 原文件属性 : 不支持 POSIX 的系统上给出空集 , 还原时即跳过 .
//
// 组件释意 :
//        一次目标树扫描的结果 .
//
//
// 影射的数据 :
//        一 , 扫描得到的文件夹结构 . 目标为单个文件时为 null .
//        二 , 扫描得到的全部 File , 尚未完成切分 .
//
//
// 拥有的状态 :
//        无 . 不可变值对象 .
//
//
// 职责和边界 :
//        1. 只承载一次扫描的产出 , 供 Version 在备份开始时填充自身 .
//        2. 边界 : 不触碰文件系统 , 不触碰数据库 , 不触碰 chunk 机制 .
//           它只是数据的搬运 .
//

use std::path::{Path, PathBuf};

use crate::error::error;
use crate::error::errorCode;
use crate::error::result;
use crate::module::Core::domain::repository::others::metainfo::file;
use crate::module::Core::domain::repository::others::metainfo::fileIdGenerator;
use crate::module::Core::domain::repository::others::metainfo::folderStructure;
use crate::module::Core::domain::repository::repo::backupPathUnreachableException;
use crate::module::Core::Infru::system::pathUtil::pathText;
use crate::module::Core::Infru::system::pathUtil::resolvePath;
use crate::module::Core::Infru::system::posix;
use crate::module::Core::Infru::system::time::fromSystemTime;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    备份目标树的扫描。
    本模块是一组**无状态的自由函数**：不持有任何数据，
    只提供"遍历一棵目标树，产出它的文件夹结构与全部文件"这一个纯动作。

    它只读目标树，不写任何东西；不切分，不投票，不写仓库，不碰数据库。
*/

/* 组件释意 :
    一次目标树扫描的结果。
    一，扫描得到的文件夹结构；目标为单个文件时为 None。
    二，扫描得到的全部 File，尚未完成切分。
*/
#[derive(Debug, Clone)]
pub struct scanResult {
    pub folderStructure: Option<folderStructure>,
    pub files: Vec<file>,
}

/* 职责实现 :
    扫描备份目标树，产出它的文件夹结构与全部文件。
    单文件型：文件夹结构为 None，文件列表恰好一个，相对路径为空。
    目录型：根节点相对路径为空，其下逐层展开。
    符号链接直接跳过。
*/
pub fn scan(targetRootPath: &Path, versionId: i64, repoId: i64) -> result<scanResult> {
    if !targetRootPath.exists() {
        return Err(backupPathUnreachableException::new(
            repoId,
            format!("备份目标不存在: {}", pathText(targetRootPath)),
        )
        .into());
    }

    /* 单文件型：目标树退化成只有根，而根就是那个文件 —— 相对路径为空。 */
    if targetRootPath.is_file() {
        let only = fileOf(targetRootPath, PathBuf::from(""), versionId, repoId)?;
        return Ok(scanResult {
            folderStructure: None,
            files: vec![only],
        });
    }

    /* 目录型：根节点的相对路径为空（它代表目标根本身），其下逐层展开。 */
    if !targetRootPath.is_dir() {
        return Err(backupPathUnreachableException::new(
            repoId,
            format!("备份目标既不是文件也不是目录: {}", pathText(targetRootPath)),
        )
        .into());
    }
    let mut files: Vec<file> = Vec::new();
    let root = folderOf(
        targetRootPath,
        &PathBuf::from(""),
        versionId,
        repoId,
        &mut files,
    )?;
    Ok(scanResult {
        folderStructure: Some(root),
        files,
    })
}

/* 职责实现 :
    装配一个目录节点，并递归展开它的子目录与直属文件。
    子项按名字排序后装入，使"同一个目标树扫两次得到相同的顺序"。
    符号链接跳过：不跟随，也不入清单。
*/
fn folderOf(
    dir: &Path,
    relativePath: &Path,
    versionId: i64,
    repoId: i64,
    files: &mut Vec<file>,
) -> result<folderStructure> {
    let mut children: Vec<folderStructure> = Vec::new();
    for entry in sortedEntries(dir)? {
        let name = entry
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let childRelative = resolvePath(relativePath, Path::new(&name));
        let meta = std::fs::symlink_metadata(&entry).map_err(|e| {
            error::from(e)
                .withCode(errorCode::backupSourceUnreadable)
                .withFailedPath(&entry)
        })?;
        let ft = meta.file_type();
        if ft.is_dir() {
            children.push(folderOf(&entry, &childRelative, versionId, repoId, files)?);
        } else if ft.is_file() {
            files.push(fileOf(&entry, childRelative, versionId, repoId)?);
        }
        /* 其余类型（符号链接，设备，管道）一律跳过。 */
    }
    Ok(folderStructure::new(
        relativePath.to_path_buf(),
        lastModifiedOf(dir)?,
        posix::permissionsOfNoFollow(dir),
        posix::ownerOf(dir),
        posix::groupOf(dir),
        children,
    ))
}

/* 职责实现 :
    装配一个文件节点。
    文件此时只持有原文件属性与身份，尚未切分：chunk 顺序表为空，内部身份为 None。
*/
fn fileOf(file: &Path, relativePath: PathBuf, versionId: i64, repoId: i64) -> result<file> {
    let meta = std::fs::metadata(file).map_err(|e| {
        error::from(e)
            .withCode(errorCode::backupSourceUnreadable)
            .withFailedPath(file)
    })?;
    let size = meta.len() as i64;
    Ok(file::new(
        relativePath.clone(),
        size,
        lastModifiedOf(file)?,
        posix::permissionsOfNoFollow(file),
        posix::ownerOf(file),
        posix::groupOf(file),
        Vec::new(),
        fileIdGenerator::generate(&relativePath),
        versionId,
        repoId,
    ))
}

/* 职责实现 :
    按名字排序列出一个目录的直属子项。
*/
fn sortedEntries(dir: &Path) -> result<Vec<PathBuf>> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| {
        error::from(e)
            .withCode(errorCode::backupSourceUnreadable)
            .withFailedPath(dir)
    })? {
        entries.push(
            entry
                .map_err(|e| {
                    error::from(e)
                        .withCode(errorCode::backupSourceUnreadable)
                        .withFailedPath(dir)
                })?
                .path(),
        );
    }
    entries.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    Ok(entries)
}

fn lastModifiedOf(path: &Path) -> result<instant> {
    let meta = std::fs::metadata(path).map_err(|e| {
        error::from(e)
            .withCode(errorCode::backupSourceUnreadable)
            .withFailedPath(path)
    })?;
    let time = meta.modified().map_err(|e| {
        error::from(e)
            .withCode(errorCode::backupSourceUnreadable)
            .withFailedPath(path)
    })?;
    Ok(fromSystemTime(time))
}
