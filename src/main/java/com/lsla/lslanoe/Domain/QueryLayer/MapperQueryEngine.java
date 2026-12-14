package com.lsla.lslanoe.Domain.QueryLayer;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Repo;
import com.lsla.lslanoe.Domain.repository.Version;

import java.util.List;
import java.util.Objects;
import java.util.Optional;

/* 组件释意 :
    用 Mapper 实现的**最小可用查询引擎** .
    它只做一件事 : 把 Mapper 已有的只读接口 , 转成 QueryEngine 的形状 .
    没有判断 , 没有缓存 , 没有排序 —— 一进一出 .

    **它是一个过渡件 , 不是终点** :
    项目里本该由 RepoQueryEngine 承担这个角色 ;
    而 RepoQueryEngine 此刻正由另一条工作线改造 ( 它要支撑版本对比 ) ,
    为了避免两处同时改同一个类 , 本类先顶上 .
    等那边落地 , 让 RepoQueryEngine 实现 QueryEngine 即可 ,
    然后**删掉本类** —— 一个端口只该有一个实现者 , 否则又回到"两处说得清"的老毛病 .
*/
/* 影射的数据 :
    无 . 它不持有业务数据 , 只持有 Mapper 的引用 .
*/
/* 拥有的状态 :
    无 ( 除 Mapper 引用外 ) .
*/
/* 职责和边界 :
    1. **逐个转发** : 每个方法都只调一次 Mapper , 不做任何加工 .
    2. 边界 : **不排序 , 不分页 , 不统计** : 那些归 QueryLayer .
    3. 边界 : **不捕获异常** : Mapper 抛什么就让它抛什么 ,
       查询失败应当显式上抛 , 不能被做成"空结果" ——
       空结果会被误读成"没有这个仓库" , 而事实可能是库连不上 .
    4. **代价说明** : 列全部 repo 是一次全量读 , 按 id 取一个是筛一遍同一份结果 ;
       "按 id 直接取一个 repo"的口子 Mapper 上没有 , 本类也刻意不去新开 ——
       一个查询需求不值得多开一条持久化通道 , 等真有性能问题再加不迟 .
*/
/* 一致性 :
    竞写 : 无自己的竞写 ; 它继承 Mapper 的读语义 ( 快照读 ) .
    原子性 : 单次转发 , 故与 Mapper 单次调用同原子性 .
*/
public final class MapperQueryEngine implements QueryEngine {

    /* 持久化抽象层 . 本类只读它 . */
    private final Mapper mapper;

    /* 职责实现 :
        装配一个用 Mapper 支撑的查询引擎 .
    */
    /* 接口释意 :
        输入持久化抽象层 .
    */
    /* 接口职责 :
        只记下引用 ; 不做 IO , 不预装载 .
    */
    /* 一致性 :
        竞写 : 无 .
        原子性 : 不涉及 .
    */
    public MapperQueryEngine(Mapper mapper) {
        this.mapper = Objects.requireNonNull(mapper, "mapper");
    }

    @Override
    public List<Repo> listRepos() {
        return mapper.loadRepos();
    }

    @Override
    public Optional<Repo> getRepo(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        for (Repo repo : mapper.loadRepos()) {
            if (repoId.equals(repo.getRepoId())) {
                return Optional.of(repo);
            }
        }
        return Optional.empty();
    }

    @Override
    public List<Long> listVersionIds(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        return mapper.listVersionIds(repoId);
    }

    @Override
    public Optional<Version> getVersionIdentity(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        return Optional.ofNullable(mapper.getVersionIdentity(versionId));
    }

    @Override
    public Optional<Version> getVersionMetaInfo(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        return Optional.ofNullable(mapper.getVersionMetaInfo(versionId));
    }

    @Override
    public Optional<AutoBackupView> getAutoBackup(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        Mapper.AutoBackupState state = mapper.loadAutoBackupState(repoId);
        if (state == null) {
            return Optional.empty();
        }
        return Optional.of(new AutoBackupView(state.repoId(), state.interval(),
                state.lastBackupTime(), state.nextBackupTime()));
    }
}
