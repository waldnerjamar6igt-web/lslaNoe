package com.lsla.lslanoe.Domain.OperationLayer;

import com.lsla.lslanoe.Domain.repository.ChunkManagerStub;
import com.lsla.lslanoe.Domain.repository.CleanChunkMapperStub;
import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Repo;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证用例六 ( 清理无头 chunk ) 的三步接线与两条边界 :
        一 , 判定在 Repo ( 拿表1 比 chunk 文件 ) ;
        二 , 字节行由 ChunkManager 删 , 身份行由 Mapper.save 删 —— 一行一个主人 ;
        三 , 没装载两张表的 Repo **不许**做清理 ( 否则会把全部块判成无头 ) .
*/
/* 一致性 :
    本测试不涉及并发 : 单线程驱动 , 只验证归属与判据 .
*/
class HeadlessChunkCleanTest {

    /* 职责实现 :
        验证只删"表1 里没人要"的块 , 被引用的块一块不动 .
    */
    /* 接口职责 :
        这是清理的唯一判据 ;
        若把仍被引用的块也删掉 , 其余版本就再也拼不回内容 .
    */
    @Test
    void 只清表1里没人引用的块() throws Exception {
        RecordingStore store = new RecordingStore();
        store.present.addAll(List.of("alive-1", "alive-2", "headless-1", "headless-2"));
        CleanChunkMapperStub mapper = new CleanChunkMapperStub();
        mapper.refByVersion.put(100L, Set.of("alive-1", "alive-2"));
        mapper.refByVersion.put(101L, Set.of("alive-2"));
        mapper.identities.addAll(List.of("alive-1", "headless-1", "headless-2"));

        OperationLayer layer = new OperationLayer(mapper, store, new NoLock());

        assertEquals(2, layer.cleanHeadlessChunk(7L), "应只清掉两个孤儿");
        assertEquals(List.of("headless-1", "headless-2"), store.removed, "删的必须恰是孤儿");
        assertTrue(store.present.containsAll(List.of("alive-1", "alive-2")),
                "仍被引用的块一块也不能少");
    }

    /* 职责实现 :
        验证身份行 ( 表2 ) 的删除**不在 Repo 里发生** , 而是记账后随 save 兑现 .
    */
    /* 接口职责 :
        Repo 不能写库 ; 表2 归 Mapper .
        若不这样分 , 就是"一行两个主人" , 谁删谁不删说不清 .
    */
    @Test
    void 身份行由save兑现而不是由Repo直接删() throws Exception {
        RecordingStore store = new RecordingStore();
        store.present.addAll(List.of("alive", "orphan-with-identity", "orphan-no-identity"));
        CleanChunkMapperStub mapper = new CleanChunkMapperStub();
        mapper.refByVersion.put(100L, Set.of("alive"));
        /* 只有其中一个孤儿在表2 里有身份行 —— 另一个只该删字节 . */
        mapper.identities.addAll(List.of("alive", "orphan-with-identity"));

        new OperationLayer(mapper, store, new NoLock()).cleanHeadlessChunk(7L);

        assertEquals(2, store.removed.size(), "两个孤儿的字节行都该删");
        assertEquals(1, mapper.saveCount, "记录必须先 save 才兑现");
        assertEquals(List.of("orphan-with-identity"), mapper.droppedIdentities,
                "只有确实存在的身份行才发删除");
    }

    /* 职责实现 :
        验证未装载两张表的 Repo 做清理会当场失败 , 而不是"清理了 0 块" .
    */
    /* 接口职责 :
        空表与"全部块都是无头"在代码里长得一模一样 ;
        放任它跑 , 语义上等于"把所有内容全删了" .
    */
    @Test
    void 没装载引用表的Repo不许清理() {
        RecordingStore store = new RecordingStore();
        store.present.addAll(List.of("a", "b"));
        Repo bare = Mapper.newRepo(7L, Path.of("/tmp/x"), Instant.now(), List.of(),
                new Mapper.RepoStatusState(7L, false, 0L, Instant.now()),
                new CleanChunkMapperStub());

        assertThrows(IllegalStateException.class, () -> bare.cleanHeadlessChunk(store));
        assertTrue(store.removed.isEmpty(), "失败时一块也不许删");
    }

    private static final class RecordingStore extends ChunkManagerStub {
        final Set<String> present = new LinkedHashSet<>();
        final List<String> removed = new ArrayList<>();

        @Override
        public Set<String> listChunkHashes(Long repoId) {
            return new LinkedHashSet<>(present);
        }

        @Override
        public void removeChunk(Long repoId, String chunkHash) {
            present.remove(chunkHash);
            removed.add(chunkHash);
        }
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
