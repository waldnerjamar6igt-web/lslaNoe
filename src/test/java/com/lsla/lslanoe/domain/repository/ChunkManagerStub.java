package com.lsla.lslanoe.domain.repository;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.mapper.QueryMapper;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.RepoFactory;
import com.lsla.lslanoe.domain.repository.version.Version;
import com.lsla.lslanoe.domain.repository.version.VersionFactory;

import com.lsla.lslanoe.domain.repository.chunk.ChunkManager;


/* 组件释意 :
    ChunkManager 的测试桩基类 .
    与 CommandMapperStub 同一套约定 : 本测试用不到的动作一律抛异常 ,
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

}
