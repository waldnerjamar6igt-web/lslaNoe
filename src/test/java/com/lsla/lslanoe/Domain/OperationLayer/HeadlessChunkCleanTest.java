package com.lsla.lslanoe.Domain.OperationLayer;

import com.lsla.lslanoe.Domain.repository.ChunkManagerStub;
import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.MapperStub;
import org.junit.jupiter.api.Test;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证无头 chunk 清理的**归属** : 它是 OperationLayer 的编排 , 不是 ChunkManager 的动作 .
    理由 : 判无头要拿"存活基准"与"库里事实"相减 ,
    而存活基准在表1 ( 归 Mapper ) , 库里事实在字节行 ( 归 ChunkManager ) ——
    没有任何单个组件同时看得见两边 , 只有同时持有两个端口的本层 .
*/
/* 一致性 :
    本测试不涉及并发 : 单线程驱动 , 只验证相减与逐一删除 .
*/
class HeadlessChunkCleanTest {

    /* 职责实现 :
        验证只删"有字节但没人引用"的那些 , 被引用的块一块不动 .
    */
    /* 接口职责 :
        这是清理的唯一判据 ;
        若把仍被引用的块也删掉 , 其余版本就再也拼不回内容 .
    */
    @Test
    void 只清无人引用的块() throws Exception {
        RecordingChunkStore store = new RecordingChunkStore();
        store.present.addAll(List.of("alive-1", "alive-2", "headless-1", "headless-2"));
        RecordingMapper mapper = new RecordingMapper();
        mapper.live.addAll(List.of("alive-1", "alive-2"));

        OperationLayer layer = new OperationLayer(mapper, store, new NoLock());

        assertEquals(2, layer.cleanHeadlessChunk(7L), "应只清掉两个孤儿");
        assertEquals(List.of("headless-1", "headless-2"), store.removed, "删的必须恰是孤儿");
        /* 身份行 ( 表2 ) 归 Mapper , 故它也必须被叫到 —— 否则残行永远清不掉 . */
        assertEquals(List.of("headless-1", "headless-2"), mapper.droppedIdentities,
                "孤儿的身份行也必须一并被要求删除");
        assertTrue(store.present.containsAll(List.of("alive-1", "alive-2")),
                "仍被引用的块一块也不能少");
    }

    /* 记录存活基准的 Mapper 桩 : 表1 归它 . */
    private static final class RecordingMapper extends MapperStub {
        final Set<String> live = new LinkedHashSet<>();

        final List<String> droppedIdentities = new ArrayList<>();

        @Override
        public Set<String> listLiveChunkHashes(Long repoId) {
            return new LinkedHashSet<>(live);
        }

        @Override
        public void removeFileRefs(Long repoId, String chunkHash) {
            droppedIdentities.add(chunkHash);
        }
    }

    /* 记录删除动作的 chunk 桩 . */
    private static final class RecordingChunkStore extends ChunkManagerStub {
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
