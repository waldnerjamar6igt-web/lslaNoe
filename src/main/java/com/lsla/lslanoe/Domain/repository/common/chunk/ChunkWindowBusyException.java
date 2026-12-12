package com.lsla.lslanoe.Domain.repository.common.chunk;

/* 组件释意 :
    chunk 缓存被占用异常 .
    当一次备份已经开窗 , 而另一次备份又来开窗时抛出 , 以拒绝后者 .
    原话 : "外界如果 在 chunkManager已经加载了一个window的情况下 想要调用 openWindow()
            会被直接拒绝 并且抛出异常 . 提示 备份正在占用缓存"
    **这是悲观拒绝锁的拒绝面** :
    与乐观锁的"先做完 , 提交时发现过期 , 整批作废"不同 ,
    悲观锁在**开窗那一刻**就把后来的备份挡在门外 ,
    使本 Repo 的 chunk 机制在任一时刻只被一次备份占用 .
    **为什么要挡在门外** :
    备份的入口是 Repo.backUp() , 而 Repo 可以被多处触发 ;
    若两次备份同时改动同一个 chunk 仓库 , 引用关系将彼此踩踏 ,
    且其中一次的结果可能被另一次覆盖 , 谁也说不清最终留下了什么 .
    与其事后作废 , 不如事前拒绝 .
    原话 : "上面的window是直接开给 新增version备份用的 , 为的就是防止多个来源触发备份机制" .
    **接收方该怎么办** :
    这是调用方的时序问题 , 不是错误 .
    应当等待当前备份结束后 , 再重新发起备份 .
    **本异常本身没有竞写问题** :
    它只是"拒绝"这一事实的表达 ,
    拒绝的决定由持有者 ( Repo ) 在自己的锁内作出 ,
    故"此刻是否已有窗口"这个判断是原子的 .
    异常里带出的窗口引用 , 正是那个占着位置的窗口 ,
    调用方据此可以知道是谁占着 .
    本异常不自行重试 , 也不自行排队 .
*/
/* 影射的数据 :
    一 , 抛出异常时所属的 Repo 的 id . 让接收方知道是哪个 Repo 的缓存被占用了 .
    二 , 抛出异常时那个正在占用缓存的备份的 version id .
        接收方据此可判断"占用者是不是就是自己" .
    二 , 抛出异常时已经打开的窗口 .
        它作为只读凭据随异常一同抛出 , 便于接收方诊断 .
*/
/* 拥有的状态 :
    无 . 异常本身只是一次失败的通知 .
*/
/* 职责和边界 :
    1. 表达"本 Repo 的 chunk 缓存正被另一次备份占用"这一种失败 .
    2. 边界 : 不自行触发任何维护动作 , 不排队 , 不重试 .
       接收方在何时重新发起备份 , 由它自己决定 .
    3. 边界 : 不触碰 chunk 仓库与引用表 , 它只是一个通知 .
*/
public class ChunkWindowBusyException extends RuntimeException {

    /* 抛出异常时所属的 Repo 的 id . 让接收方知道是哪个 Repo 的缓存被占用了 . */
    private final Long repoId;

    /* 抛出异常时那个正在占用缓存的备份的 version id . */
    private final Long occupyingVersionId;

    /* 抛出异常时已经打开的窗口 . 作为只读凭据随异常一同抛出 , 便于接收方诊断 . */
    private final ChunkBackUpWindow occupyingWindow;

    /* 职责实现 :
        构造一个 chunk 缓存被占用异常 .
    */
    /* 接口释意 :
        输入所属 repoId , 正在占用缓存的 version id , 以及已打开的窗口 .
    */
    /* 接口职责 :
        让接收方既能定位是哪个 Repo 被占用 , 也能知道占用者是哪一次备份 .
    */
    public ChunkWindowBusyException(Long repoId, Long occupyingVersionId,
            ChunkBackUpWindow occupyingWindow) {
        super("备份正在占用缓存: repo " + repoId + " 的 chunk 机制已被版本 "
                + occupyingVersionId + " 的备份占用");
        this.repoId = repoId;
        this.occupyingVersionId = occupyingVersionId;
        this.occupyingWindow = occupyingWindow;
    }

    /* 职责实现 :
        暴露抛出异常时所属的 Repo 的 id .
    */
    /* 接口释意 :
        无输入 , 输出 repoId .
    */
    /* 接口职责 :
        供接收方定位是哪个 Repo 的 chunk 缓存被占用了 .
    */
    public Long getRepoId() {
        return repoId;
    }

    /* 职责实现 :
        暴露正在占用缓存的那次备份的 version id .
    */
    /* 接口释意 :
        无输入 , 输出占用者的 version id .
    */
    /* 接口职责 :
        供接收方判断占用者是不是自己 ;
        若是 , 说明是自己重复发起了备份 .
    */
    public Long getOccupyingVersionId() {
        return occupyingVersionId;
    }

    /* 职责实现 :
        暴露抛出异常时已经打开的窗口 .
    */
    /* 接口释意 :
        无输入 , 输出已打开的窗口 .
    */
    /* 接口职责 :
        作为只读凭据随异常一同抛出 , 便于接收方诊断 .
        它不改变窗口的归属 , 也不使窗口可被提交 .
    */
    public ChunkBackUpWindow getOccupyingWindow() {
        return occupyingWindow;
    }

}
