// 组件释意 :
//    Repo 管理 引擎 , 负责核心业务组件 Repo 的 生命周期 管理 .
//    一切对Repo生命周期的重大操作都必须经过RepoManageEngine进行
//
// 影射的数据 :
//    所有Repo的 内存 实例 . 软件运行期间这些实例持续存在 .
//
// 拥有的状态 :
//    无 .
//
// 职责和边界 :
//    0. 负责在软件启动的时候将Repo从持久化数据 变为 内存实例 . 在软件终止时 卸载和销毁所有Repo的实例 .
//    1. 返回所有已经实例化的 指定或全部 Repo 的引用 .
//    2. 创建新的 Repo
//    3. 将Repo的数据删除 , 将实例的生命周期 结束 .
//
//    边界 :
//    1. 本组件只负责 Repo 的**生命周期** : 创建 , 实例化 , 提供引用 , 销毁 .
//    2. 本组件**不转发**备份与还原动作 .
//       使用者从本组件取得 Repo 的引用之后 ,
//       备份与还原由 Version 自己完成 , 无需经由本组件 .
//    3. 本组件不持有 chunk 机制的任何部件 ; 也不碰 chunk 侧的任何数据 ——
//       那要么归 CommandMapper 的持久化接口 , 要么归 CommandService 的用例 .
//    4. **本组件不构造 Repo** :
//       Repo 的实例只经由 CommandMapper 产出 , 本组件只是取来并持有 ,
//       绝不自行造出一个 .
//       原话 : "repo和version都必须通过mapper组件来实例化" .
//
// 一致性 :
//    **本组件管的是 Repo 实例的生死 , 它面对的竞写主要有两类** :
//    一 , **两个来源同时创建同一个 repo** :
//        创建要分配 repoId , 这一步由 CommandMapper 内部的唯一约束保证 ;
//        本组件的实例表以 repoId 为键 , 重复的创建只会覆盖同一项 , 无害 .
//    二 , **删除与备份 / 还原 / 删版本撞上** :
//        removeRepo 先请操作层清库 , 再从表里摘牌 ;
//        同 repo 上的 backUpRepo / removeVersion / restoreVersionTo / removeRepo 现由
//        applicationService::lock 的 repo 门锁按操作类型互斥隔离；
//        本组件不直接调用任何锁方法 , 只负责"把实例从表里摘掉" , 动作本身由 Repo 裁决 .
//        原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证 ,
//                不需要chunkBackUpWindow来保证 一致性" .
//    三 , **本组件自身不做任何加锁** :
//        它的实例表是并发表 , 故"取实例"与"移除实例"是原子的 ;
//        但"取出之后做什么" , 不归它管 .
//
// 写侧端口 : 本引擎需要它 , 只为了删除 ( removeRepo ) .
//
// 读侧端口 : 启动时"取出全部 repo"是纯读 , 故走它 , 而不是走写侧 ——
//       本引擎不该因为要列一份清单 , 就拿到写库的权限 .
//
// 操作层 . 凡是要"按顺序做几步"的动作 , 都委托给它 , 本引擎不自行编排 .
//
// 以 repoId 为索引的 Repo 实例表 .
//
// 职责实现 :
//        构造一个 Repo 管理引擎 , 指定其依赖的持久化抽象层 .
//
//
// 接口释意 :
//        输入 CommandMapper 与 CommandService .
//
//
// 接口职责 :
//        把"本引擎的一切持久化动作都经由 CommandMapper"以及
//        "一切需要编排的流程都委托给 CommandService"这两条约束固定下来 .
//
//
// 职责实现 :
//        将所有Repo从 持久化数据 实例化到内存中变为 单例对象 .
//
//
// 接口释意 :
//        无输入 .
//
//
// 接口职责 :
//        从数据库取出全部 repo , 逐个登记 ,
//        使软件启动后这些 repo 即处于被管理的状态 .
//        **它不自行构造 repo** : 取到的实例由 CommandMapper 上的静态工厂产出 .
//
//
// 职责实现 :
//        实现RepoManageEngine承诺的 获得指定Repo实例的引用.
//
//
// 接口释意 :
//        输入 repoId .
//
//
// 接口职责 :
//        返回系统中该 repo 的独立投影实例 ; 不存在时返回 null .
//
//
// 职责实现 :
//        实现RepoManageEngine承诺的 获得全部Repo实例的引用.
//
//
// 接口释意 :
//        无输入 , 输出全部 Repo 实例的只读视图 .
//
//
// 接口职责 :
//        返回系统中当前被管理的全部 repo . 每个元素都是某一个 repo 的独立投影 ,
//        不是全部 repo 的汇总对象 .
//
//
// 职责实现 :
//        实现RepoManageEngine的承诺 , 创建新的Repo ,完成其初始化和实例化 .
//
//
// 接口释意 :
//        输入要守护的备份目标本体路径 .
//
//
// 接口职责 :
//        创建这件事本身 ( 分配身份 → init → 落行 , 全在一个事务里 )
//        归 CommandService 的 generateRepo 用例 ;
//        本组件只负责把造出来的实例**登记进实例表** ——
//        这是"生命周期管理"与本层职责的分界线 :
//        本组件回答"这个实例由谁持有" , 不回答"它怎么被造出来" .
//        返回该 repoId .
//
//
// 职责实现 :
//        销毁指定 repo 的实例 , 结束其生命周期 .
//
//
// 接口释意 :
//        输入 repoId .
//
//
// 接口职责 :
//        删除这件事 ( 清库里的数据 ) 归 CommandService 的 removeRepo 用例 ;
//        本组件只负责把实例从表里摘掉 ——
//        与 createRepo 对称 : 那边是"造出来之后登记" , 这边是"清掉之后摘牌" .
//        **摘牌不依赖实例存在** : 库里可能有一行 repo ,
//        而内存表里没有对应的实例 ( 例如从未 uploadAllRepo ) ;
//        那时仍要清库 , 故先清库 , 再摘牌 , 且摘牌允许空 .
//

