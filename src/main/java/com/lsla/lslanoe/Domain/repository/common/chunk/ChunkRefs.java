package com.lsla.lslanoe.Domain.repository.common.chunk;

import java.sql.SQLException;
import java.util.List;
import java.util.Map;
import java.util.Set;

/* 组件释意 :
    chunk 引用关系表的**数据契约** .
    它是一个**接口** : 描述 chunk 引用关系有哪些数据 , 以及对这些数据能做哪些事 ,
    而不规定它们存在哪里 .
    实现落在数据库一侧 ( Mapper ) ;
    但这份"契约"是 Repo 与 Version 共同关心的 ,
    故放在 common 包 , 由二者共同引用 .
    **它取代了原 ChunkCacheInDB** :
    原设计里 , 表的读写收在一个只由 ChunkManager 调用的内部件中 ,
    理由是"表的改动必须与内存镜像的刷新严格同步" ;
    现改为 : **表的操作归 Mapper , 内存镜像归 Repo 自身** ,
    二者的同步由调用方在同一个方法里依次做完 , 不必再靠"独占一个组件"来保证 .
    原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
            不需要用什么 engine和 manager帮助其管理其数据" .

    **它承载的是两张表** :
        表1  chunk_ref_version : 哪个版本需要这个 chunk . **chunk 存活的唯一权威判据** ;
        表2  chunk_ref_file    : 这个 chunk 属于哪个内部文件身份 . 身份归属的权威 .
    原话 : "我认为 对于 每个Repo , 需要一张 chunkHash-versionId 和 chunkHash-intnlFileId 表" ;
           "每个Repo只能管理和维护 自身的 chunk仓库 , 无法察觉到其他repo的chunk仓库 ,
            所以在设计数据库的时 , 应当把 repoId作为 主键" .
    **两张表都以 repoId 为主键的一部分** :
    使每个 repo 的引用关系天然隔离 , 一个 repo 看不见另一个 repo 的 chunk .
*/
/* 影射的数据 :
    无 . 本接口不持有任何数据 , 它只描述数据 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 登记"某版本需要某 chunk" ( 表1 ) .
    2. 登记"某 chunk 属于某内部文件身份" ( 表2 ) .
    3. 登记"某 chunk 的身份暂为空" , 待投票结束后补齐 .
    4. 清除某个版本在表1 中的全部行 .
    5. 查询本 repo 存活 chunk 的全集 ( 表1 去重 ) .
    6. 查询某个 chunk 命中的全部身份 ( 表2 ) .
    7. 清除本 repo 的全部引用关系 .
    8. 边界 : **不触碰文件系统** . chunk 文件的存取归 ChunkFiles .
    9. 边界 : **不分配 id , 不决定 chunk 的存废** .
       "哪些 chunk 该被删"是表1 与表2 作差得出的事实 , 由调用方裁决 .
*/
/* 一致性 :
    **本接口的每个方法 , 都会改动或读取共享的引用关系数据** ,
    故它们各自都处在"竞写一致性问题"的射程之内 .
    具体的判据如下 :
        一 , **表1 是 chunk 存活的唯一权威** . 任何"这个 chunk 还有没有人要"的问题 ,
            都以表1 的内容为准 ;
        二 , **表2 的身份一旦确定便不再改变** .
            这正是跨版本去重能够成立的前提 :
            同一 chunk 的身份若被后续版本改写 , 投票的依据就动摇了 ;
        三 , **一次写入不是天然原子的** .
            写表1 与写表2 是两次独立的写 ,
            中途失败会留下"引用已建 , 身份未定"的中间态 ,
            故上层必须把"落文件 + 落引用"整批安排在提交阶段 ,
            且**先落文件 , 后落引用** ;
        四 , **本接口自身不做加锁** .
            它是数据库抽象层 , 并发控制由数据库的事务与调用方的编排共同承担 ;
            但上层必须知道 : 跨多次调用的组合**没有原子性保证** .
*/
public interface ChunkRefs {

