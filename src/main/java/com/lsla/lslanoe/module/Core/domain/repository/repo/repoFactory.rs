// 组件释意 :
//    **Repo 的装配门** .
//    它是"造出一个 Repo 实例"的唯一入口 ——
//    本类的构造器是**包级私有**的 , 故只有同包的代码能 `new` 它 ;
//    而本类的静态方法是 public 的 , 于是包外的 mapper 实现调得到 ,
//    同时**任何业务代码都绕不过这道门** : 要一个 Repo , 只能向这里要 .
//
//    **它为什么会独立成一个类** :
//    装配这件事原先挂在 CommandMapper 上 ——
//    那时 mapper 与 Repo 同包 , 接口上的静态方法就能直接 `new Repo(...)` .
//    包结构重排之后 , mapper 住 domain/mapper , Repo 住 domain/repository/repo ,
//    两个包之间只有 public 可见 ——
//    若把构造器改成 public , "实例只能由 mapper 产出"这条边界就只剩注释了 .
//    故把装配动作留在 Repo 自己的包里 , 让那道门跟着它走 .
//    原话 : "repo和version都必须通过mapper组件来实例化" ——
//    本类就是"mapper 组件"里负责装配的那一部分 , 它替 mapper 守着这道门 .
//
// 影射的数据 :
//    无 . 它不持有任何东西 , 只做一次内存装配 .
//
// 拥有的状态 :
//    无 ( 全部方法为静态 ) .
//
// 职责和边界 :
//    1. **只装配 , 不查询** : 数据由调用方 ( mapper 的实现 ) 读出后递进来 ,
//       本类不校验它是否最新 , 也不补查任何东西 .
//    2. **不做判断** : 这个 Repo 该不该存在 、 路径通不通 , 都不是它的事 .
//    3. 边界 : **不认识 mapper , 也不认识任何引擎** —— 它只认识 Repo .
//
// 一致性 :
//    竞写 : 无 . 纯内存装配 , 不触及共享数据 ;
//           输入数据的"新鲜度"由调用方那一侧的读负责 .
//    原子性 : 不涉及 .
//
// 职责 : 装配一个 Repo 投影 .
//       输入 : 身份 , 目标路径 ( 可为 null ) , 创建时刻 , 名下版本 id , 路径状态 .
//       一致性 : 纯内存装配 .
//
// 职责 : 装配一个**附带两份 chunk 引用表**的 Repo —— 专供清理无头 chunk .
//       输入 : 在 newRepo 的入参之外 , 再输入表1 与现存身份行 .
//       一致性 : 两张表是调用方读到的快照 ; 本方法不校验它是否最新 .

use std::collections::HashSet;
use std::path::PathBuf;

use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    **Repo 的装配门**。
    它是"造出一个 Repo 实例"的唯一入口 —— 构造器包级私有（pub(crate)），
    静态方法是 public 的，于是 mapper 实现调得到，而业务代码绕不过这道门。
*/
pub struct repoFactory;

impl repoFactory {
    /* 职责 : 装配一个 Repo 投影。
    输入：身份，目标路径（可为 None），创建时刻，名下版本 id，路径状态。
    一致性：纯内存装配。 */
    pub fn newRepo(
        repoId: i64,
        targetPath: Option<PathBuf>,
        generateTime: instant,
        versionIds: Vec<i64>,
        pathStatus: pathStatus,
    ) -> repo {
        repo::new(
            repoId,
            targetPath,
            generateTime,
            Some(versionIds),
            pathStatus,
        )
    }

    /* 职责 : 装配一个**附带当前与历史 chunkHash 集合**的 Repo —— 专供清理无头 chunk。 */
    pub fn newRepoForCleanChunk(
        repoId: i64,
        targetPath: Option<PathBuf>,
        generateTime: instant,
        versionIds: Vec<i64>,
        pathStatus: pathStatus,
        chunkHashsOfRepo: HashSet<String>,
        chunkHashOfRepoHistory: HashSet<String>,
    ) -> repo {
        let mut repo = repo::new(
            repoId,
            targetPath,
            generateTime,
            Some(versionIds),
            pathStatus,
        );
        repo.attachChunkFacts(chunkHashsOfRepo, chunkHashOfRepoHistory);
        repo
    }
}
