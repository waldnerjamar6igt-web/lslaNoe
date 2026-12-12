package com.lsla.lslanoe.Domain.Repo;

/* 组件释意 :
    备份目标路径不可达异常 .
    当备份执行途中发现目标路径失效时抛出 , 以中断本次备份 .
    原话 : "repo.backUp()已经在执行途中发现路径不可达 直接抛出运行时异常 ,
    然后 异常处理器接收异常 , 对于抛出异常的repo执行和用户手动触发同样的
    直接调用 autoRepoMaintainer 立即执行一次 自动维护" .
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
