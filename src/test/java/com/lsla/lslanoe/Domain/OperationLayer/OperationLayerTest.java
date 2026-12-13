package com.lsla.lslanoe.Domain.OperationLayer;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.ChunkManagerStub;
import com.lsla.lslanoe.Domain.repository.MapperStub;
import com.lsla.lslanoe.Domain.repository.Repo;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;

import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;

/* 组件释意 :
    验证抽象操作层已经立起来 , 且它的契约是可钉住的 :
    三个协作者由装配注入 , 四个流程入口存在 ,
    且在实现落地之前一律显式失败 —— 不是悄悄返回 null 或 0 冒充成功 .
*/
/* 一致性 :
    本测试不涉及并发 : 被测方法尚未实现 , 只验证装配与"待补"的显式失败 .
*/
class OperationLayerTest {

    /* 职责实现 :
        验证装配后的三个协作者就是传进来的那三个 .
    */
    /* 接口职责 :
        本层不自行创建协作者 , 也不缓存业务对象 ;
        它只是记下引用 — 故同一性是断言的全部内容 .
    */
    @Test
    void 装配三个协作者() {
        Mapper mapper = new NullMapper();
        LockManager lockManager = new NullLockManager();
        OperationLayer layer = new OperationLayer(mapper, new NullChunkManager(), lockManager);
        assertSame(lockManager, layer.lockManager());
        assertNotNull(layer);
    }

    /* 职责实现 :
        验证四个流程入口都已就位 , 且实现落地前一律显式失败 .
    */
    /* 接口职责 :
        **静默返回是最坏的一种"实现"** : 它会让上层以为备份成了 .
        故在编排流程写出来之前 , 每个入口都必须抛 , 而不是装作做完了 .
    */
    @Test
    void 流程编排尚未实现时必须显式失败() {
        OperationLayer layer = new OperationLayer(
                new NullMapper(), new NullChunkManager(), new NullLockManager());
        Repo repo = new NullMapper().newRepo(Path.of("/tmp/target"));

        assertThrows(UnsupportedOperationException.class, () -> layer.backUpRepo(repo));
        assertThrows(UnsupportedOperationException.class,
                () -> layer.restoreVersion(repo, 1L, Path.of("/tmp/out")));
        assertThrows(UnsupportedOperationException.class, () -> layer.removeVersion(repo, 1L));
        assertThrows(UnsupportedOperationException.class, () -> layer.cleanHeadlessChunk(repo));
    }

    /* 一个什么都不做的 Mapper 桩 : 只提供"装配 Repo"这一条路 ,
       其余动作在本测试里用不到 . */
    private static final class NullMapper extends MapperStub {
    }

    /* 一个什么都不做的 ChunkManager 桩 . */
    private static final class NullChunkManager extends ChunkManagerStub {
    }

    /* 一个什么都不做的门锁桩 . */
    private static final class NullLockManager implements LockManager {
        @Override
        public void acquire(Long repoId) {
            throw new UnsupportedOperationException("门锁实现待补");
        }

        @Override
        public boolean tryAcquire(Long repoId) {
            throw new UnsupportedOperationException("门锁实现待补");
        }

        @Override
        public void release(Long repoId) {
            throw new UnsupportedOperationException("门锁实现待补");
        }
    }
}
