package com.lsla.lslanoe.Domain.RepoManageEngine;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Repo.Repo;
import java.nio.file.Path;
import java.util.List;

/* 组件释意 :
    Repo 管理 引擎 , 负责核心业务组件 Repo 的 生命周期 管理 .
    一切对Repo生命周期的重大操作都必须经过RepoManageEngine进行
*/
/* 拥有的数据 :
    所有Repo的 内存 实例 . 软件运行期间这些实例持续存在 .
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
    1. 本组件只负责 Repo 的**生命周期** : 创建 , 实例化 , 提供引用 , 销毁 .
    2. 本组件**不转发**备份与还原动作 .
       使用者从本组件取得 Repo 的引用之后 ,
       备份与还原由 Version 自己完成 , 无需经由本组件 .
    3. 本组件不持有 chunk 机制的任何部件 , chunk 相关组件只属于 Repo .
    4. 本组件不实现定期自动备份 , 那属于 autoBackUper .
*/
/* 一致性 :
    **本组件管的是 Repo 实例的生死 , 它面对的竞写主要有两类** :
    一 , **两个来源同时创建同一个 repo** :
        创建要分配 repoId , 这一步由 Mapper 内部的唯一约束保证 ;
        本组件的实例表以 repoId 为键 , 重复的创建只会覆盖同一项 , 无害 .
    二 , **删除与备份 / 还原撞上** :
        removeRepo 取出实例并从表里移除 , 随即调用该实例的 removeSelf ;
        若此刻有一次备份正在进行 , 二者会同时动同一个 repo 的 chunk 仓库 ;
        真正把两者隔开的 , 将是门锁机制 ——
        本组件只负责"把实例从表里摘掉" , 动作本身由 Repo 裁决 .
        原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
                不需要chunkBackUpWindow来保证 一致性" .
    三 , **本组件自身不做任何加锁** :
        它的实例表是并发表 , 故"取实例"与"移除实例"是原子的 ;
        但"取出之后做什么" , 不归它管 .
*/
public class RepoManageEngine {

    /* 持久化抽象层 . 本引擎的一切持久化动作都经由它 . */
    private final Mapper mapper;

    /* 以 repoId 为索引的 Repo 实例表 . */
    private final java.util.Map<Long, Repo> repos = new java.util.concurrent.ConcurrentHashMap<>();

    /* 职责实现 :
        构造一个 Repo 管理引擎 , 指定其依赖的持久化抽象层 .
    */
    /* 接口释意 :
        输入 Mapper .
    */
    /* 接口职责 :
        把"本引擎的一切持久化动作都经由 Mapper"这一约束固定下来 .
    */
    public RepoManageEngine(Mapper mapper) {
        this.mapper = mapper;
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
        for (Repo repo : mapper.loadRepos()) {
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
            经由 Mapper 分配 repoId 并建立相应的存储结构 , 构造 Repo 实例 ,
            登记到内存实例表 , 并返回该 repoId .
        */
        Repo repo = mapper.generateRepo(targetPath);
        repos.put(repo.getRepoId(), repo);
        return repo.getRepoId();
    }

    public void removeRepo(Long repoId) throws java.sql.SQLException, java.io.IOException {
        /* 职责实现 :
            销毁指定 repo 的实例 , 结束其生命周期 .
        */
        /* 接口释意 :
            输入 repoId .
        */
        /* 接口职责 :
            调用该 repo 的删除职责 , 使其不再被维护 , 并从内存实例表中移除其引用 .
            删除动作本身由 Repo 承担 , 本组件只负责生命周期层面的收尾 .
            **删除会触及数据库与文件系统** , 故本接口声明抛出异常 .
        */
        Repo repo = repos.remove(repoId);
        if (repo == null) {
            return;
        }
        repo.removeSelf();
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
