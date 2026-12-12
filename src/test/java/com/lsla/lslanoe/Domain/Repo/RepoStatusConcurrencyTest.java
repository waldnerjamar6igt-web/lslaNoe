package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Persistence.Repository;
import com.lsla.lslanoe.Domain.Repo.Enum.RepoStatusChange;
import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeFalse;

/* 组件释意 :
    RepoStatus 的并发一致性测试 .
    它验证三件事 :
        一 , **排队者不会把较旧的探测结果覆盖到较新的上面** ;
        二 , **落库次数与检查次数一一对应** , 不多不少 ;
        三 , **内存与数据库始终同源** .
    原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
            因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
            竞争写入下 的一致性问题" .
*/
class RepoStatusConcurrencyTest {

    /* 职责实现 :
        造一个只记住"落过几次库 , 最后一次是什么"的状态仓库 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        本组测试不触碰真实数据库 , 只关心落库的次序与次数 .
        它同时充当一把"慢镜头" : 落库动作会短暂停住 ,
        使两个维护者必然撞在一起 .
    */
    private static class RecordingRepository implements Repository {

        /* 落库次数 . */
        final AtomicInteger saveCount = new AtomicInteger();

        /* 最后一次落库的内容 . */
        volatile Repository.RepoStatusState last;

        /* 落库时的停顿 . 用来把并发窗口撑开 . */
        final long stallMillis;

        /* 是否让落库失败 . 用于验证"先落库 , 后改内存" . */
        final boolean failOnSave;

        RecordingRepository(long stallMillis) {
            this(stallMillis, false);
        }

        RecordingRepository(long stallMillis, boolean failOnSave) {
            this.stallMillis = stallMillis;
            this.failOnSave = failOnSave;
        }

        @Override
        public void saveRepoStatus(Repository.RepoStatusState state) {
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
            /* 落库次数与落库内容 , 都在同一处更新 , 不会撕裂 . */
            last = state;
            saveCount.incrementAndGet();
        }

        @Override
        public Repository.RepoStatusState loadRepoStatus(Long repoId) {
            return initial;
        }

        /* 装载时的初始状态 . */
        volatile Repository.RepoStatusState initial;

