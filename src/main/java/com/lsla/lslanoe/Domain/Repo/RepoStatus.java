package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Persistence.Repository;
import com.lsla.lslanoe.Domain.Persistence.Repository.RepoStatusState;
import com.lsla.lslanoe.Domain.Repo.Enum.RepoStatusChange;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Optional;
import java.util.concurrent.locks.ReentrantLock;

/* 组件释意 :
    Repo 自身"备份目标路径是否可达"这一状态 的**独立载体** ,
    从 Repo 对象中拆分出来 , 自成一个组件 .
    原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
            因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
            竞争写入下 的一致性问题" .

    **它为什么要独立于 Repo 而在** :
    状态本身是一个**要被反复写入**的数据 ,
    而写入它的**来源不止一个** :
    一 , **repoAutoMaintainer** —— 定期巡看 , 自动维护 ;
    二 , **用户手动触发** —— 人在终端里下令 , 要求立刻查一次 .
    这两个来源天然会撞在一起 . 撞在一起时 ,
    "内存里最后是谁的状态" 与 "数据库里记的是什么" ,
    若没有一把专门的锁 , 就都无从保证 .
    原话 : "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
            竞争写入下 的一致性问题" .
    **它不是"为了拆分而拆分" , 拆分本身就是解法** :
    把状态连同它的锁一并从 Repo 里挪出来 ,
    这把锁就只**守这一条不变量** , 不会牵连备份 , 还原 , chunk 仓库 .
    状态检查再慢 , 也不会把一次备份堵在门外 .
    对照 : 若锁落在 Repo 对象上 ( 以 synchronized 方法实现 ) ,
    那它守的便是"Repo 的全部状态" , 粒度过粗 , 备份与状态检查会互相拖累 .

    **它只做一件事** : 把"这个 repo 的目标路径现在通不通"这件事 ,
    在**并发安全**的前提下 , 探明 , 记住 , 并落库 .
    它不认识 Version , 不认识 chunk 仓库 , 也不执行备份 .
    原话 : "它本身就是也需要被维护的" .

    **它内部那把锁 , 守的只有一条不变量** :
    "内存中的状态 , 与数据库中该 repo 的状态行 , 永远是同一份 ,
      且每一次落库都按变化的先后次序发生 . "
    它**不守 Repo 的其余部分** :
    Repo 上还有备份 , 还原 , 版本删除 , chunk 仓库维护 ,
    那些各有各的不变量 , 各有各的锁 .
    若把本锁的范围放大到 Repo , 便等于用一个粗锁去罩住互不相干的几件事 ,
    状态检查的慢 , 会变成备份的等待 .
    原话 : "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
            竞争写入下 的一致性问题" .
*/
/* 影射的数据 :
    一 , **目标路径的可达性** .
        即当前这个 repo 的备份目标路径是通是断 . 它是本组件存在的全部理由 .
    二 , **该状态在数据库中对应的那一行** .
        即 repoId , 是否异常 , 变更序号 , 上次检查时刻 .
        **它单独占一行 , 不与 repo 的其余字段混在一处** .
        理由见下 : 一 , **状态行必须独立 , 否则两个写回会互相覆盖** :
            repo 元数据的写回 ( saveRepo ) 与状态的写回 ( saveRepoStatus )
            是**两条不同的不变量** , 各有自己的触发时机 ;
            若二者共处一行 , 那么"保存 repo 元数据"与"更新路径状态"
            这两次写回就会**互相覆盖** , 后写的那次会把前一次顺手抹掉 ,
            这就是典型的丢失更新 .
            拆成两行 , 两个组件各写各的那一行 , 谁也碰不着谁 .
            这正是"把状态拆成一个对象"在持久化一侧的对应 .
        二 , **状态行是"谁在维护"这件事的天然边界** :
            整行只被本组件写 , 别的组件连碰都不碰 ,
            于是这一行上的并发问题 , 收敛在本组件内部一把锁里 .
    三 , **通往持久化数据的通道** .
        即读写该状态行所依赖的持久化抽象层 .
*/
/* 拥有的状态 :
    一 , **路径可达性** .
        以 volatile 存放 , 故读取 ( isAbnormal ) 无需加锁 , 也不会读到半个值 .
        它是本组件对外暴露的唯一业务状态 .
    二 , **变更序号** .
        即 revision . 每落一次库 , 它自增 .
        它有两个用处 :
        一 , **识别陈旧写入** . 若将来这份状态行被多个进程 ,
            或者被多个不共享锁的持有者写入 , 序号能让后写者认出"我这一笔比库里那笔旧" ;
        二 , **供外部观察** . 序号不变 , 说明这次检查没有改变任何事实 .
    三 , **上次检查时刻** .
        即 lastCheckedAt . 它是"这个 repo 多久没被查过" ,
        排查自动维护是否还在跑时 , 首先要看的就是它 .
*/
/* 职责和边界 :
    1. **探测目标路径的可达性** , 并据此判定状态是否发生变化 .
    2. **在并发安全的前提下 , 把状态的变化落库** .
    3. **把变化的结果明确地告诉调用方** , 以 RepoStatusChange 表达 .
    4. **供外部查询当前状态** ( isAbnormal ) .
    5. **接收外部已观察到的可达性 , 直接置状态** ( reportUnreachable / reportReachable ) .
       典型场合 : 一次备份因目标路径失效而失败 , 那一刻就是一次观察 ,
       不必等下一轮巡看 .
    边界 :
    1. **本组件只认识"目标路径通不通"这一件事** .
       不认识 Version , 不认识 chunk 仓库 , 不执行备份 , 不还原 ,
       不决定 repo 该不该被删除 .
       原话 : "它本身就是也需要被维护的" .
    2. **本组件不决定状态该怎么变 , 只负责让它变得分毫不差** .
       谁触发 , 由调用方决定 ; 触发之后怎么记 , 是本组件的事 .
    3. **本组件不认识 RepoManageEngine , 也不参与 Repo 的生命周期** .
       Repo 被销毁时 , 本组件随之失去存在的理由 ,
       其状态行由持久化层的级联清除一并带走 .
    4. **本组件的锁绝不外借** :
       备份 , 还原 , chunk 仓库 , 版本删除 , 全都不碰这把锁 .
       反过来 , 本组件也不需要那些操作为它让路 .
       一把锁守一条不变量 , 这是本组件存在的全部纪律 .
    5. **本组件不持有 chunk 相关的一切 , 也不持有 Version** .
       它轻 , 是有意的 : 它要被频繁地读 , 也可能被频繁地写 .
*/
public class RepoStatus {

