// 组件释意 :
//    备份目标路径不可达异常 .
//    当备份执行途中发现目标路径失效时抛出 , 以中断本次备份 .
//    原话 : "repo.backUp()已经在执行途中发现路径不可达 直接抛出运行时异常 ,
//    然后 异常处理器接收异常 , 对于抛出异常的repo执行和用户手动触发同样的
//    直接调用 autoRepoMaintainer 立即执行一次 自动维护" .
//    **它在两处被抛出 , 而这两处是同一条不变量** :
//        一 , **创建时** : Repo.init(targetPath) 校验目标真实可达 ,
//            不可达即抛 —— 由此不会造出一个"认下了一个不存在的目标"的 repo ;
//        二 , **备份途中** : Version.backUp 发现目标已失效即抛 ——
//            由此不会把一次注定失败的备份做完 .
//    "路径可达"是这条不变量 ; 这两处只是发现它被破坏的两个时刻 .
//    原话 : "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了" .
//
// 影射的数据 :
//    抛出异常时所属的 Repo 的 id , 以及异常描述 .
//
// 拥有的状态 :
//    无 .
//
// 职责和边界 :
//    1. 表达"备份目标路径不可达"这一种失败 .
//    2. 边界 : 不自行触发任何维护动作 . 接收异常后的处置由异常处理器负责 .
//
// 一致性 :
//    **本异常只是"失败"这一事实的表达 , 它自身没有竞写问题** .
//    抛它的那个动作 , 发生在一次备份的入口处 ,
//    那里已经先问过状态 : 路径是否可达 .
//    **本异常最有价值的一面 , 是它把"路径不可达"这件事 , 变成了可被上层统一处置的事件** :
//    上层收到它之后 , 会去触发一次立即的状态维护
//    ( CommandService.maintainRepoPathStatus ) ;
//    该维护用例天生并发安全 , 不取门锁 , 与其它操作都不冲突 ;
//    手动、自动与异常处置多个来源写入的都是各自刚探测到的事实 ,
//    后写者覆盖先写者不会产生幻觉值 .
//    原话 : "repo.backUp()已经在执行途中发现路径不可达 直接抛出运行时异常 ,
//            然后 异常处理器接收异常 , 对于抛出异常的repo执行和用户手动触发同样的
//            直接调用 autoRepoMaintainer 立即执行一次 自动维护" .
//
// 抛出异常时所属的 Repo 的 id . 让接收方能够定位是哪个 Repo 遇到了路径失效 .
//
// 职责实现 :
//        构造一个目标路径不可达异常 .
//
//
// 接口释意 :
//        输入所属 repoId 与异常描述 .
//
//
// 接口职责 :
//        让接收方能够定位是哪个 Repo 遇到了路径失效 .
//
//
// 职责实现 :
//        暴露抛出异常时所属的 Repo 的 id .
//
//
// 接口释意 :
//        无输入 , 输出 repoId .
//
//
// 接口职责 :
//        供异常处理器定位需要立即执行维护的 Repo .
//

use std::fmt;

/* 组件释意 :
    备份目标路径不可达异常。
    当备份执行途中发现目标路径失效时抛出，以中断本次备份。
    **它在两处被抛出，而这两处是同一条不变量**：
        一，**创建时**：Repo.init(targetPath) 校验目标真实可达，
            不可达即抛 —— 由此不会造出一个"认下了一个不存在的目标"的 repo；
        二，**备份途中**：Version.backUp 发现目标已失效即抛 ——
            由此不会把一次注定失败的备份做完。

    本异常只是"失败"这一事实的表达，它自身没有竞写问题。
*/
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct backupPathUnreachableException {
    /* 抛出异常时所属的 Repo 的 id。让接收方能够定位是哪个 Repo 遇到了路径失效。 */
    repoId: i64,

    /* 异常描述。 */
    message: String,
}

impl backupPathUnreachableException {
    /* 职责实现 :
        构造一个目标路径不可达异常。
    */
    pub fn new(repoId: i64, message: impl Into<String>) -> Self {
        Self {
            repoId,
            message: message.into(),
        }
    }

    /* 职责实现 :
        暴露抛出异常时所属的 Repo 的 id。
    */
    pub fn getRepoId(&self) -> i64 {
        self.repoId
    }

    pub fn getMessage(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for backupPathUnreachableException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (repoId={})", self.message, self.repoId)
    }
}

impl std::error::Error for backupPathUnreachableException {}
