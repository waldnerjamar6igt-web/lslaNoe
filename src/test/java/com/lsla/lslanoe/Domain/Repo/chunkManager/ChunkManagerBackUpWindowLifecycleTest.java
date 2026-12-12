package com.lsla.lslanoe.Domain.Repo.chunkManager;

import org.junit.jupiter.api.Test;

import javax.sql.DataSource;
import java.nio.file.Path;
import java.util.concurrent.atomic.AtomicLong;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    chunk 备份窗口的生命周期测试 .
    它验证三件被用户明确要求的行为 :
        一 , **悲观拒绝锁** : 窗口开着的时候 , 再开窗被直接拒绝 ;
        二 , **versionId 约定** : 只有开出窗口的那次备份 , 才能保存它 ;
        三 , **看门狗兜底** : 窗口闲置过久 , 会被主动销毁 , 以防内存泄漏 .
*/
class ChunkManagerBackUpWindowLifecycleTest {

    /* 职责实现 :
        造一个可被测试驱动的 chunk 管理器 .
    */
    /* 接口释意 :
        输入时钟来源 .
    */
    /* 接口职责 :
        时钟可被测试推进 , 使"闲置超时"能被瞬间验证 ,
        而不必真的等待半小时 .
    */
    private ChunkManager newManager(AtomicLong clock) {
        return new ChunkManager(1L, new StubDataSource(), Path.of("/tmp/chunk-repo-1"), clock::get);
    }

    /* 组件释意 :
        一个什么都不做的数据源占位 .
    */
    /* 职责和边界 :
        本组测试只关心窗口的生命周期 , 不触碰数据库 ;
        故给它一个空壳 , 使 chunk 管理器得以构造出来 .
    */
    private static final class StubDataSource implements DataSource {
        @Override
        public java.sql.Connection getConnection() {
            throw new UnsupportedOperationException("本测试不触碰数据库");
        }

        @Override
        public java.sql.Connection getConnection(String username, String password) {
            throw new UnsupportedOperationException("本测试不触碰数据库");
        }

        @Override
        public <T> T unwrap(Class<T> iface) {
            throw new UnsupportedOperationException("本测试不触碰数据库");
        }

        @Override
        public boolean isWrapperFor(Class<?> iface) {
            return false;
        }

        @Override
        public java.io.PrintWriter getLogWriter() {
            return null;
        }

        @Override
        public void setLogWriter(java.io.PrintWriter out) {
        }

        @Override
        public void setLoginTimeout(int seconds) {
        }

        @Override
        public int getLoginTimeout() {
            return 0;
        }

        @Override
        public java.util.logging.Logger getParentLogger() {
            return java.util.logging.Logger.getGlobal();
        }
    }

