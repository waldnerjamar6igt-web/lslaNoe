package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.chunk.ChunkRefWriter;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证 Version 的备份动作与元信息状态 .
*/
/* 一致性 :
    本测试不涉及并发 : 被测方法尚未实现 , 且只验证签名与初始状态 .
*/
class VersionBackUpSignatureTest {

    /* 职责实现 :
        验证备份动作不再接收窗口 .
    */
    /* 接口职责 :
        备份窗口的概念已被删除 ;
        备份动作只接收 chunk 仓库路径 , 身份快照 , 引用登记出口这三样 ,
        不再多一个参数 .
    */
    @Test
    void 备份动作不再接收窗口() {
        ChunkCacheSnapshot snapshot = new ChunkCacheSnapshot(Map.of());
        ChunkRefWriter writer = (repoId, hash, fileId, versionId) -> { };
        Version version = new MapperStub() {
        }.newVersion(1L);
        assertThrows(UnsupportedOperationException.class,
                () -> version.backUp(Path.of("/tmp/chunks"), snapshot, writer));
    }

    /* 职责实现 :
        验证版本在实现之前元信息仍为空 .
    */
    /* 接口职责 :
        刚由 Mapper 装配出来的版本是空壳 :
        它还没有文件夹结构 , 也没有文件 ;
        这些要待备份动作填充 .
    */
    @Test
    void 版本在实现之前元信息仍为空() {
        Version version = new MapperStub() {
        }.newVersion(1L);
        assertNull(version.getFolderStructure());
        assertTrue(version.getFiles().isEmpty());
    }
}
