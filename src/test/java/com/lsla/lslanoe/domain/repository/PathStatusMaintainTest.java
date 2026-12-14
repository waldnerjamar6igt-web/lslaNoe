package com.lsla.lslanoe.domain.repository;

import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.PathStatusChange;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

/* 组件释意 :
    验证 Repo.maintPathStatus() 自己那一件事 : 探一次 , 比一次 , 记下来 , 说清方向 .
    落库**不在**它的职责内 —— 那归编排方的 mapper.saveForMaintPthSts(repo) .
*/
/* 一致性 :
    单线程 . 竞写与锁尚未落地 ( 见 Repo.maintPathStatus 的一致性说明 ) .
*/
class PathStatusMaintainTest {

    /* 职责实现 :
        目标仍在且可读时 , 结论与记录一致 , 变化方向是"无事发生" .
    */
    @Test
    void 路径仍可达时为UNCHANGED(@TempDir Path tmp) {
        Repo repo = newRepo(tmp, PathStatus.REACHABLE);

        assertEquals(PathStatusChange.UNCHANGED, repo.maintPathStatus());
        assertEquals(PathStatus.REACHABLE, repo.getPathStatus());
    }

    /* 职责实现 :
        目标被删掉之后 , 下一次检查必须报"刚失效" , 并把自己记录的字段改过来 .
    */
    /* 接口职责 :
        这是要紧的那个方向 : 备份从此会失败 ,
        若没人记这一笔 , 它会一直失败下去 .
    */
    @Test
    void 路径刚失效时为BECAME_UNREACHABLE(@TempDir Path tmp) throws Exception {
        Repo repo = newRepo(tmp, PathStatus.REACHABLE);
        Files.delete(tmp);

        assertEquals(PathStatusChange.BECAME_UNREACHABLE, repo.maintPathStatus());
        assertEquals(PathStatus.UNREACHABLE, repo.getPathStatus(), "字段必须跟着改");
    }

    /* 职责实现 :
        目标恢复之后 , 由不可达回到可达 , 报"刚恢复" .
    */
    @Test
    void 路径恢复时为RECOVERED_REACHABLE() throws Exception {
        Path dir = Files.createTempDirectory("lsla-recover");
        Repo repo = newRepo(dir, PathStatus.UNREACHABLE);

        assertEquals(PathStatusChange.RECOVERED_REACHABLE, repo.maintPathStatus());
        assertEquals(PathStatus.REACHABLE, repo.getPathStatus());
        Files.deleteIfExists(dir);
    }

    /* 职责实现 :
        目标一直不可达时 , 第二次检查不应再报"刚失效" —— 变化只发生一次 .
    */
    @Test
    void 持续失效只在第一次报变化(@TempDir Path tmp) {
        Path missing = tmp.resolve("never-existed");
        Repo repo = newRepo(missing, PathStatus.REACHABLE);

        assertEquals(PathStatusChange.BECAME_UNREACHABLE, repo.maintPathStatus());
        assertEquals(PathStatusChange.UNCHANGED, repo.maintPathStatus(), "同一种失效应报 UNCHANGED");
    }

    /* 职责实现 :
        从未 init 过的 Repo 不能检查 —— 它还没有目标 .
    */
    @Test
    void 未init的Repo不许检查() {
        Repo bare = com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(REPO_ID, null, Instant.now(), List.of(), PathStatus.REACHABLE);

        assertThrows(IllegalStateException.class, bare::maintPathStatus);
    }

    private static final Long REPO_ID = 7L;

    private static Repo newRepo(Path target, PathStatus recorded) {
        return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(REPO_ID, target, Instant.now(), List.of(), recorded);
    }
}
