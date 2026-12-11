package com.lsla.lslanoe.Domain.Repo.chunkManager;

import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.function.LongSupplier;

/* 组件释意 :
    chunk 窗口看门狗 .
    它是 ChunkManager 的一名常驻巡看者 , 专门盯着那个"当前打开的 chunk 备份窗口" ,
    看它是不是被彻底遗弃了 .
    原话 : "chunkManager应该有设计 如果 window长时间未被关闭 , 那么其应该主动将 window销毁
            以防止内存泄漏问题"

    **它要防的是什么** :
    备份线程若中途夭折 , 窗口就会被永远遗弃 :
        一 , 本 Repo 的 chunk 机制将永远被占着 , 下一次备份再也开不了窗 ;
        二 , 窗口连同它暂存的那一堆 chunk 哈希 , 会一直留在内存里 .
    上层虽有 closeWindow() 可用 , 但"上游保证失败必关闭"这件事 , 靠约定是靠不住的 .
    故由本组件来兜底 : 窗口闲置过久 , 便主动销毁 .

    **它按"闲置时长"判断 , 而非"开窗时长"** :
    备份期间各 File 持续在窗口上登记 chunk 、 查身份快照 , 窗口一直是"热"的 ,
    无论这次备份花了多久 ;
    只有当备份线程死掉 , 窗口被彻底遗弃时 , 它才会凉下来 .
    这样 , 一次合法的长时间备份不会被误杀 , 而一个泄漏的窗口总会被收走 .

    **它销毁窗口 , 等同于 closeWindow** :
    窗口中的一切都只是暂存 , 从未触及仓库 ; 销毁即丢弃 , 仓库分毫不动 .

    **它不直接触碰窗口** :
    它只负责"到点了没有"这一判断 , 真正的销毁交由 ChunkManager 执行 ,
    因为只有 ChunkManager 才是窗口的持有者 .
*/
/* 持有的数据 :
    一 , **巡看动作** . 到点时调用 , 由 ChunkManager 提供 .
    二 , **闲置阈值** . 由 ChunkManager 提供 , 使阈值可被调整 .
    三 , **调度器** . 一个单线程的定时调度器 , 承载巡看 .
    四 , **巡看间隔** . 看门狗多久看一次 .
*/
/* 拥有的状态 :
    一 , 调度器是否已启动 .
    二 , 调度器是否已关闭 .
*/
/* 职责和边界 :
    1. 定期巡看 , 到点且窗口已闲置过久时 , 让 ChunkManager 销毁它 .
    2. 边界 : **不直接销毁窗口** . 它只报告 , 由持有者裁决 .
    3. 边界 : 不触碰 chunk 仓库与引用表 , 它只是时间的守望者 .
    4. 边界 : 不排队 , 不重试 . 一次巡看只作一次判断 .
    5. 边界 : 关闭后便不再巡看 . 组件销毁时应当关闭它 ,
       否则调度线程会一直活着 .
*/
final class ChunkWindowWatchdog {

    /* 巡看间隔 . 默认一分钟 : 比闲置阈值小得多 , 使超时能被及时发现 ;
       又不至于频繁惊动被看管者 . */
    private static final long DEFAULT_SWEEP_INTERVAL_MILLIS = 60L * 1000L;

    /* 巡看动作 . 到点时调用 , 由 ChunkManager 提供 . */
    private final Runnable sweepAction;

    /* 闲置阈值 . 由 ChunkManager 提供 , 使阈值可被调整 . */
    private final LongSupplier idleTimeoutSupplier;

    /* 调度器 . 单线程 , 且线程为守护线程 : 它不该拖住整个 JVM 的退出 . */
    private final ScheduledExecutorService scheduler;

    /* 巡看间隔 . */
    private final long sweepIntervalMillis;

    /* 看门狗是否已经关闭 . */
    private volatile boolean closed;

    /* 职责实现 :
        构造一个 chunk 窗口看门狗 .
    */
    /* 接口释意 :
        输入巡看动作与闲置阈值的提供方式 .
    */
    /* 接口职责 :
        把"到点了没有"与"闲置了没有"两件事都交给外部 ,
        使看门狗自身不必知道窗口为何物 .
    */
    ChunkWindowWatchdog(Runnable sweepAction, LongSupplier idleTimeoutSupplier) {
        this(sweepAction, idleTimeoutSupplier, DEFAULT_SWEEP_INTERVAL_MILLIS);
    }

    /* 职责实现 :
        构造一个 chunk 窗口看门狗 , 并指定它的巡看间隔 .
    */
    /* 接口释意 :
        输入巡看动作 , 闲置阈值的提供方式 , 以及巡看间隔 .
    */
    /* 接口职责 :
        供测试缩短巡看间隔 , 使"看门狗确实会收走窗口"这一行为可被验证 ,
        而不必真的等待半小时 .
    */
    ChunkWindowWatchdog(Runnable sweepAction, LongSupplier idleTimeoutSupplier,
            long sweepIntervalMillis) {
        this.sweepAction = java.util.Objects.requireNonNull(sweepAction, "sweepAction");
        this.idleTimeoutSupplier = java.util.Objects.requireNonNull(idleTimeoutSupplier, "idleTimeoutSupplier");
        this.sweepIntervalMillis = sweepIntervalMillis;
        this.scheduler = Executors.newSingleThreadScheduledExecutor(r -> {
            Thread t = new Thread(r, "chunk-window-watchdog");
            /* 守护线程 : 它不该拖住整个 JVM 的退出 . */
            t.setDaemon(true);
            return t;
        });
    }

    /* 职责实现 :
        启动巡看 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        让看门狗从此常驻 , 按巡看间隔定期醒来 .
        **重复启动是无害的** : 幂等 .
    */
    synchronized void start() {
        if (closed) {
            return;
        }
        scheduler.scheduleWithFixedDelay(this::sweep, sweepIntervalMillis,
                sweepIntervalMillis, TimeUnit.MILLISECONDS);
    }

    /* 职责实现 :
        执行一次巡看 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        **巡看本身绝不能因异常而死** :
        若巡看抛了异常 , 定时任务会被取消 , 看门狗就此哑掉 ,
        窗口也就永远不会被收走 —— 恰与本组件存在的目的相反 .
        故异常一律就地吞掉 , 只记进日志 , 让巡看继续下去 .
    */
    private void sweep() {
        try {
            sweepAction.run();
        } catch (RuntimeException e) {
            java.util.logging.Logger.getLogger(ChunkWindowWatchdog.class.getName())
                    .warning("chunk 窗口看门狗巡看时出错 , 已忽略 : " + e);
        }
    }

    /* 职责实现 :
        关闭看门狗 , 使它不再巡看 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        组件销毁时应当调用它 , 否则调度线程会一直活着 .
        幂等 .
    */
    synchronized void close() {
        if (closed) {
            return;
        }
        closed = true;
        scheduler.shutdownNow();
    }

    /* 职责实现 :
        取得当前的闲置阈值 .
    */
    /* 接口释意 :
        无输入 , 输出闲置阈值 ( 毫秒 ) .
    */
    /* 接口职责 :
        供巡看时判断窗口是否已经凉透 .
    */
    long idleTimeoutMillis() {
        return idleTimeoutSupplier.getAsLong();
    }

}