    /* 本 repo 的 id . 它同时是状态行的主键 . */
    private final Long repoId;

    /* 要探测的目标路径 . 状态就是关于它的 . */
    private final Path targetPath;

    /* 持久化抽象层 . 本组件的一切落库与读库都经由它 . */
    private final Repository repository;

    /* 守"状态与落库一致"这条不变量的锁 .
       它只在本组件内部使用 , 绝不外借 . */
    private final ReentrantLock lock = new ReentrantLock();

    /* 目标路径的可达性 . 以 volatile 存放 , 故读取无需加锁 .
       原话 : "它本身就是也需要被维护的" . */
    private volatile boolean abnormal;

    /* 变更序号 . 每落一次库 , 它自增 . */
    private volatile long revision;

    /* 上次检查时刻 . */
    private volatile Instant lastCheckedAt;

    /* 职责实现 :
        构造一个状态载体 , 指定其身份 , 探测目标 , 初始状态与持久化通道 .
    */
    /* 接口释意 :
        输入 repoId , 目标路径 , 初始的可达性 , 初始的变更序号 , 初始的上次检查时刻 , 持久化抽象层 .
    */
    /* 接口职责 :
        把本组件的身份 , 探测目标与初始状态固定下来 .
        **初始状态由调用方从数据库读出后传入** :
        本组件的构造期不做任何 I/O , 以免在装配阶段抛出数据库异常 ,
        让"这个 repo 的状态是什么"这件事 , 只由一处回答 .
        原话 : "repository组件 是操作关系型数据库的抽象层" ;
               "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
    */
    public RepoStatus(Long repoId, Path targetPath, boolean abnormal, long revision,
                      Instant lastCheckedAt, Repository repository) {
        this.repoId = java.util.Objects.requireNonNull(repoId, "repoId");
        this.targetPath = java.util.Objects.requireNonNull(targetPath, "targetPath");
        this.repository = java.util.Objects.requireNonNull(repository, "repository");
        this.abnormal = abnormal;
        this.revision = revision;
        this.lastCheckedAt = lastCheckedAt;
    }

