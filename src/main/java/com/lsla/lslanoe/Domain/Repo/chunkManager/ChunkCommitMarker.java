package com.lsla.lslanoe.Domain.Repo.chunkManager;

/* 组件释意 :
    chunk 提交标记 .
    它是 ChunkManager 在某一时刻的仓库状态的一份**不可变标记** ,
    用来判定"某个备份窗口所依据的状态 , 是否还是当前的状态" .
    原话 : "chunkManageWindow 会带有一个标记 , 这个标记 chunkManager 会自己留下来一份 ,
            表示在没有发生这次备份调用之前的 repo仓库 状态" ;
           "如果发现 版本标记对不上 , 那么说明这期间有其他备份发生 ,
            那么就认为备份失效 , 此时 chunkManageWindow 的一切都不会真实生效" .

    **它记录两件事** :
        一 , **提交序号** . 每一次成功的提交递增一次 .
            它是"仓库状态发生过变化"的单调计数 ,
            任何一次成功提交都会使此前发出的窗口的标记失效 .
        二 , **最近一次提交的版本 id** . 它让"期间有其他备份发生"这件事有据可查 :
            若当前标记里的版本 id 与窗口打开时不同 ,
            就说明在本窗口存活期间 , 有另一次备份已经提交落地 .
    **它不含 chunk 的具体内容** : 标记只是"状态变了没有"的一枚印 ,
    不复制任何数据 , 故它可以自由地分发出窗口 .
*/
/* 持有的数据 :
    一 , 提交序号 . 长整型 , 单调递增 , 从 0 起 .
    二 , 最近一次提交的版本 id . 尚无任何提交时为 null .
*/
/* 拥有的状态 :
    无 . 不可变值对象 .
*/
/* 职责和边界 :
    1. 供 ChunkManager 比对"窗口打开时"与"提交时"两个时刻的仓库状态 .
    2. 供 ChunkManager 生成下一枚标记 , 供下一批窗口使用 .
    3. 边界 : 不持有任何 chunk 数据 , 不触碰数据库与文件系统 ,
       它只是一枚比对的凭据 .
    4. 边界 : 不判断备份是否应当失效 , 那是 ChunkManager 的职责 .
*/
public record ChunkCommitMarker(long commitSeq, Long lastCommittedVersionId) {

    /* 职责实现 :
        构造一枚提交标记 .
    */
    /* 接口释意 :
        输入提交序号与最近一次提交的版本 id .
    */
    /* 接口职责 :
        确立本标记所描述的仓库状态 .
        尚无任何提交时 , 提交序号为 0 , 版本 id 为 null .
    */
    public ChunkCommitMarker {
    }

    /* 职责实现 :
        生成"本次提交之后"的下一枚标记 .
    */
    /* 接口释意 :
        输入本次提交的版本 id .
    */
    /* 接口职责 :
        提交序号递增 , 版本 id 更新为本次提交的版本 .
        下一批窗口将携带这枚新标记 ,
        而本批尚未提交的窗口仍携带旧标记 , 故它们会在提交时被判为失效 .
        **这正是"期间有其他备份发生"的检测机制** :
        一次提交 , 使此前发出的一切窗口同时失效 .
    */
    public ChunkCommitMarker next(Long committedVersionId) {
        return new ChunkCommitMarker(commitSeq + 1, committedVersionId);
    }

}
