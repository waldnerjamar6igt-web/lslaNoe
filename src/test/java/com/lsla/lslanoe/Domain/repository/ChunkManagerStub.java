package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.chunk.ChunkManager;

import java.util.Map;
import java.util.Set;

/* 组件释意 :
    ChunkManager 的测试桩基类 .
    与 MapperStub 同一套约定 : 本测试用不到的动作一律抛异常 ,
    只留下测试真正要驱动的那个方法供子类覆写 .
    如此 , 接口日后若新增方法 , 本桩会立刻编译失败 , 提醒测试补齐 ;
    这比留一排空实现更安全 .
*/
/* 一致性 :
    本桩不持有任何跨用例共享的状态 ; 各测试自行声明它需要的记录字段 .
*/
public abstract class ChunkManagerStub implements ChunkManager {

    @Override
    public void writeChunk(Long repoId, String chunkHash, byte[] content) {
        throw new UnsupportedOperationException();
    }

    @Override
    public byte[] readChunk(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void writeRef(Long repoId, String chunkHash, Long intnlFileId, Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void removeChunk(Long repoId, String chunkHash) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Set<String> listLiveChunkHashes(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Set<String> listChunkHashes(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Map<String, Set<Long>> listAllFileRefs(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int cleanHeadlessChunk(Long repoId) {
        throw new UnsupportedOperationException("无头 chunk 清理实现待补");
    }
}