    /* 职责实现 :
        造出一个状态载体 , 并把它的初始状态从数据库读出来喂进去 .
    */
    /* 接口释意 :
        输入 repoId , 目标路径 , 持久化抽象层 .
    */
    /* 接口职责 :
        **这是本组件唯一的构造入口** :
        初始状态 ( 是否异常 , 变更序号 , 上次检查时刻 ) 一律从数据库读出 ,
        读不出 ( 该 repo 从未被检查过 ) 时 , 视为"当前正常 , 从未检查过" .
        理由 : "这个 repo 的状态是什么"这件事 , 只该由一处回答 ,
        免得装配处与持久化层各答一次 , 答出两个不同的 .
        原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
        **它由 Repository 在装配 Repo 时调用** :
        Repository 是那个知道"这个 repo 在库里长什么样"的组件 ,
        它在造出 Repo 的同时 , 造出本组件 .
    */
    public static RepoStatus load(Long repoId, Path targetPath, Repository repository) {
        RepoStatusState state = repository.loadRepoStatus(repoId);
        if (state == null) {
            /* 从未被检查过 : 按"当前正常"起算 , 序号自零开始 ,
               上次检查时刻留空 —— 它还没被查过 , 不该有个假时刻 . */
            return new RepoStatus(repoId, targetPath, false, 0L, null, repository);
        }
        return new RepoStatus(repoId, targetPath, state.abnormal(),
                state.revision(), state.lastCheckedAt(), repository);
    }

    /* 职责实现 :
        取得本 repo 的 id .
    */
    /* 接口释意 :
        无输入 , 输出 repoId .
    */
    /* 接口职责 :
        供调用方与持久化层识别本状态行 .
    */
    public Long getRepoId() {
        return repoId;
    }

    /* 职责实现 :
        查询当前的目标路径可达性 .
    */
    /* 接口释意 :
        无输入 , 输出目标路径当前是否已失效 .
    */
    /* 接口职责 :
        供备份动作作为前置条件 , 供查询引擎展示状态 .
        **本读取不加锁** :
        可达性以 volatile 存放 , 读到的必是一个完整的值 , 只是可能是稍旧的一个 ;
        而"稍旧"对"能不能备份"这个判断而言 , 是可以接受的 ,
        为此把读者堵在锁外 , 反倒不划算 .
        真正不能接受的是"读到半个值"与"两个写者互相覆盖" , 这两样本锁都杜绝了 .
    */
    public boolean isAbnormal() {
        return abnormal;
    }

    /* 职责实现 :
        取得当前的变更序号 .
    */
    /* 接口释意 :
        无输入 , 输出变更序号 .
    */
    /* 接口职责 :
        供外部观察这行状态被写过多少回 , 也供将来识别陈旧写入 .
    */
    public long getRevision() {
        return revision;
    }

    /* 职责实现 :
        取得上次检查的时刻 .
    */
    /* 接口释意 :
        无输入 , 输出上次检查时刻 .
    */
    /* 接口职责 :
        供外部判断这个 repo 多久没被查过 .
        排查"自动维护还在不在跑"时 , 首先要看的就是它 .
    */
    public Instant getLastCheckedAt() {
        return lastCheckedAt;
    }

    /* 职责实现 :
        排队式地维护本状态 : 探测 , 判定 , 落库 .
    */
    /* 接口释意 :
        无输入 , 输出本次检查所发生的状态变化 .
    */
    /* 接口职责 :
        **本接口是"一次维护"的完整动作** :
        一 , 取得本组件的锁 ;
        二 , **在锁内重新探测**目标路径是否可达 ;
        三 , 判定状态是否发生了变化 ;
        四 , 落库 ( 每次检查都落 , 因为上次检查时刻也是这份数据的一部分 ) ;
        五 , 落库成功之后 , 才让内存跟上 ;
        六 , 释放锁 .
        **它采用"排队"而非"拒绝"的语义** :
        若已有一次维护在进行 , 本调用**等待**它做完 , 然后**自己再探测一次** .
        这一点很要紧 : 排队者是在**自己那一轮**才探测 ,
        所以最后一个走完的人 , 留下的就是**最后一次探测的事实** ;
        绝不会出现"较早的探测结果反而覆盖了较晚的"这种倒挂 .
        原话 : "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
        **用户手动触发走的就是这条路** :
        他要一个确切的答案 , 值得等这一等 .
        **与 tryMaintain 的分工** :
        用户手动触发用本接口 , 自动维护者用 tryMaintain ;
        前者宁可等 , 后者宁可跳过 .
        **"先落库 , 后改内存"** :
        落库失败 , 则内存里的状态原封不动 , 二者仍同源 ;
        若反过来 , 落库失败时内存已经被改了 ,
        就会出现"内存说路径异常 , 库里说路径正常"的分裂 , 那才是真正的脏 .
        **每次检查都会落一次库** , 因为上次检查时刻也是这份数据的一部分 ;
        它是一次单行写 , 代价极低 , 而换来的是库里的状态始终是真的 .
    */
    public RepoStatusChange maintain() {
        lock.lock();
        try {
            return probeAndApply();
        } finally {
            lock.unlock();
        }
    }