    /* 职责实现 :
        验证窗口开着的时候 , 第二次开窗被直接拒绝 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "外界如果 在 chunkManager已经加载了一个window的情况下
                想要调用 openWindow() 会被直接拒绝 并且抛出异常 . 提示 备份正在占用缓存" .
    */
    @Test
    void 窗口开着时再开窗被拒绝() {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            ChunkBackUpWindow first = manager.openBackUpWindow(11L);
            assertNotNull(first);

            ChunkWindowBusyException e = assertThrows(ChunkWindowBusyException.class,
                    () -> manager.openBackUpWindow(22L));
            assertEquals(11L, e.getOccupyingVersionId());
            assertEquals(1L, e.getRepoId());
            assertSame(first, e.getOccupyingWindow());

            /* 拒绝之后 , 原窗口仍是当前窗口 , 未被顶替 . */
            assertSame(first, manager.currentWindow());
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        验证只有开出窗口的那次备份才能保存它 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "这里的参数传入本质是一种约定 , 我希望最打开window的version实例来保存 ,
                而不是被随便一个version保存" .
    */
    @Test
    void 别的version不能保存本窗口() {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            manager.openBackUpWindow(11L);

            /* 无关的 version 来保存 , 拒绝 . */
            assertThrows(IllegalStateException.class, () -> manager.saveWindow(22L));
            /* 窗口仍在 , 未被销毁 . */
            assertNotNull(manager.currentWindow());
        } catch (Exception e) {
            throw new RuntimeException(e);
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        验证保存之后 , 窗口即被销毁 , chunk 机制重回空闲 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "这个接口的职责就是 将window写入(写入去重后的chunk文件,并且刷新缓存) ,
                然后将window销毁" .
    */
    @Test
    void 保存之后窗口被销毁() {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            manager.openBackUpWindow(11L);
            /* 落地本身尚未实现 , 故此处只验"窗口必然被销毁"这一桩 :
               无论落地成功与否 , 窗口都不该悬着 . */
            assertThrows(UnsupportedOperationException.class, () -> manager.saveWindow(11L));
            assertNull(manager.currentWindow());
        } catch (Exception e) {
            throw new RuntimeException(e);
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        验证关闭窗口后 , chunk 机制重回空闲 , 可以再次开窗 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "如果 备份出错 , 那么外部可以调用直接销毁window" .
    */
    @Test
    void 关闭之后可以再次开窗() {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            manager.openBackUpWindow(11L);
            manager.closeWindow();
            assertNull(manager.currentWindow());

            /* 关闭是幂等的 . */
            manager.closeWindow();

            ChunkBackUpWindow again = manager.openBackUpWindow(33L);
            assertNotNull(again);
            assertEquals(33L, again.versionId());
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        验证看门狗会收走闲置过久的窗口 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "chunkManager应该有设计 如果 window长时间未被关闭 ,
                那么其应该主动将 window销毁 以防止内存泄漏问题" .
    */
    @Test
    void 看门狗收走闲置过久的窗口() throws Exception {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            manager.openBackUpWindow(11L);
            assertNotNull(manager.currentWindow());

            /* 时间推过闲置阈值 . */
            clock.set(clock.get() + ChunkManager.DEFAULT_IDLE_TIMEOUT_MILLIS + 1L);
            /* 手动触发一次巡看 , 与看门狗的定时巡看等价 . */
            invokeSweep(manager);

            assertNull(manager.currentWindow());
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        验证看门狗不会误杀仍在使用的窗口 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        判据是"闲置时长"而非"开窗时长" :
        一次合法的长时间备份 , 窗口一直是热的 , 不该被收走 .
    */
    @Test
    void 看门狗不误杀仍在使用的窗口() throws Exception {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            ChunkBackUpWindow window = manager.openBackUpWindow(11L);

            /* 时间推过闲置阈值 , 但期间窗口一直在被使用 .
               窗口的每个入口都会刷新它的活跃时间 . */
            clock.set(clock.get() + ChunkManager.DEFAULT_IDLE_TIMEOUT_MILLIS + 1L);
            window.touch();
            invokeSweep(manager);

            assertNotNull(manager.currentWindow());
            assertSame(window, manager.currentWindow());
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        验证窗口开着的时候 , 无头 chunk 扫描被直接拒绝 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        这道闸门是"扫无头 chunk 有竞写一致性问题的"的实际形态 :
        备份期间 , 窗口里暂存的 chunk 尚未落表 ,
        此刻扫过去 , 它们会被误判成无头 , 连同刚写下的文件一并删掉 .
        原话 : "这个接口本质上有一定的竞写下的一致性问题 ,
                需要后面仔细斟酌一下" ;
               "备份期间 , 其边界就是 清理无头chunk单靠其一个无法完成" .
        **它与开窗同在一个监视器上** , 故二者不可能同时进行 ;
        窗口开着 , 扫描便被拒绝 , 返回 0 .
    */
    @Test
    void 窗口开着时无头chunk扫描被拒绝() throws Exception {
        AtomicLong clock = new AtomicLong(1_000L);
        ChunkManager manager = newManager(clock);
        try {
            manager.openBackUpWindow(11L);

            /* 窗口开着 : 扫描被拒 , 不该有任何动作 . */
            assertEquals(0, manager.sweepHeadlessChunks());

            /* 窗口关掉之后 , 扫描才被放行 .
               它此刻尚未实现 , 故抛出待补异常 . */
            manager.closeWindow();
            assertThrows(UnsupportedOperationException.class, () -> manager.sweepHeadlessChunks());
        } catch (Exception e) {
            throw new RuntimeException(e);
        } finally {
            manager.close();
        }
    }

    /* 职责实现 :
        触发一次看门狗巡看 .
    */
    /* 接口释意 :
        输入被测的 chunk 管理器 .
    */
    /* 接口职责 :
        巡看动作是私有的 , 故借反射触发 , 与定时巡看走同一条路径 .
    */
    private void invokeSweep(ChunkManager manager) throws Exception {
        var m = ChunkManager.class.getDeclaredMethod("sweepIdleWindow");
        m.setAccessible(true);
        m.invoke(manager);
    }

}
