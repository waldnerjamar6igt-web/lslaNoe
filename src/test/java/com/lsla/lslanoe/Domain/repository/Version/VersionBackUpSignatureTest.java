package com.lsla.lslanoe.Domain.repository.Version;

import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkRefWriter;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 职责实现 :
    钉住 Version.backUp 的新签名 , 以及"未实现"这件事本身 .
*/
/* 接口释意 :
    无输入 .
*/
/* 接口职责 :
    备份的内在过程尚未实现 , 故本组测试只钉住两件事 :
    一 , 备份动作只收三个参数 , 且**不再收窗口** ;
    二 , 备份动作尚未实现 , 调它必然抛出"实现待补" .
*/
class VersionBackUpSignatureTest {

    @Test
    void 备份动作不再接收窗口() {
        ChunkCacheSnapshot snapshot = new ChunkCacheSnapshot(Map.of());
        ChunkRefWriter writer = (hash, fileId, versionId) -> { };

        Version version = new Version(1L, 100L, Instant.now(), Path.of("/tmp/target"));

        assertThrows(UnsupportedOperationException.class,
                () -> version.backUp(Path.of("/tmp/chunks"), snapshot, writer));
    }

    @Test
    void 版本在实现之前元信息仍为空() {
        Version version = new Version(1L, 100L, Instant.now(), Path.of("/tmp/target"));
        assertNull(version.getFolderStructure());
        assertTrue(version.getFiles().isEmpty());
    }

}