    /* 职责实现 :
        非阻塞式地维护本状态 : 已有维护在进行时 , 直接让路 .
    */
    /* 接口释意 :
        无输入 , 输出本次检查所发生的状态变化 ; 已有维护在进行时 , 输出空 .
    */
    /* 接口职责 :
        与 maintain 做同样的事 , 区别只在**等与不等** :
        若本组件的锁此刻被别人占着 , 本调用**立即返回空** ,
        既不排队 , 也不改变任何状态 .
        **自动维护者走的就是这条路** :
        它的职责是"定期看一眼" , 上一眼还没看完 , 这一眼就没有看的必要 ;
        等在那里只会让检查堆积 , 而在文件系统卡住的场合 , 堆积会没完没了 .
        下一轮自然会补上 .
        **返回空不是失败** : 它只表示"此刻有人在看 , 这一轮就不看了" .
    */
    public Optional<RepoStatusChange> tryMaintain() {
        if (!lock.tryLock()) {
            return Optional.empty();
        }
        try {
            return Optional.of(probeAndApply());
        } finally {
            lock.unlock();
        }
    }

    /* 职责实现 :
        接受外部已观察到的"目标路径不可达" , 直接置为异常 .
    */
    /* 接口释意 :
        无输入 , 输出本次状态变化 .
    */
    /* 接口职责 :
        典型场合 : 一次备份因目标路径失效而失败 , 那一刻本身就是一次观察 ,
        不必干等下一轮巡看 .
        **它同样走那把锁 , 同样先落库后改内存** ,
        故它与 maintain 之间不会互相覆盖 .
        **它只报告不可达 , 不报告可达** :
        判定"可达"需要一次真实探测 ,
        任何人随手报一句"可达"都是不可靠的 ;
        故"恢复"只能由 maintain / tryMaintain 的探测得出 .
    */
    public RepoStatusChange reportUnreachable() {
        lock.lock();
        try {
            return applyAbnormal(true);
        } finally {
            lock.unlock();
        }
    }

    /* 职责实现 :
        探测目标路径 , 判定变化 , 并落库 . 调用者须已持锁 .
    */
    private RepoStatusChange probeAndApply() {
        boolean reachableNow = java.nio.file.Files.exists(targetPath);
        Instant checkedAt = Instant.now();
        return applyAbnormal(!reachableNow, checkedAt);
    }

    /* 职责实现 :
        把"是否异常"这一判定落库 , 并在落库成功后才改动内存 . 调用者须已持锁 .
    */
    private RepoStatusChange applyAbnormal(boolean abnormalNow) {
        return applyAbnormal(abnormalNow, Instant.now());
    }

    /* 职责实现 :
        把"是否异常"这一判定落库 , 并在落库成功后才改动内存 . 调用者须已持锁 .
    */
    private RepoStatusChange applyAbnormal(boolean abnormalNow, Instant checkedAt) {
        /* 先记住旧值 . 落库成功之后内存就要跟上 ,
           到那时旧值已经不在了 , 故此刻必须先留下它 . */
        boolean wasAbnormal = this.abnormal;
        long nextRevision = revision + 1;
        /* 先落库 . 落库失败 , 内存里的状态原封不动 , 二者仍同源 .
           反之则会出现"内存说异常 , 库里说正常"的分裂 . */
        repository.saveRepoStatus(new RepoStatusState(repoId, abnormalNow, nextRevision, checkedAt));
        /* 落库成功 , 此时才让内存跟上 . */
        this.abnormal = abnormalNow;
        this.revision = nextRevision;
        this.lastCheckedAt = checkedAt;
        if (abnormalNow == wasAbnormal) {
            /* 状态没变 . 但序号与检查时刻已经推进 , 库里的这行仍是真的 . */
            return RepoStatusChange.UNCHANGED;
        }
        return abnormalNow ? RepoStatusChange.BECAME_ABNORMAL : RepoStatusChange.RECOVERED_NORMAL;
    }

}
