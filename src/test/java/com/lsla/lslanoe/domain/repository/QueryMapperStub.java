package com.lsla.lslanoe.domain.repository;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.mapper.QueryMapper;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.RepoFactory;
import com.lsla.lslanoe.domain.repository.version.Version;
import com.lsla.lslanoe.domain.repository.version.VersionFactory;

import java.sql.SQLException;
import java.util.List;
import java.util.Optional;

/* 组件释意 :
    QueryMapper 的测试桩基类 .
    与 CommandMapperStub 同一思路 : 所有"本测试用不到"的读方法一律抛异常 ,
    只留测试真正要驱动的那几个供子类覆写 .
    如此 , 端口日后若新增读方法 , 本桩会立刻编译失败 , 提醒测试补齐 .

    **两个桩为什么分开** :
    拆分 mappers 的意义 , 就是让"只读"与"可写"在类型上分开 .
    若测试里再造一个"两者都实现"的万能桩 , 那条边界就在测试侧破掉了 ;
    故需要同时扮演两边的假件 , 应当**显式声明实现两个接口** ,
    让"这个假件两边都要"这件事写在类声明上 , 一眼看得见 .
*/
/* 一致性 :
    本桩不持有任何跨用例共享的状态 .
*/
public abstract class QueryMapperStub implements QueryMapper {

    @Override
    public List<Repo> listRepos() {
        throw new UnsupportedOperationException();
    }

    @Override
    public Optional<Repo> getRepo(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public List<Long> listVersionIds(Long repoId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Optional<Version> getVersionIdentity(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public Optional<Version> getVersionMetaInfo(Long versionId) {
        throw new UnsupportedOperationException();
    }

    @Override
    public void requireFromSameRepo(Long versionId1, Long versionId2) throws SQLException {
        throw new UnsupportedOperationException();
    }

    @Override
    public com.lsla.lslanoe.applicationService.queryService.VersionVO getVersionVOForDiff(Long versionId)
            throws SQLException {
        throw new UnsupportedOperationException();
    }

    @Override
    public Optional<AutoBackupView> getAutoBackup(Long repoId) {
        throw new UnsupportedOperationException();
    }
}