    /* 职责实现 :
        登记"某个版本需要某个 chunk" .
    */
    /* 接口释意 :
        输入 chunk 哈希与版本 id .
    */
    /* 接口职责 :
        维护表1 . 该表是 chunk 存活的唯一权威来源 , 备份与删除版本时都必须先维护它 .
    */
    /* 一致性 :
        竞写 : **存在** . 同一 chunk 可能被多个版本同时登记 .
               登记本身是幂等的 ( 同一对 (chunkHash , versionId) 重复登记无副作用 ) ,
               故并发登记不会互相破坏 .
        原子性 : **单条写入是原子的** .
               跨多条写入没有原子性 , 需上层用事务包裹 .
    */
    void writeVersionRef(String chunkHash, Long versionId) throws SQLException;

    /* 职责实现 :
        登记"某个 chunk 属于某个内部文件身份" .
    */
    /* 接口释意 :
        输入 chunk 哈希与内部文件身份 id .
    */
    /* 接口职责 :
        维护表2 . 表2 是身份归属的权威来源 ,
        也是各 File 投票时的命中依据 .
    */
    /* 一致性 :
        竞写 : **存在** . 同一 chunk 可能被多个文件同时认领身份 .
               **但一个 chunk 只能有一个身份** ,
               故此处必须用"插入或忽略"式的幂等写法 :
               先到者定身份 , 后来者不改 .
               这正是跨版本去重能够成立的关键 :
               同一 chunk 的身份一旦确定便不再改变 .
        原子性 : 单条写入是原子的 . 跨多条写入没有原子性 .
    */
    void writeFileRef(String chunkHash, Long intnlFileId) throws SQLException;

    /* 职责实现 :
        登记一个尚未确定归属的 chunk , 其身份暂为空 .
    */
    /* 接口释意 :
        输入 chunk 哈希 .
    */
    /* 接口职责 :
        把某个 chunk 以"身份暂为空"的形式登记进表2 ,
        随后再把该 chunk 文件写入本 repo 的 chunk 仓库 .
        身份留空是因为此时投票尚未完成 ,
        该 chunk 究竟归属哪个身份要等全部 chunk 切完才能判定 .
        空身份的行随后由 refreshIdentities 补上真正的身份 .
        原话 : "在chunkHash没有命中缓存的时候 , 那么就先将chunkHash写入
                (允许intnlFileId暂时为NULL) , 然后将 chunk文件 加入 repo的chunk仓库 中" .
    */
    /* 一致性 :
        竞写 : 存在 . 与 writeFileRef 同 .
        原子性 : 单条写入是原子的 .
    */
    void writePendingFileRef(String chunkHash) throws SQLException;

    /* 职责实现 :
        为一批已登记但身份待定的 chunk 补上真正的内部身份 .
    */
    /* 接口释意 :
        输入该文件本次的 chunk 哈希顺序表 , 以及该文件最终得出的内部身份 id .
    */
    /* 接口职责 :
        把该文件在切分过程中以"身份暂为空"登记进表2 的那些 chunk ,
        全部补上该文件的内部身份 , 使表2 的每一行都指向一个确定的身份 .
        已被别的文件先行补上身份的那些 chunk , 其身份保持原样不动 ,
        因为那说明该 chunk 已归属某个既有身份 , 本文件只是复用它 .
    */
    /* 一致性 :
        竞写 : **存在** . 多个文件可能同时为同一批 chunk 补身份 .
               但补身份是"以空补实" , 只在原值为空时生效 ,
               故并发补写不会互相破坏 , 结果与线程调度无关 .
        原子性 : **批量补写应当是一个事务** ,
               否则中途失败会留下"部分 chunk 已补 , 部分仍空"的中间态 .
               仍为空的那些 , 后续可由一次全量补齐修复 .
    */
    void refreshIdentities(List<String> chunkHashes, Long intnlFileId) throws SQLException;

