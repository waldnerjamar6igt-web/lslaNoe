package com.lsla.lslanoe.Domain.QueryLayer;

import com.lsla.lslanoe.Domain.repository.Repo;
import com.lsla.lslanoe.Domain.repository.Version;

import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.Optional;

/* 组件释意 :
    查询引擎的**纯读端口** .
    它只回答"库里现在有什么" , 一个字节也不写 , 一份缓存也不留 .
    与 Mapper 的区别不在于能力 , 而在于**站位** :
        Mapper 是"数据的进出通道" , 面向写入与装载 ;
        本端口是"查询的事实来源" , 面向呈现与统计 .
    两者都可能是同一个实现 ( 见 MapperQueryEngine ) , 但上层只该认识其中一个 .

    **合并策略 ( 给人看的 , 不是给编译器的 )** :
    项目里 RepoQueryEngine 已经是查询引擎 , 且正被另一条工作线扩展 ( 要支撑版本对比 ) .
    正确的终局是 **RepoQueryEngine 实现本端口** , 然后删掉 MapperQueryEngine ——
    一个端口只该有一个实现者 .
    之所以现在由 MapperQueryEngine 顶着 , 是为了不在同一条时间线上
    与那边同时改同一个类 .
*/
/* 影射的数据 :
    无 . 它不持有任何业务数据 , 每次调用即取即用 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. **列出全部 repo** : 供"我有哪些仓库"这一类问题 .
    2. **按 id 取一个 repo** : 供"这个仓库是什么" .
    3. **列出一个 repo 名下的版本 id** : 供"它有哪些历史版本" .
    4. **按 id 取一个版本的两种档位** : 身份与元信息 .
       两档分开 , 与 Mapper 的显式装载同一条思路 :
       列清单只需身份 , 呈现内容才需元信息 .
    5. **取自动备份设置** : 供"它多久自动备份一次" .
    6. **取一份可比对的版本快照** , 以及**判定两版同仓** :
       供"这两版差在哪" —— 对比是纯读 , 故它归本端口 , 而不归写侧 .
       快照是**自足的只读模型** ( VersionVO ) :
       装载完即与 Version 实例脱钩 , 比对只依赖它 , 不再回头读库 .
       它之所以不直接交 Version : 对比要的是"路径 + 身份 + 目录 + 空间账" ,
       那几样是呈现口径 , 与持久化口径不是一回事 .
    边界 :
    1. **只读** : 没有任何写方法 , 也不该有 .
       原话 : "本组件 只读 , 故它面对的竞写只有'读到稍旧的数据'这一种" .
    2. **不构造 Repo 与 Version** : 只向 Mapper 索取 .
    3. **不做呈现** : 它给的是数据 , 不是字符串 .
       把数据排成给人看的形状 , 是 QueryLayer 的事 ;
       把字符串印到终端 , 是更上层的事 .
    4. **不做聚合** : 它不统计 , 不排序 , 不分页 ——
       那些是 QueryLayer 的编排 .
*/
/* 一致性 :
    竞写 : **只有"读到稍旧的数据"这一种** , 且它对查询而言是可以接受的 .
           读到的是某一刻的快照 : 某个版本可能刚被删 , 某个 repo 可能刚被建 ,
           查询仍可能列出它或看不到它 .
           这类陈旧读不构成错误 , 只需在呈现时说明 .
    原子性 : **单次调用是原子的 ; 多次调用之间不是** .
             故"列 repo → 再取它的版本"这两步之间 , 数据可能已经变了 ;
             本端口不提供跨调用的快照 , QueryLayer 也不假装有 .
*/
public interface QueryEngine {

    /* 组件释意 :
        一个 repo 的自动备份设置 , 只读形态 .
    */
    /* 影射的数据 :
        自动备份间隔 , 上次备份时刻 , 下次备份时刻 .
    */
    /* 一致性 :
        竞写 : 读到的是快照 , 可能已被改过 .
        原子性 : 单行读取原子 .
    */
    record AutoBackupView(Long repoId, Duration interval,
            Instant lastBackupTime, Instant nextBackupTime) {
    }

    /* 职责 : 列出库里全部 repo .
       输入 : 无 .
       输出 : 全部 repo 的投影 , 顺序由实现决定 ( 本层不假定 ) .
       一致性 : 单次查询原子 ; 读到的可能已被别人改过 . */
    List<Repo> listRepos();

    /* 职责 : 按 id 取一个 repo .
       输入 : repoId .
       输出 : 该 repo ; 不存在时为空 .
       一致性 : 单次查询原子 . */
    Optional<Repo> getRepo(Long repoId);

    /* 职责 : 列出一个 repo 名下的版本 id .
       输入 : repoId .
       输出 : 版本 id 列表 , 顺序由实现决定 ; 仓库不存在时为空表 .
       一致性 : 单次查询原子 ; 与随后的装载不是 . */
    List<Long> listVersionIds(Long repoId);

    /* 职责 : 按 id 取一个版本的**身份档** ( 装得最少 ) .
       输入 : versionId .
       输出 : 只带身份与目标路径的版本 ; 不存在时为空 .
       一致性 : 单次查询原子 . */
    Optional<Version> getVersionIdentity(Long versionId);

    /* 职责 : 按 id 取一个版本的**元信息档** ( 含文件夹结构与文件元信息 , 不含 chunk 顺序表 ) .
       输入 : versionId .
       输出 : 带元信息的版本 ; 不存在时为空 .
       一致性 : 单次查询原子 . */
    Optional<Version> getVersionMetaInfo(Long versionId);

    /* 职责 : 判定两个版本是否属于同一个 repo .
       输入 : 两个 versionId .
       输出 : 无 ; 不同仓即抛出 IllegalArgumentException .
       一致性 : 两次身份读取不在一个事务里 ;
                 期间若某个版本被删 , 读取会抛异常 —— 那是正确结果 ,
                 因为"两版都在"这个前提已经不成立 . */
    void requireFromSameRepo(Long versionId1, Long versionId2) throws java.sql.SQLException;

    /* 职责 : 取一份**自足的**版本快照 , 供对比使用 .
       输入 : versionId .
       输出 : 该版本的全貌 ( 结构 + 每个文件的身份与 chunk 顺序表 ) .
       一致性 : 单次读取原子 ; 与另一次读取不构成快照 . */
    com.lsla.lslanoe.Domain.RepoQueryEngine.VersionVO getVersionVOForDiff(Long versionId)
            throws java.sql.SQLException;

    /* 职责 : 取一个 repo 的自动备份设置 .
       输入 : repoId .
       输出 : 该设置 ; 未设置时为空 .
       一致性 : 单次查询原子 . */
    Optional<AutoBackupView> getAutoBackup(Long repoId);
}
