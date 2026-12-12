package com.lsla.lslanoe.Domain.repository.common.chunk;

import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;

/* 组件释意 :
    chunk 窗口看门狗 .
    这是一个**无状态的静态工具类** : 它不持有任何数据 ,
    只提供"把一个待巡看的窗口交给我 , 到点我替你看一眼"这一个动作 .
    **它为何是静态方法 , 而非一个对象** :
    它原本是一个持有"巡看动作"与"阈值提供方式"的组件 ;
    现在它只需要一个全局的定时调度器 , 以及一份"待巡看窗口"的登记 ,
    全部可以由静态成员承载 , 无须谁去构造它 , 谁去持有它 .
    原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
    **它取代了原 ChunkWindowWatchdog 组件** :
    原设计里 , 看门狗由 ChunkManager 持有 , 随其一同生灭 ;
    现改为 : **它是全局的一个工具** ,
    Repo 在开窗时向它登记 , 在关窗时向它销账 ,
    在本 Repo 被销毁时 , 它自己会随最后一个登记项消失而停摆 .
    原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
            不需要用什么 engine和 manager帮助其管理其数据" .

    **它要防的是什么** :
    备份线程若中途夭折 , 窗口就会被永远遗弃 :
        一 , 本 Repo 的 chunk 机制将永远被占着 , 下一次备份再也开不了窗 ;
        二 , 窗口连同它暂存的那一堆 chunk 哈希 , 会一直留在内存里 .
    上层虽有 closeWindow 可用 , 但"上游保证失败必关闭"这件事 , 靠约定是靠不住的 .
    故由本工具来兜底 : 窗口闲置过久 , 便主动销毁 .

    **它按"闲置时长"判断 , 而非"开窗时长"** :
    备份期间各 File 持续在窗口上登记 chunk 、 查身份快照 , 窗口一直是"热"的 ,
    无论这次备份花了多久 ;
    只有当备份线程死掉 , 窗口被彻底遗弃时 , 它才会凉下来 .
    这样 , 一次合法的长时间备份不会被误杀 , 而一个泄漏的窗口总会被收走 .
    原话 : "chunkManager应该有设计 如果 window长时间未被关闭 , 那么其应该主动将 window销毁
            以防止内存泄漏问题"

    **它销毁窗口 , 等同于关闭窗口** :
    窗口中的一切都只是暂存 , 从未触及仓库 ; 销毁即丢弃 , 仓库分毫不动 .
*/
/* 影射的数据 :
    无 . 本类不持有任何数据 . 待巡看的窗口由调用方登记进来 ,
    巡看完毕即销账 .
*/
/* 拥有的状态 :
    一 , **待巡看的窗口登记** . 一个以窗口为键的表 ;
        登记项由调用方在开窗时加入 , 在关窗时移除 .
    二 , **调度器** . 一个单线程的定时调度器 , 承载巡看 .
        它是常驻的 , 但线程为守护线程 : 它不该拖住整个 JVM 的退出 .
*/
/* 职责和边界 :
    1. 接受一份待巡看的窗口 , 使其此后受闲置超时保护 .
    2. 接受一份销账 , 使某个窗口不再受保护 .
    3. 定期巡看 , 到点且窗口已闲置过久时 , 把它销毁 .
    4. 边界 : **不直接销毁窗口** . 它只报告 , 由持有者裁决 .
    5. 边界 : 不触碰 chunk 仓库与引用表 , 它只是时间的守望者 .
    6. 边界 : 不排队 , 不重试 . 一次巡看只作一次判断 .
    7. 边界 : **不保证定时器的绝对精度** .
       巡看间隔与闲置阈值都是量级 , 不是硬实时的承诺 ;
       一个刚过阈值的窗口 , 可能被推迟到下一个巡看周期才被收走 .
       这对"防内存泄漏"完全够用 —— 泄漏的窗口早收一刻晚收一刻 , 都不影响正确性 .
*/
/* 一致性 :
    **本工具本身不产生竞写 , 但它裁决的对象正处在竞写之中** .
    一 , **巡看与关窗可能撞上** :
        看门狗正要销毁 , 而持有者恰好在此刻正常地保存了窗口 .
        若不加防护 , 会出现"窗口已被保存 , 看门狗又把它清掉"的重复 ,
        虽不至于损坏数据 ( 保存已落地 , 销毁只是丢弃暂存区 ) ,
        但会让持有者的状态判断出错 .
        故巡看动作**必须与持有者的关窗动作互斥** ,
        由持有者以自己的锁来保证 .
    二 , **巡看动作本身绝不能因异常而死** :
        若巡看抛了异常 , 定时任务会被取消 , 看门狗就此哑掉 ,
        窗口也就永远不会被收走 —— 恰与本工具存在的目的相反 .
        故异常一律就地吞掉 , 只记进日志 , 让巡看继续下去 .
    三 , **销毁的语义是"丢弃"而非"回滚"** :
        窗口里的一切都只是暂存 , 从未触及仓库 ;
        故销毁不会留下半个状态 , 它只是把还没落地的东西扔掉 .
*/
public final class ChunkWindowWatchdog {

