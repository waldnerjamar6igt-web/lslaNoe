// 组件释意 :
//    **Version 的装配门** —— 与 RepoFactory 同一条道理 , 一字不差 :
//    本类构造器包级私有 , 静态方法 public ,
//    故包外只有经这里才造得出 Version , 而业务代码绕不过这道门 .
//
//    **它为什么不去 CommandMapper** :
//    mapper 与 Version 已不同包 , 接口上的静态方法再也 `new` 不出包级私有的构造器 .
//    把装配留在 Version 自己的包里 , 让那道门跟着它走 ——
//    而不是把构造器改成 public 来图方便 ( 那等于废掉这条边界 ) .
//    原话 : "repo和version都必须通过mapper组件来实例化" .
//
// 影射的数据 :
//    无 .
//
// 拥有的状态 :
//    无 ( 全部方法为静态 ) .
//
// 职责和边界 :
//    1. **只装配** : 数据由 mapper 的实现读出后递进来 .
//    2. **不判断档位之外的东西** : 档位由调用方指定 ,
//       本类只把调用方要求的那一档原样装出来 .
//    3. 边界 : 不认识 mapper , 不认识 chunk , 不认识 VCS .
//
// 一致性 :
//    竞写 : 无 . 纯内存装配 .
//    原子性 : 不涉及 .
//
// 职责 : 装配一个空壳版本 ( 只有身份 ) .
//       输入 : repoId , versionId , 产生时刻 , 备份目标根路径 .
//       一致性 : 纯内存装配 .
//
// 职责 : 装配一个**刚生成 、 等待备份**的版本 ( GENERATED 档 ) .
//       输入 : 身份 , 以及仓库级历史身份识别表 ( 可为空表 ) .
//       一致性 : 输入是一份快照 ; 本方法不校验它是否最新 .
//
// 职责 : 装配一个**已装到某一档**的版本 ( 供装载历史版本使用 ) .
//       输入 : 身份 , 文件夹结构 ( 单文件型为 null ) , 文件列表 , 档位 .
//       一致性 : 纯内存装配 ; 档位由调用方声明 , 本类不推断 .

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::module::Core::domain::repository::others::metainfo::file;
use crate::module::Core::domain::repository::others::metainfo::folderStructure;
use crate::module::Core::domain::repository::version::loadScope;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    **Version 的装配门** —— 与 RepoFactory 同一条道理：
    构造器包级私有（pub(crate)），静态方法 public，
    故包外只有经这里才造得出 Version，而业务代码绕不过这道门。
*/
pub struct versionFactory;

impl versionFactory {
    /* 职责 : 装配一个空壳版本（只有身份）。 */
    pub fn newVersion(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
    ) -> version {
        version::new(repoId, versionId, generateTime, targetPath)
    }

    /* 职责 : 装配一个**刚生成、等待备份**的版本（GENERATED 档）。 */
    pub fn newVersionForGenerate(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
        chunkHashsOfRepo: HashSet<String>,
        identityVerification: HashMap<String, HashSet<i64>>,
    ) -> version {
        version::newGenerated(
            repoId,
            versionId,
            generateTime,
            targetPath,
            chunkHashsOfRepo,
            identityVerification,
        )
    }

    /* 职责 : 装配一个**已装到某一档**的版本（供装载历史版本使用）。
    文件夹结构单文件型为 None；档位由调用方声明，本类不推断。 */
    pub fn newVersionLoaded(
        repoId: i64,
        versionId: i64,
        generateTime: instant,
        targetPath: PathBuf,
        folderStructure: Option<folderStructure>,
        files: Vec<file>,
        loadedScope: loadScope,
    ) -> version {
        version::newLoaded(
            repoId,
            versionId,
            generateTime,
            targetPath,
            folderStructure,
            files,
            loadedScope,
        )
    }
}
