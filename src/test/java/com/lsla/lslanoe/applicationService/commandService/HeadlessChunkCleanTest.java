package com.lsla.lslanoe.applicationService.commandService;

import com.lsla.lslanoe.domain.repository.ChunkManagerStub;
import com.lsla.lslanoe.domain.repository.CleanChunkMapperStub;
import com.lsla.lslanoe.domain.mapper.QueryMapper;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Instant;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证用例六 的三步与三条边界 :
        一 , 判定在 Repo ( 拿表1 比 chunk 仓库清单 ) , 它**不收任何协作者** ;
        二 , 删除在 Mapper 的持久化接口 ( 表2 + chunk 行一并剔 ) ;
        三 , 没装载两样事实的 Repo **不许**做清理 .
*/
/* 一致性 :
    单线程 , 不涉及并发 .
*/
class HeadlessChunkCleanTest {

    /* 职责实现 :
        验证只把"表1 里没人要"的块记成无头 , 被引用的块一个不记 .
    */
    /* 接口职责 :
        这是清理的唯一判据 ;
        若把仍被引用的块也记进去 , 其余版本就再也拼不回内容 .
    */
    @Test
    void 只记表1里没人引用的块() {
        CleanChunkMapperStub mapper = new CleanChunkMapperStub();
        mapper.refByVersion.put(100L, Set.of("alive-1", "alive-2"));
        mapper.refByVersion.put(101L, Set.of("alive-2"));
        mapper.chunkStore.addAll(List.of("alive-1", "alive-2", "headless-1", "headless-2"));

        Repo repo = mapper.getRepoForCleanChunk(7L);

        assertEquals(2, repo.cleanHeadlessChunk(), "应只扫出两个孤儿");
        assertEquals(Set.of("headless-1", "headless-2"), new HashSet<>(repo.headlessChunkHashList()),
                "台账里只能是孤儿");
    }

    /* 职责实现 :
        验证 Repo 只扫不删 —— 扫完以后 chunk 仓库一个字节没少 .
    */
    /* 接口职责 :
        Repo 写不了库 ; 删除归 Mapper.saveForCleanHeadLessChunk .
        若 Repo 自己删 , 就又回到"一行两个主人"的老毛病 .
    */
    @Test
    void 扫完之后一块也没少_删除要等落库那一步() {
        CleanChunkMapperStub mapper = new CleanChunkMapperStub();
        mapper.refByVersion.put(100L, Set.of("alive"));
        mapper.chunkStore.addAll(List.of("alive", "orphan"));

        Repo repo = mapper.getRepoForCleanChunk(7L);
        repo.cleanHeadlessChunk();

        assertEquals(Set.of("alive", "orphan"), mapper.chunkStore, "扫的阶段不许动仓库");
        assertEquals(0, mapper.saveCount, "还没落库 , 自然什么也没剔");
    }

    /* 职责实现 :
        验证落库那一步把清单里的哈希从表2 与 chunk 仓库里一并剔掉 .
    */
    /* 接口职责 :
        两样必须同生共死 : 身份没了内容还在 , 或内容没了身份还指着 , 都是残局 .
    */
    @Test
    void 落库时表2与chunk仓库一并剔除() throws Exception {
        CleanChunkMapperStub mapper = new CleanChunkMapperStub();
        mapper.refByVersion.put(100L, Set.of("alive"));
        mapper.chunkStore.addAll(List.of("alive", "orphan-1", "orphan-2"));
        mapper.identities.addAll(List.of("alive", "orphan-1", "orphan-2"));

        CommandService layer = new CommandService(mapper, new NoChunks(), new NoLock());

        assertEquals(2, layer.cleanHeadlessChunk(7L));
        assertEquals(Set.of("alive"), mapper.chunkStore, "chunk 仓库里只剩被引用的");
        assertEquals(Set.of("alive"), mapper.identities, "表2 同步剔干净");
    }

    /* 职责实现 :
        验证未装载两样事实的 Repo 做清理会当场失败 .
    */
    /* 接口职责 :
        空表与"全部块都是无头"在代码里长得一模一样 ;
        放任它跑 , 语义上等于"把所有内容全删了" .
    */
    @Test
    void 没装载事实的Repo不许清理() {
        Repo bare = com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(7L, Path.of("/tmp/x"), Instant.now(), List.of(),
                com.lsla.lslanoe.domain.repository.repo.PathStatus.REACHABLE);

        assertThrows(IllegalStateException.class, bare::cleanHeadlessChunk);
        assertTrue(bare.headlessChunkHashList().isEmpty(), "失败时台账也必须是空的");
    }

    /* 清理用不到 chunk 端口 : Repo 已经不接收它了 . */
    private static final class NoChunks extends ChunkManagerStub {
    }

    private static final class NoLock implements LockManager {
        @Override
        public void acquire(Long repoId) {
        }

        @Override
        public boolean tryAcquire(Long repoId) {
            return true;
        }

        @Override
        public void release(Long repoId) {
        }
    }
}
