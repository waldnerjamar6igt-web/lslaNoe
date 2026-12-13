package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.chunk.ChunkManager;
import org.junit.jupiter.api.Test;

import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

/* 组件释意 :
    验证无头 chunk 清理的归属与契约 .
    它原先长在 Repo 上 , 现已移交 ChunkManager ——
    该动作要同时触及字节行、表1 与表2 , 而"同时看得见三者"的是 ChunkManager .
*/
/* 一致性 :
    本测试不涉及并发 : 被测动作尚未实现 , 或被桩件以单线程驱动 .
*/
class ChunkManagerHeadlessChunkCleanTest {

    /* 职责实现 :
        验证无头 chunk 清理的实现尚未到位 , 调用必须显式失败 .
    */
    /* 接口职责 :
        该动作的接口已定 , 实现待补 ;
        在实现落地之前 , 调用它必须显式失败 , 而不是悄悄返回 0 冒充"没得清" .
    */
    @Test
    void 无头chunk清理尚未实现() {
        ChunkManager chunkManager = new ChunkManagerStub() {
        };
        assertThrows(UnsupportedOperationException.class,
                () -> chunkManager.cleanHeadlessChunk(MapperStub.REPO_ID));
    }

    /* 职责实现 :
        验证清理所需的两份输入都能从 ChunkManager 取得 .
    */
    /* 接口职责 :
        清理要拿"存活基准"( 表1 ) 与"库里事实"( 字节行 ) 相减 ,
        两份输入都出自本单位 , 不经过 Repo .
        本用例只验证这两条查询存在于同一端口上 , 且可被子类覆写 ;
        真正相减的逻辑随实现落地再补断言 .
    */
    @Test
    void 清理所需的两份输入同出一处() throws Exception {
        ChunkManager chunkManager = new ChunkManagerStub() {
            @Override
            public Set<String> listLiveChunkHashes(Long repoId) {
                return Set.of("alive");
            }

            @Override
            public Set<String> listChunkHashes(Long repoId) {
                return Set.of("alive", "headless");
            }
        };
        assertEquals(Set.of("alive"), chunkManager.listLiveChunkHashes(MapperStub.REPO_ID));
        assertEquals(Set.of("alive", "headless"), chunkManager.listChunkHashes(MapperStub.REPO_ID));
    }
}
