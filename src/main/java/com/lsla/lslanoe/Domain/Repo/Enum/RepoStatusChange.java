package com.lsla.lslanoe.Domain.Repo.Enum;

/* 组件释意 :
    Repo 自身路径可达状态的变化情况 .
    这是 RepoStatus.maintain() / RepoStatus.tryMaintain() 的返回值类型 ,
    用于把"这次检查之后状态发生了什么"明确地告诉调用方 .
    Repo 的状态只有"目标路径通不通"一个布尔量 , 而布尔量无法表达"变化" ,
    所以需要这个枚举把"未变 / 由正常变异常 / 由异常恢复正常"三种结果区分开 .
    原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象" .
*/
/* 影射的数据 :
    无 . 这是一个枚举 , 每个枚举值即一种状态变化情况 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 只描述 Repo 路径可达状态的变化结果 , 不描述别的任何状态变化 .
    2. 不持有任何业务数据 , 不做任何判断 , 判断由 RepoStatus 完成 .
    3. 边界 : 不得用来表达"备份成功 / 失败"之类与路径可达无关的状态 .
*/
public enum RepoStatusChange {

    /* 路径可达性未发生变化 . 无论检查前后都是正常 , 或者都是异常 . */
    UNCHANGED,

    /* 由正常变为异常 . 目标路径本次检查不可达 . */
    BECAME_ABNORMAL,

    /* 由异常变为正常 . 目标路径本次检查重新可达 . */
    RECOVERED_NORMAL

}
