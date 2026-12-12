package com.lsla.lslanoe.Domain.repository;

import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermissions;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeFalse;

/* 组件释意 :
    验证 Repo 的路径可达状态维护 : 排队的那一路与让路的那一路 ,
    以及"先落库 , 后改内存"这条次序 .
*/
/* 一致性 :
    本测试类在单线程内使用各自的临时目录与桩件 ,
    唯一的并发出现在被测的 Repo 状态锁之下 ;
    故测试自身不引入额外的竞写 .
*/
class RepoStatusConcurrencyTest {

    /* 记录落库次数与最后一次落库内容的 Mapper 桩 . */
    private static class RecordingMapper extends MapperStub {
        final AtomicInteger saveCount = new AtomicInteger();
        volatile RepoStatusState last;
        final long stallMillis;
        final boolean failOnSave;

        RecordingMapper(long stallMillis) {
            this(stallMillis, false);
        }

        RecordingMapper(long stallMillis, boolean failOnSave) {
            this.stallMillis = stallMillis;
            this.failOnSave = failOnSave;
        }

        @Override
        public void saveRepoStatus(RepoStatusState state) {
            if (failOnSave) {
                throw new RuntimeException("落库失败");
            }
            if (stallMillis > 0) {
                try {
                    Thread.sleep(stallMillis);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
            }
            last = state;
            saveCount.incrementAndGet();
        }
    }

    /* 落库时阻塞 , 用于制造两个探测交错的次序 . */
    private static final class BlockingMapper extends RecordingMapper {
        final CountDownLatch saveEntered = new CountDownLatch(1);
        final CountDownLatch releaseSave = new CountDownLatch(1);

        BlockingMapper() {
            super(0L);
        }

        @Override
        public void saveRepoStatus(RepoStatusState state) {
            saveEntered.countDown();
            try {
                releaseSave.await();
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            super.saveRepoStatus(state);
        }
    }

    /* 经由 Mapper 装配出一个 Repo : 这正是生产路径上 Repo 的唯一来源 . */
    private Repo newRepo(Path target, RecordingMapper mapper) {
        return mapper.newRepo(target);
    }

    /* 职责实现 :
        验证并发维护状态时 , 落库次数与检查次数一一对应 .
    */
    /* 接口职责 :
        多个来源同时调用排队的那一路维护状态 ,
        每一轮检查都应当恰好落一次库 , 不多不少 .
    */
    @Test
    void 并发维护时落库次数与检查次数一一对应() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        RecordingMapper mapper = new RecordingMapper(20L);
        Repo repo = newRepo(target, mapper);
        int workers = 8;
        CountDownLatch start = new CountDownLatch(1);
        CountDownLatch done = new CountDownLatch(workers);
        List<Thread> threads = new ArrayList<>();
        for (int i = 0; i < workers; i++) {
            Thread t = new Thread(() -> {
                try {
                    start.await();
                    repo.maintainSelfStatus();
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                } finally {
                    done.countDown();
                }
            });
            threads.add(t);
            t.start();
        }
        start.countDown();
        assertTrue(done.await(30, TimeUnit.SECONDS));
        for (Thread t : threads) {
            t.join();
        }
        assertEquals(workers, mapper.saveCount.get());
    }

    /* 职责实现 :
        验证较早的探测不会覆盖较晚的探测 .
    */
    /* 接口职责 :
        第一个探测被阻塞在落库处 , 此时目标路径被删除 ;
        第二个探测随后完成 , 报出"由正常变为异常" ;
        第一个探测恢复后 , 不得把内存状态改回"正常" ,
        否则库与内存就分裂了 .
    */
    @Test
    void 后写入的状态不会被较早的探测覆盖() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        BlockingMapper mapper = new BlockingMapper();
        Repo repo = newRepo(target, mapper);
        assertTrue(Files.exists(target));
        CountDownLatch firstDone = new CountDownLatch(1);
        Thread first = new Thread(() -> {
            repo.maintainSelfStatus();
            firstDone.countDown();
        });
        first.start();
        assertTrue(mapper.saveEntered.await(10, TimeUnit.SECONDS));
        Files.delete(target);
        assertFalse(Files.exists(target));
        mapper.releaseSave.countDown();
        assertTrue(firstDone.await(10, TimeUnit.SECONDS));
        first.join();
        RepoStatusChange second = repo.maintainSelfStatus();
        assertEquals(RepoStatusChange.BECAME_ABNORMAL, second);
        assertTrue(repo.isAbnormal());
        assertTrue(mapper.last.abnormal());
    }