    /* 职责实现 :
        删除某个版本在表1 中的全部行 .
    */
    /* 接口释意 :
        输入要删除的版本 id .
    */
    /* 接口职责 :
        清除该版本对 chunk 的引用 .
        原话 : "version被通过 versionEngine删除的时候 , 也应该传出 参数 versionId ,
                参数被传入 .removeCacheFresh() 里面 , 这个接口就 进行 维护 chunkHash - versionId ,
                也就是清除有对应的versionId的那些列" .
        **它不清表2 , 也不删 chunk 文件** :
        哪些 chunk 因此失去了全部版本引用 , 是"表1 中该哈希已无任何行"这一事实 ,
        判断与清理交由那次无头 chunk 扫描统一执行 .
    */
    /* 一致性 :
        竞写 : **存在** . 删除与一次正在进行的备份 ,
               可能命中同一批 chunk .
               上层必须保证二者在时间上互斥 ,
               否则刚写进来的引用会被这次删除误伤 .
        原子性 : **批量删除应当是一个事务** , 否则会删到一半 .
    */
    void removeVersionRefs(Long versionId) throws SQLException;

    /* 职责实现 :
        取得本 repo 存活 chunk 的全集 .
    */
    /* 接口释意 :
        无输入 , 输出本 repo 全部仍被版本引用的 chunk 哈希集合 .
    */
    /* 接口职责 :
        为物理清理提供存活基准 . 只有不在此集合中的 chunk 才允许被删除 .
    */
    /* 一致性 :
        竞写 : **存在** . 查询结果是一个时刻的快照 ,
               稍后仍可能有新的版本引用被建立 ,
               故据此作出的删除决定 , 必须在决策之后立刻执行 , 不应隔太久 .
        原子性 : 单次查询是原子的 .
    */
    Set<String> listLiveChunkHashes() throws SQLException;

    /* 职责实现 :
        取得某个 chunk 命中的全部内部文件身份 .
    */
    /* 接口释意 :
        输入 chunk 哈希 , 输出引用它的内部文件身份集合 .
    */
    /* 接口职责 :
        供身份识别投票对照 , 使内存与表2 一致 .
    */
    /* 一致性 :
        竞写 : **存在** . 查询结果可能稍后即被改写 .
               但身份一经确定便不再改变 , 故此处的陈旧读风险很低 .
        原子性 : 单次查询是原子的 .
    */
    Set<Long> listIntnlFileIds(String chunkHash) throws SQLException;

    /* 职责实现 :
        取得表2 的全量内容 , 供内存镜像对齐 .
    */
    /* 接口释意 :
        无输入 , 输出本 repo 全部"chunk 哈希 -> 内部文件身份集合"的引用对 .
    */
    /* 接口职责 :
        供 Repo 在实例化时把表2 装载进内存 , 使其自建立起便知悉全部 chunk 身份 .
        原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
    */
    /* 一致性 :
        竞写 : **存在** . 一次全量读取 , 期间可能有并发写入 .
               故装载之后 , 内存镜像与表2 之间存在一个短暂的不一致窗口 ;
               该窗口靠"备份前必须先装载一次"来收窄 .
        原子性 : **单次查询是原子的 , 但它与随后的内存装载不是** .
               若要严格一致 , 需把二者放进同一个事务 , 或用版本号比对 .
    */
    Map<String, Set<Long>> listAllFileRefs() throws SQLException;

    /* 职责实现 :
        清除本 repo 的全部 chunk 引用关系 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        删除表1 与表2 中命中本 repoId 的**全部**行 .
        **它用于整个 repo 被销毁的场合** :
        那时该 repo 名下的全部 version 一并消失 ,
        逐个版本去清引用既昂贵 , 又会产生"清了一半"的中间态 ;
        整个仓库都没了 , "哪些 chunk 变成了无头"这个问题便不复存在 ,
        引用关系一次清空即可 , 物理文件则另行整体删除 .
        原话 : "整个repo的全部数据删除掉" .
        **它只清引用 , 不碰物理文件** .
    */
    /* 一致性 :
        竞写 : 存在 . 上层必须保证此刻没有活跃备份 ,
               否则刚写进来的引用会被这次清空抹掉 .
        原子性 : **批量删除应当是一个事务** .
    */
    void removeAllRepoRefs() throws SQLException;

}