        /* 其余接口 , 本组测试一概不碰 . */
        @Override public Repo generateRepo(Path targetPath) { throw new UnsupportedOperationException(); }
        @Override public Version generateVersion(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public List<Repo> loadRepos() { throw new UnsupportedOperationException(); }
        @Override public Version loadVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void saveVersion(Version version) { throw new UnsupportedOperationException(); }
        @Override public List<String> listChunkHashesOfVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void removeVersion(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void saveRepo(Repo repo) { throw new UnsupportedOperationException(); }
        @Override public void removeRepo(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public boolean isRepoRemoved(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public boolean isVersionRemoved(Long repoId, Long versionId) { throw new UnsupportedOperationException(); }
        @Override public void refreshVersion(Version version) { throw new UnsupportedOperationException(); }
        @Override public AutoBackupState loadAutoBackupState(Long repoId) { throw new UnsupportedOperationException(); }
        @Override public void saveAutoBackupState(AutoBackupState state) { throw new UnsupportedOperationException(); }
        @Override public List<Long> listVersionIds(Long repoId) { throw new UnsupportedOperationException(); }
    }

    /* 职责实现 :
        验证并发维护时 , 落库次数与检查次数一一对应 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        多个维护者同时涌上来 , 每一个都应当各落一次库 ,
        不该有谁被悄悄吞掉 , 也不该有谁落了两次 .
    */
    @Test
    void 并发维护时落库次数与检查次数一一对应() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        RecordingRepository repository = new RecordingRepository(20L);
        RepoStatus status = RepoStatus.load(1L, target, repository);

        int workers = 8;
        CountDownLatch start = new CountDownLatch(1);
        CountDownLatch done = new CountDownLatch(workers);
        List<Thread> threads = new ArrayList<>();
        for (int i = 0; i < workers; i++) {
            Thread t = new Thread(() -> {
                try {
                    start.await();
                    status.maintain();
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

        assertEquals(workers, repository.saveCount.get());
    }

    /* 职责实现 :
        验证目标路径存在却读不了时 , 状态应报"异常" .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "检查repo所影射的备份目标路径是否可以达到 ,
                是否有权限对文件进行读取操作" .
        **只查存在是不够的** :
        一个目录可以存在 , 却对它没有读权限 ;
        若此时报"正常" , 备份便会在扫描途中失败 ,
        而状态却始终说正常 , 于是这个 repo 被反复备份 , 反复失败 , 却没人知道出了事 .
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

            RecordingRepository repository = new RecordingRepository(0L);
            RepoStatus status = RepoStatus.load(1L, target, repository);

            assertEquals(RepoStatusChange.BECAME_ABNORMAL, status.maintain());
            assertTrue(status.isAbnormal());
        } finally {
            /* 先恢复权限 , 否则临时目录删不掉 . */
            Files.setPosixFilePermissions(target, PosixFilePermissions.fromString("rwxr-xr-x"));
            Files.deleteIfExists(target);
        }
    }

    /* 职责实现 :
        判断当前进程是不是 root .
    */
    /* 接口释意 :
        无输入 , 输出当前进程是否以 root 身份运行 .
    */
    /* 接口职责 :
        root 能读任何目录 , 故"不可读"这一状态造不出来 ,
        那时相关测试必须跳过 , 而不是假装通过 .
    */
    private static boolean isRootUser() {
        return "root".equals(System.getProperty("user.name"));
    }

    /* 组件释意 :
        一个能把落库动作卡在某个点上放行的状态仓库 .
    */
    /* 职责和边界 :
        它让"第一次落库"停在半路 , 直到测试显式放行 ,
        从而使"探测发生在前 , 落库发生在后"这件事 , 被确定地制造出来 .
    */
    private static final class BlockingRepository extends RecordingRepository {

        /* 第一次落库已进入 . */
        final CountDownLatch saveEntered = new CountDownLatch(1);

        /* 放行第一次落库 . */
        final CountDownLatch releaseSave = new CountDownLatch(1);

        BlockingRepository() {
            super(0L);
        }

        @Override
        public void saveRepoStatus(Repository.RepoStatusState state) {
            saveEntered.countDown();
            try {
                releaseSave.await();
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            super.saveRepoStatus(state);
        }
    }

    /* 职责实现 :
        验证排队者一定是在自己那一轮才探测 , 后写入的次序不会倒挂 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        这是本组件的核心保证 :
        "最后走完的人 , 留下的就是最后一次探测的事实" .
        做法 : 让第一个维护者卡在落库上 ,
        此时目标路径被删除 , 第二个维护者才得以进场 ;
        若第二个维护者用的是"进来就按旧值写回"的写法 ,
        那么第一个维护者恢复之后 , 反而会把"路径不可达"这个更新的事实盖掉 .
        正确实现下 , 最终落库的必然是"路径不可达" .
    */
    @Test
    void 后写入的状态不会被较早的探测覆盖() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        BlockingRepository repository = new BlockingRepository();
        RepoStatus status = RepoStatus.load(1L, target, repository);

        /* 目标此刻是存在的 , 故第一次探测的结果是"正常" . */
        assertTrue(Files.exists(target));

        CountDownLatch firstDone = new CountDownLatch(1);
        Thread first = new Thread(() -> {
            status.maintain();
            firstDone.countDown();
        });
        first.start();

        /* 等第一个维护者**探测完毕** , 正卡在落库上 .
           此刻它已经看过了"目标存在"这个事实 . */
        assertTrue(repository.saveEntered.await(10, TimeUnit.SECONDS));

        /* 趁第一个还在路上 , 把目标删掉 . */
        Files.delete(target);
        assertFalse(Files.exists(target));

        /* 放行第一个维护者 , 让它走完 . */
        repository.releaseSave.countDown();
        assertTrue(firstDone.await(10, TimeUnit.SECONDS));
        first.join();

        /* 第二个维护者 : 它在自己那一轮才探测 , 看见的是"目标已消失" . */
        RepoStatusChange second = status.maintain();

        /* 第二次探测看见的是"目标已消失" , 故它应当报告"变为异常" . */
        assertEquals(RepoStatusChange.BECAME_ABNORMAL, second);
        /* 内存与库 , 必须都停在"异常"这一事实 . */
        assertTrue(status.isAbnormal());
        assertTrue(repository.last.abnormal());
    }

    /* 职责实现 :
        验证落库失败时 , 内存里的状态原封不动 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        本组件坚持"先落库 , 后改内存" .
        若反过来 , 落库失败时内存已经被改了 ,
        就会出现"内存说路径异常 , 库里说路径正常"的分裂 .
    */
    @Test
    void 落库失败时内存状态不变() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        Files.delete(target);

        RecordingRepository repository = new RecordingRepository(0L, true);
        RepoStatus status = RepoStatus.load(1L, target, repository);

        assertThrows(RuntimeException.class, () -> status.maintain());

        /* 落库没成功 , 内存就仍停在旧值"正常" . */
        assertFalse(status.isAbnormal());
        /* 一次落库都不该发生 . */
        assertEquals(0, repository.saveCount.get());
    }

    /* 职责实现 :
        验证抢不到锁的自动维护者会让路 , 不排队 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        对应原话 : "其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
        自动维护者的职责是"定期看一眼" , 上一眼还没看完 , 这一眼就没有看的必要 .
    */
    @Test
    void 自动维护者抢不到锁时让路() throws Exception {
        Path target = Files.createTempDirectory("repo-status-test");
        RecordingRepository repository = new RecordingRepository(300L);
        RepoStatus status = RepoStatus.load(1L, target, repository);

        CountDownLatch entered = new CountDownLatch(1);
        CountDownLatch finished = new CountDownLatch(1);
        Thread holder = new Thread(() -> {
            entered.countDown();
            status.maintain();
            finished.countDown();
        });
        holder.start();
        assertTrue(entered.await(5, TimeUnit.SECONDS));

        /* 让持锁者真正进到落库里去 . */
        Thread.sleep(80L);

        /* 此刻锁被占着 , 自动维护者应当立刻让路 . */
        assertTrue(status.tryMaintain().isEmpty());

        assertTrue(finished.await(10, TimeUnit.SECONDS));
        holder.join();
    }

}