    /* 巡看间隔 . 默认一分钟 : 比闲置阈值小得多 , 使超时能被及时发现 ;
       又不至于频繁惊动被看管者 . */
    private static final long DEFAULT_SWEEP_INTERVAL_MILLIS = 60L * 1000L;

    /* 窗口闲置多久会被销毁 . 默认半小时 .
       足够宽容 : 一次长时间的备份不会因此被误杀 ;
       也足够勤快 : 一个泄漏的窗口不会赖上太久 . */
    public static final long DEFAULT_IDLE_TIMEOUT_MILLIS = 30L * 60L * 1000L;

    /* 待巡看的窗口 . 以窗口自身为键 , 值是它过期时的处置动作 ,
       也就是持有者交给本工具的一个"请替我关掉这个窗口"的回调 .
       用 IdentityHashMap : 窗口按身份登记 , 不依赖其 equals . */
    private static final java.util.Map<ChunkBackUpWindow, Runnable> WATCHED =
            java.util.Collections.synchronizedMap(new java.util.IdentityHashMap<>());

    /* 调度器 . 单线程 , 且线程为守护线程 : 它不该拖住整个 JVM 的退出 .
       它是惰性创建的 : 没有任何窗口被登记时 , 就没有线程存在 . */
    private static volatile ScheduledExecutorService scheduler;

    /* 巡看是否已经在跑 . 避免重复安排 . */
    private static final java.util.concurrent.atomic.AtomicBoolean STARTED =
            new java.util.concurrent.atomic.AtomicBoolean(false);

    private ChunkWindowWatchdog() {
    }

    /* 职责实现 :
        把一个窗口交来看门狗 , 使其此后受闲置超时保护 .
    */
    /* 接口释意 :
        输入待保护的窗口 , 以及它过期时应当执行的处置动作 .
    */
    /* 接口职责 :
        调用方在开窗之后调用它 . 巡看线程在第一次登记时才被创建 ,
        之后一直常驻 , 直到 JVM 退出 .
        **处置动作由调用方给出 , 因为只有调用方知道自己的锁** :
        销毁窗口必须与"保存窗口"互斥 , 而那把锁在调用方手里 ;
        看门狗若自己去动窗口 , 就可能与调用方同时操作 , 反而制造竞写 .
        幂等 : 同一窗口重复登记 , 处置动作以最后一次为准 .
    */
    /* 一致性 :
        竞写 : **存在** . 登记表是同步的 , 故登记与销账互不撕裂 .
        原子性 : 单次登记是原子的 .
    */
    public static void watch(ChunkBackUpWindow window, Runnable onExpire) {
        if (window == null) {
            return;
        }
        WATCHED.put(window, onExpire == null ? () -> { } : onExpire);
        ensureScheduler();
    }

    /* 职责实现 :
        把一个窗口从看门狗的视野中撤下 .
    */
    /* 接口释意 :
        输入要销账的窗口 .
    */
    /* 接口职责 :
        调用方在窗口被保存或被关闭之后调用它 .
        **它必须被调用** :
        否则窗口会一直留在登记表里 , 直到被巡看收走 ;
        而一个已经被正常保存的窗口 , 不该再被看门狗惦记 .
        幂等 .
    */
    /* 一致性 :
        竞写 : 存在 . 表是同步的 .
        原子性 : 单次销账是原子的 .
    */
    public static void unwatch(ChunkBackUpWindow window) {
        if (window == null) {
            return;
        }
        WATCHED.remove(window);
    }