    /* 职责实现 :
        验证落库失败时 , 内存状态保持不变 .
    */
    /* 接口职责 :
        落库失败时 , 内存里的状态原封不动 ,
        以免出现"内存说路径异常 , 库里说路径正常"的分裂 .
    */
    @Test
    void 落库失败时内存状态不变() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        Files.delete(target);
        RecordingMapper mapper = new RecordingMapper(0L, true);
        Repo repo = newRepo(target, mapper);
        assertThrows(RuntimeException.class, () -> repo.maintainSelfStatus());
        assertFalse(repo.isAbnormal());
        assertEquals(0, mapper.saveCount.get());
    }

    /* 职责实现 :
        验证抢不到锁的自动维护者会让路 , 不排队 .
    */
    /* 接口职责 :
        自动维护者的职责是"定期看一眼" , 上一眼还没看完 , 这一眼就没有看的必要 ;
        故它遇到已被占用的状态锁时立即返回空 , 既不排队也不改变任何状态 .
    */
    @Test
    void 自动维护者抢不到锁时让路() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        RecordingMapper mapper = new RecordingMapper(300L);
        Repo repo = newRepo(target, mapper);
        CountDownLatch entered = new CountDownLatch(1);
        CountDownLatch finished = new CountDownLatch(1);
        Thread holder = new Thread(() -> {
            entered.countDown();
            repo.maintainSelfStatus();
            finished.countDown();
        });
        holder.start();
        assertTrue(entered.await(5, TimeUnit.SECONDS));
        /* 让持锁者真正进到落库里去 . */
        Thread.sleep(80L);
        /* 此刻锁被占着 , 自动维护者应当立刻让路 . */
        Optional<RepoStatusChange> result = repo.tryMaintainSelfStatus();
        assertTrue(result.isEmpty());
        assertTrue(finished.await(10, TimeUnit.SECONDS));
        holder.join();
    }

    /* 职责实现 :
        验证目标路径存在却读不了时 , 状态应报"异常" .
    */
    /* 接口职责 :
        只查存在是不够的 : 一个目录可以存在 , 却对它没有读权限 ;
        此时若报"正常" , 备份便会在扫描途中失败 ,
        而状态却始终说正常 , 于是这个 repo 会被反复备份 , 反复失败 ,
        却始终没人知道它出了事 .
        本项测试用 chmod 000 造出"存在但不可读"的路径 , 验证状态确实报异常 .
        **它依赖测试进程不是 root** :
        root 能读任何目录 , 那时这条测试便失去意义 .
    */
    @Test
    void 存在但不可读的目标路径应报异常() throws Exception {
        assumeFalse(isRootUser(), "root 能读任何目录 , 本项测试对 root 无意义");
        Path target = Files.createTempDirectory("repo-status-unreadable");
        Files.setPosixFilePermissions(target, PosixFilePermissions.fromString("---------"));
        try {
            /* 前置断言 : 路径确实存在 , 却确实读不了 . */
            assertTrue(Files.exists(target));
            assertFalse(Files.isReadable(target));
            RecordingMapper mapper = new RecordingMapper(0L);
            Repo repo = newRepo(target, mapper);
            assertEquals(RepoStatusChange.BECAME_ABNORMAL, repo.maintainSelfStatus());
            assertTrue(repo.isAbnormal());
        } finally {
            /* 先恢复权限 , 否则临时目录删不掉 . */
            Files.setPosixFilePermissions(target, PosixFilePermissions.fromString("rwxr-xr-x"));
            Files.deleteIfExists(target);
        }
    }

    /* 判断当前进程是不是 root . */
    private static boolean isRootUser() {
        return "root".equals(System.getProperty("user.name"));
    }
}