use std::fs;
use std::path::Path;

use crate::error::{error, result};
use crate::module::Core::applicationService::commandService::{self, commandPorts};
use crate::module::Core::applicationService::lock::lockManager;
use crate::module::Core::domain::mapper::chunkManager;
use crate::module::Core::domain::mapper::commandMapper;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::repo::repo;

/* 组件释意 :
    Repo 管理 引擎，负责核心业务组件 Repo 的 生命周期 管理。
    一切对 Repo 生命周期的重大操作都必须经过 RepoManageEngine 进行。
*/
/* 影射的数据 :
    所有 Repo 的 内存 实例。软件运行期间这些实例持续存在。
*/
/* 拥有的状态 :
    无（实例表本身由本组件管理）。
*/
/* 职责和边界 :
    0. 负责在软件启动的时候将 Repo 从持久化数据变为内存实例；在软件终止时卸载和销毁所有 Repo 的实例。
    1. 返回所有已经实例化的指定或全部 Repo 的引用。
    2. 创建新的 Repo。
    3. 将 Repo 的数据删除，将实例的生命周期结束。

    边界：
    1. 本组件只负责 Repo 的**生命周期**：创建，实例化，提供引用，销毁。
    2. 本组件**不转发**备份与还原动作。
    3. 本组件不持有 chunk 机制的任何部件；也不碰 chunk 侧的任何数据。
    4. **本组件不构造 Repo**：Repo 的实例只经由 CommandMapper 产出，本组件只取来并持有。
*/
pub struct repoManageEngine<q: queryMapper, m: commandMapper, c: chunkManager, l: lockManager> {
    /* 读侧端口：启动时"取出全部 repo"是纯读，故走它，而不是走写侧。 */
    queryMapper: q,

    /* 操作层。凡是要"按顺序做几步"的动作,都委托给它,本引擎不自行编排。 */
    operationLayer: commandPorts<m, q, c, l>,

    /* 以 repoId 为索引的 Repo 实例表。 */
    repos: std::collections::HashMap<i64, repo>,
}

impl<q: queryMapper, m: commandMapper, c: chunkManager, l: lockManager>
    repoManageEngine<q, m, c, l>
{
    /* 职责实现 :
        构造一个 Repo 管理引擎，指定其依赖的持久化抽象层。
        原 Java 构造器还接收一个 CommandMapper（本引擎实际不复用它），此处保留同一入参位置。
    */
    pub fn new<cm: commandMapper>(
        commandMapper: cm,
        queryMapper: q,
        operationLayer: commandPorts<m, q, c, l>,
    ) -> Self {
        Self {
            queryMapper,
            operationLayer,
            repos: std::collections::HashMap::new(),
        }
    }

    /* 职责实现 :
        将所有 Repo 从持久化数据实例化到内存中变为单例对象。
        它不自行构造 repo：取到的实例由 CommandMapper 上的静态工厂产出。
    */
    pub fn uploadAllRepo(&mut self) -> result<()> {
        for repo in self.queryMapper.listRepos()? {
            self.repos.insert(repo.getRepoId(), repo);
        }
        Ok(())
    }

    /* 职责实现 :
        获得指定 Repo 实例的引用；不存在时返回 None。
    */
    pub fn getRepo(&self, repoId: i64) -> Option<&repo> {
        self.repos.get(&repoId)
    }

    /* 职责实现 :
        获得全部 Repo 实例的引用。每个元素都是某一个 repo 的独立投影，
        不是全部 repo 的汇总对象。
    */
    pub fn getAllRepos(&self) -> Vec<repo> {
        self.repos.values().cloned().collect()
    }

    /* 职责实现 :
        创建新的 Repo，完成其初始化和实例化。
        创建这件事本身归 CommandService 的 generateRepo 用例；
        本组件只负责把造出来的实例**登记进实例表**。
    */
    pub fn createRepo(&mut self, targetPath: &Path) -> result<i64> {
        let repoId = commandService::generateRepo(&mut self.operationLayer, targetPath)?;
        let repo = self
            .queryMapper
            .getRepo(repoId)?
            .ok_or_else(|| error::illegalStateOf(format!("库里没有这个 repo: {repoId}")))?;
        self.repos.insert(repoId, repo);
        Ok(repoId)
    }

    /* 职责实现 :
        销毁指定 repo 的实例，结束其生命周期。
        删除这件事归 CommandService 的 removeRepo 用例；
        本组件只负责把实例从表里摘掉。
    */
    pub fn removeRepo(&mut self, repoId: i64) -> result<()> {
        commandService::removeRepo(&mut self.operationLayer, repoId)?;
        self.repos.remove(&repoId);
        Ok(())
    }
}

/* 保留原文件里对文件系统路径类型的引用（未在方法内直接使用，仅说明目标路径类型）。 */
#[allow(dead_code)]
fn pathMarker(p: &Path) -> std::io::Result<()> {
    let _ = fs::metadata(p)?;
    Ok(())
}
