package com.lsla.lslanoe.Domain.RepoManageEngine;

import com.lsla.lslanoe.Domain.Repo.Repo;
import com.lsla.lslanoe.Domain.Repo.Version;
import com.lsla.lslanoe.Domain.Repository.Repository;
import java.nio.file.Path;
import java.util.List;

/* 组件释意 :
    Repo 管理 引擎 , 负责核心业务组件 Repo 的 生命周期 管理 .
    一切对Repo生命周期的重大操作都必须经过RepoManageEngine进行
*/
/* 拥有的数据 :
    所有Repo的 内存 实例 .
    1. repos : 以 repoId 为索引的 Repo 实例表 . 软件运行期间这些实例持续存在 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    0. 负责在软件启动的时候将Repo从持久化数据 变为 内存实例 . 在软件终止时 卸载和销毁所有Repo的实例 .
    1. 返回所有已经实例化的 指定或全部 Repo 的引用 .
    2. 创建新的 Repo
    3. 将Repo的数据删除 , 将实例的生命周期 结束 .

    边界 :
    1. 本组件只做编排 , 不实现任何备份或还原的实质动作 , 那属于 Repo 与其子组件 .
    2. 本组件不持有 chunk 机制的任何部件 , chunk 相关组件只属于 Repo .
    3. 本组件不实现定期自动备份 , 那属于 autoBackUper .
*/
public class RepoManageEngine {

    private final Repository repository;

    /* 持有的数据 : 以 repoId 为索引的 Repo 实例表 . */
    private final java.util.Map<Long, Repo> repos = new java.util.concurrent.ConcurrentHashMap<>();

    /* 职责实现 :
        构造一个 Repo 管理引擎 , 指定其依赖的持久化抽象层 .
    */
    /* 接口释意 :
        输入 Repository .
    */
    /* 接口职责 :
        把"本引擎的一切持久化动作都经由 Repository"这一约束固定下来 .
    */
    public RepoManageEngine(Repository repository) {
        this.repository = repository;
    }

    public void uploadAllRepo() {
        /* 职责实现 :
            将所有Repo从 持久化数据 实例化到内存中变为 单例对象 .
        */
        /* 接口释意 :
            无输入 .
        */
        /* 接口职责 :
            从数据库取出全部 repo , 逐个构造为内存实例并登记 ,
            使软件启动后这些 repo 即处于被管理的状态 .
        */
        for (Repo repo : repository.loadRepos()) {
            repos.put(repo.getRepoId(), repo);
        }
    }

    public Repo getRepo(Long RepoId) {
        /* 职责实现 :
            实现RepoManageEngine承诺的 获得指定Repo实例的引用.
        */
        /* 接口释意 :
            输入 repoId .
        */
        /* 接口职责 :
            返回系统中该 repo 的独立投影实例 ; 不存在时返回 null .
        */
        return repos.get(RepoId);
    }

    public List<Repo> getAllRepos() {
        /* 职责实现 :
        实现RepoManageEngine承诺的 获得全部Repo实例的引用.
        */
        /* 接口释意 :
            无输入 , 输出全部 Repo 实例的只读视图 .
        */
        /* 接口职责 :
            返回系统中当前被管理的全部 repo . 每个元素都是某一个 repo 的独立投影 ,
            不是全部 repo 的汇总对象 .
        */
        return List.copyOf(repos.values());
    }

    public Long createRepo(Path targetPath) {
        /* 职责实现 : 实现RepoManageEngine的承诺 , 创建新的Repo ,完成其初始化和实例化 .

        */
        /* 接口释意 :
            输入要守护的备份目标本体路径 .
        */
        /* 接口职责 :
            经由 Repository 分配 repoId 并建立相应的存储结构 , 构造 Repo 实例 ,
            登记到内存实例表 , 并返回该 repoId .
        */
        Repo repo = repository.generateRepo(targetPath);
        repos.put(repo.getRepoId(), repo);
        return repo.getRepoId();
    }

    /* 职责实现 :
        对指定 repo 执行一次备份 , 产生一个新的历史版本 .
    */
    /* 接口释意 :
            输入 repoId .
    */
    /* 接口职责 :
            严格按原话顺序 : generateVersion(repoId) -> repo.backUp(version) -> saveVersion(version) .
            备份过程只经由 Repo 进行 , 本组件不接触 chunk 机制的任何一个部件 .
    */
    public Version backUpRepo(Long repoId) {
        Repo repo = repos.get(repoId);
        if (repo == null) {
            throw new IllegalStateException("repo 不存在: " + repoId);
        }
        Version version = repository.generateVersion(repoId);
        repo.backUp(version);
        repository.saveVersion(version);
        return version;
    }

    /* 职责实现 :
        将指定 repo 的指定历史版本还原到指定位置 .
    */
    /* 接口释意 :
            输入 repoId , versionId 与还原输出位置 .
    */
    /* 接口职责 :
            经由该 repo 触发还原 . Version 的还原只能经由其所有者 Repo 间接调用 ,
            本组件不得直接触碰 Version 的还原接口 .
    */
    public void restoreVersionTo(Long repoId, Long versionId, Path targetPath) {
        Repo repo = repos.get(repoId);
        if (repo == null) {
            throw new IllegalStateException("repo 不存在: " + repoId);
        }
        repo.restoreVersionTo(versionId, targetPath);
    }


    private void unLoadAllRepo() {
        /* 职责实现 : 实现RepoManageEngine的承诺 , 在软件结束时 , 卸载所有Repo的实例 .

        */
        /* 接口释意 :
            无输入 .
        */
        /* 接口职责 :
            清空内存实例表 , 结束全部 Repo 实例的生命周期 .
        */

        repos.clear();
    }



}
