package com.lsla.lslanoe.Domain.repository;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.assertThrows;

/* 组件释意 :
    验证 Repo 的无头 chunk 清理尚未实现 .
    它是一处占位 , 提醒实现阶段不要忘了补上这个动作 .
*/
/* 一致性 :
    本测试不涉及并发 : 被测方法尚未实现 , 直接抛出异常即可 .
*/
class RepoHeadlessChunkCleanTest {

    /* 职责实现 :
        验证无头 chunk 清理目前抛"待补" .
    */
    /* 接口职责 :
        该动作的接口已定 , 实现待补 ;
        在实现落地之前 , 调用它必须显式失败 , 而不是悄悄返回 .
    */
    @Test
    void 无头chunk清理尚未实现() {
        RecordingMapper mapper = new RecordingMapper();
        Repo repo = mapper.newRepo(java.nio.file.Path.of("/tmp/target"));
        assertThrows(UnsupportedOperationException.class, repo::cleanHeadlessChunk);
    }

    /* 记录引用表操作 , 以备实现落地后断言调用粒度 . */
    private static final class RecordingMapper extends MapperStub {
        final java.util.List<String> removedFileRefs = new java.util.ArrayList<>();

        @Override
        public void removeFileRefs(Long repoId, String chunkHash) {
            removedFileRefs.add(chunkHash);
        }
    }
}