    /* 职责实现 :
        巡看当前窗口 : 若它已闲置过久 , 主动销毁 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        **它由定时调度器调用** .
        它遍历登记表 , 逐个算闲置时长 ; 超过阈值的 , 便把它移除 ,
        并**回调持有者**去销毁它 .
        **销毁动作交回持有者** , 因为只有持有者知道自己的锁 ,
        才能保证"销毁"与"保存"不撞车 ;
        看门狗若自己去动窗口 , 就可能与持有者同时操作 , 反而制造了竞写 .
        原话 : "它不直接触碰窗口 : 它只负责'到点了没有'这一判断 ,
                真正的销毁交由 ChunkManager 执行 , 因为只有 ChunkManager 才是窗口的持有者" ;
               该组件现已解散 , 窗口的持有者是 Repo , 故销毁动作交回 Repo 执行 .
    */
    /* 一致性 :
        竞写 : **存在** . 巡看与持有者的关窗可能撞上 ,
               故销毁必须由持有者在自己的锁内完成 .
        原子性 : 单个窗口的处置是原子的 .
    */
    public static void sweep() {
        long now = System.currentTimeMillis();
        java.util.Map<ChunkBackUpWindow, Runnable> expired = new java.util.LinkedHashMap<>();
        synchronized (WATCHED) {
            for (java.util.Map.Entry<ChunkBackUpWindow, Runnable> entry : WATCHED.entrySet()) {
                if (now - entry.getKey().lastActiveAtMillis() >= DEFAULT_IDLE_TIMEOUT_MILLIS) {
                    expired.put(entry.getKey(), entry.getValue());
                }
            }
            expired.keySet().forEach(WATCHED::remove);
        }
        expired.forEach((window, action) -> expire(window, action));
    }

    /* 职责实现 :
        处置一个已闲置过久的窗口 .
    */
    /* 接口释意 :
        输入已过期的窗口 .
    */
    /* 接口职责 :
        它把窗口交给它的持有者去销毁 .
        **持有者是 Repo** : Repo 持有窗口 , 也持有那把锁 ;
        故由 Repo 来执行"关闭" , 才能与"保存"互斥 .
    */
    private static void expire(ChunkBackUpWindow window, Runnable action) {
        java.util.logging.Logger.getLogger(ChunkWindowWatchdog.class.getName())
                .warning("chunk 窗口闲置过久 , 已主动销毁: version "
                        + window.versionId() + " , 闲置 "
                        + (System.currentTimeMillis() - window.lastActiveAtMillis()) + " 毫秒");
        try {
            action.run();
        } catch (RuntimeException e) {
            /* 处置失败不应拖垮巡看 . */
            java.util.logging.Logger.getLogger(ChunkWindowWatchdog.class.getName())
                    .warning("chunk 窗口过期处置时出错 , 已忽略 : " + e);
        }
    }

    /* 职责实现 :
        确保巡看线程已经启动 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        惰性创建调度器 , 并安排周期巡看 .
        **它只安排一次** : 调度器自身会按固定间隔重复执行 ,
        无须每次登记都重新安排 .
    */
    private static void ensureScheduler() {
        if (!STARTED.compareAndSet(false, true)) {
            return;
        }
        ScheduledExecutorService s = Executors.newSingleThreadScheduledExecutor(r -> {
            Thread t = new Thread(r, "chunk-window-watchdog");
            /* 守护线程 : 它不该拖住整个 JVM 的退出 . */
            t.setDaemon(true);
            return t;
        });
        scheduler = s;
        s.scheduleWithFixedDelay(() -> {
            try {
                sweep();
            } catch (RuntimeException e) {
                /* 巡看绝不能因异常而死 , 否则看门狗就此哑掉 . */
                java.util.logging.Logger.getLogger(ChunkWindowWatchdog.class.getName())
                        .warning("chunk 窗口看门狗巡看时出错 , 已忽略 : " + e);
            }
        }, DEFAULT_SWEEP_INTERVAL_MILLIS, DEFAULT_SWEEP_INTERVAL_MILLIS, TimeUnit.MILLISECONDS);
    }

}
