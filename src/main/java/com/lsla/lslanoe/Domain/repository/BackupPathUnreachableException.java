package com.lsla.lslanoe.Domain.repository;

/* 组件释意 :
    备份目标路径不可达异常 .
    当备份执行途中发现目标路径失效时抛出 , 以中断本次备份 .
    原话 : "repo.backUp()已经在执行途中发现路径不可达 直接抛出运行时异常 ,
    然后 异常处理器接收异常 , 对于抛出异常的repo执行和用户手动触发同样的
    直接调用 autoRepoMaintainer 立即执行一次 自动维护" .
    **抛出者已由 Repo.backUp 变为 Version.backUp** :
    Repo 不再负责备份 , 备份归 Version 自己 ;
    而 version 包引用 repository 根包不构成包间的环 ,
    故本异常自 Repo/ 迁至 repository 根包 .
    原话 : "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了" .
*/
/* 影射的数据 :
    抛出异常时所属的 Repo 的 id , 以及异常描述 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 表达"备份目标路径不可达"这一种失败 .
    2. 边界 : 不自行触发任何维护动作 . 接收异常后的处置由异常处理器负责 .
*/
/* 一致性 :
    **本异常只是"失败"这一事实的表达 , 它自身没有竞写问题** .
    抛它的那个动作 , 发生在一次备份的入口处 ,
    那里已经先问过状态 : 路径是否可达 .
    **本异常最有价值的一面 , 是它把"路径不可达"这件事 , 变成了可被上层统一处置的事件** :
    上层收到它之后 , 会去触发一次立即的状态维护 ,
    那一次维护会走 Repo 的状态锁 , 于是与自动维护者之间的次序 ,
    由那把锁来保证 ;
    若没有这把锁 , 用户看到的就会是"状态迟迟不更新" .
    原话 : "repo.backUp()已经在执行途中发现路径不可达 直接抛出运行时异常 ,
            然后 异常处理器接收异常 , 对于抛出异常的repo执行和用户手动触发同样的
            直接调用 autoRepoMaintainer 立即执行一次 自动维护" .
*/

public class BackupPathUnreachableException extends RuntimeException {

    /* 抛出异常时所属的 Repo 的 id . 让接收方能够定位是哪个 Repo 遇到了路径失效 . */
    private final Long repoId;

    /* 职责实现 :
        构造一个目标路径不可达异常 .
    */
    /* 接口释意 :
        输入所属 repoId 与异常描述 .
    */
    /* 接口职责 :
        让接收方能够定位是哪个 Repo 遇到了路径失效 .
    */
    public BackupPathUnreachableException(Long repoId, String message) {
        super(message);
        this.repoId = repoId;
    }

    /* 职责实现 :
        暴露抛出异常时所属的 Repo 的 id .
    */
    /* 接口释意 :
        无输入 , 输出 repoId .
    */
    /* 接口职责 :
        供异常处理器定位需要立即执行维护的 Repo .
    */
    public Long getRepoId() {
        return repoId;
    }

}
