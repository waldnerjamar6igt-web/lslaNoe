package com.lsla.lslanoe.Domain.Persistence;

import com.lsla.lslanoe.Domain.Repo.Repo;
import com.lsla.lslanoe.Domain.Repo.Version;

import java.nio.file.Path;
import java.util.List;

/* 组件释意 :
    repository 组件 , 是操作关系型数据库的抽象层 .
    原话 : "repository组件 是操作关系型数据库的抽象层 , 职责是 在repo和version创建时候 ,
    先提供接口在数据库中创建对象(实际上就是分配Id和相应的存储结构) ,
    在软件启动时 从数据库中获取repo , 在 需要还原时 从数据库中 获得version(主要是文件结构和文件meta data) ,
    提供repo和version的刷新一致性接口 用以维持当前运行时repo 和version 的数据和状态 与 数据库中的状态一致 ,
    对于 autoBackUper 提供储存 每个repo的自动备份间隔时间 和 刷新一致性 .
    设计上 关系型数据库 只管 可以被字段化的部分 , 备份产生的 数据文件 并不在其职责范围内 , 数据库只是持有其路径引用 .
    由repo和version运行时对象 管理 其目标路径文件和历史版本文件 ." .

    它不是一个独立的业务部件 , 而是 **RepoManageEngine 与 Repo 共同依赖的下级组件** :
        一方面 , RepoManageEngine 借它创建 repo ( 分配 repoId 与存储结构 ) 与销毁 repo ;
        另一方面 , Repo 借它读写自身与自身历史版本在数据库中的数据 .
    因此它不独立对使用者暴露 , 只被上述二者依赖 .

    **它是操作数据的抽象工具 , 不是业务决策者** :
    它只回答"数据在数据库里是什么样 , 怎么写进去 , 怎么读出来" ,
    不回答"这份数据该不该存在 , 该由谁持有 , 该在什么状态下存在" .
    故 Version 的创建必须经由 VersionEngine , 而非由本组件自行决定 .
    原话 : "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
            version的创建必须通过versionEngine进行" .
*/
/* 影射的数据 :
    本组件自身不持有业务数据 , 只持有数据库连接等基础设施 . 业务数据在数据库中 .
*/
/* 拥有的状态 :
    无 ( 除数据库自身状态外 , 本组件不维护任何运行时业务状态 ) .
*/
/* 职责和边界 :
    1. 在 repo 创建时分配 Id 与相应的存储结构 .
    2. 在软件启动时从数据库中获取全部 repo .
    3. 在需要还原时从数据库中获得 version ( 主要是文件夹结构 , 文件metaData 与 chunk顺序表 ) .
    4. 提供 repo 与 version 的刷新一致性接口 .
    5. 为 autoBackUper 储存每个 repo 的自动备份间隔时间并提供刷新一致性 .
    边界 :
    1. 只管可以被字段化的部分 ( repoId , versionId , 文件夹结构 , 文件和文件夹的 metaData ,
       路径引用 , 自动备份间隔等 ) ; 备份产生的数据文件本身不在其职责范围内 , 只持有路径引用 .
    2. 不管理目标路径文件和历史版本文件 — 那是 Repo 与 Version 运行时对象的职责 .
    3. 不执行备份 , 不维护路径状态 , 不持有 autoBackUpSwitch .
    4. 不操作 chunk 引用关系表 — 那是 Repo 的子组件 ChunkManager 的职责 .
    5. 不负责系统日志 .
    6. **本组件是"伪删除"的执行者** :
       上层对象 ( Repo / Version ) 的删除接口 , 本身不删任何一行 ,
       只在内存中打一个待删除标记 , 再由本组件的一次写回扫描该标记 ,
       真正完成清除 .
       原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
               这个接口内部会扫描这个标记 , 如果 isRemoved=true ,
               那么其就会将整个repo的全部数据删除掉" ;
              "version.removeSelf(); 的实现机制应该同理" .
       **这样安排的好处** :
       删除与随后的落库 , 落在同一次持久化往返里 ,
       上层不必操心"标记打在哪一行 , 谁来扫它 , 扫到之后做什么" .
    7. **本组件把 repo 的元数据与它的状态分作两行** :
       一 , repo 的元数据行 ( targetPath , generateTime , versionIds ) ;
       二 , repo 的状态行 ( 是否异常 , 变更序号 , 上次检查时刻 ) .
       之所以分行 , 是因为二者是**两条不同的不变量** ,
       各有自己的触发时机 ; 若共处一行 , 两次写回就会互相覆盖 ,
       后写的那一次把前一次顺手抹掉 .
       状态行只由 RepoStatus 写 , 元数据行只由 Repo 写 .
       原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
               因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
               竞争写入下 的一致性问题" .
    8. **本组件只是操作数据的抽象工具 , 不负责创建 Version** :
       Version 的创建必须经由 VersionEngine .
       原话 : "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
              version的创建必须通过versionEngine进行" .
       原因在于 Version 的生命周期由 VersionEngine 统一管理 ,
       持久化层若能直接造出 Version , 就等于开了一条绕过生命周期管理的旁路 ,
       会出现无人持有 , 无人卸载 , 无人写回的 Version .
       本组件在本件事上只提供"建立 Version 的数据库记录并分配其 versionId"这一项底层操作 ,
       由 VersionEngine 调用 ; 本组件自身不组装 Version 对象 , 也不决定其状态 .
*/
public interface Repository {

    /* 职责实现 :
        实现Repository承诺的 在 repo 创建时 , 先在数据库中创建对象(实际上就是分配Id和相应的存储结构) .
    */
    /* 接口释意 :
        输入备份目标本体路径 .
    */
    /* 接口职责 :
        为新 repo 分配 repoId , 在备份库中建立以其命名的专属文件夹 ,
        构造出持有该 id 与目标路径的 Repo 并返回 .
        本方法由 RepoManageEngine 在创建 repo 时调用 .
        **装配契约** : 实现本方法时 , 需为该 repo 装配好它的全部子组件 :
        一 , **ChunkManager** , 即该 repo 专属的 chunk 管理器 ,
            它是该 repo 的整个 chunk 文件仓库 , 版本 chunk 引用表 ,
            与 file 历史身份快速识别缓存的**绝对掌控者** ;
        二 , **VersionEngine** , 即该 repo 的 Version 生命周期管理组件 ,
            它需要本持久化抽象层与该 repo 的 id ;
        三 , 上述两者与该 repo 的 id , 一并注入 Repo ,
            并把该 repo 的 chunk 仓库路径交给 ChunkManager .
        由于 VersionEngine 需要本组件 , 而本组件在构造 Repo 时才把它装进去 ,
        实现时传入本组件自身的引用即可 —— VersionEngine 只持有引用 , 不在构造期使用它 .
        **chunk 仓库路径不由本组件交给 Repo 持有** : 它归 ChunkManager 独占 ,
        Repo 只是转交 , 自身不持有 , 也不对该路径作任何操作 .
        原话 : "我对其设计成一个 每个repo都有的一个组件对象 ,
                是一个 非常底层的 , 和当前 Repo Version的 深度定制化
                备份和还原机制 深度耦合在一起的 一个 技术实现 部件" .
        原话 : "所以Version的创建过程 应该先调用Version version = repository.generateVersion(Long RepoId) .
        将repoId传入 , 然后其传出已经分配Id但是还为初始化的Version对象 , 然后 repo.backUp(version) ;
        将version传入 , 由Repo的backUp方法内部将其初始化和填充数据 . 然后 repository.save(version)" .
    */
    Repo generateRepo(Path targetPath);

    /* 职责实现 :
        实现Repository承诺的 在 version 创建时 , 先在数据库中创建对象(实际上就是分配Id和相应的存储结构) .
    */
    /* 接口释意 :
        输入所属的 repoId .
    */
    /* 接口职责 :
        为新 version 在数据库中建立记录并分配其 versionId ,
        **并把该 Repo 的 targetPath 一并写入这条记录** ,
        传出**已经分配Id但还未初始化**的 Version 对象 ,
        其数据本体目录为 备份库/<repoId>/<versionId>/ .
        **本方法只能由 VersionEngine 调用** , 而非由 Repo 直接调用 :
        Version 的创建是 Version 生命周期的一个阶段 ,
        而 Version 的生命周期由 VersionEngine 统一管理 .
        原话 : "VersionEngine.generateVersion() . 这个接口的职责 是 创建数据库中的Version ,
                此时Version处于一种未初始化状态" ;
               "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
                version的创建必须通过versionEngine进行" ;
               "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分 ,
                所以 version.initBackUp() 这个接口 不需要传入参数" .
        **目标路径在此时写入 , 而不是在备份那一刻才查** :
        一个版本备份的是哪棵树 , 自其诞生起就是确定的事实 ;
        写入之后 , 版本记录自初生起便是完整的 ,
        备份动作也不必再去回查它 .
        本组件在此只提供"建记录 + 分配 id + 写入 targetPath + 组装空壳 Version"
        这一项底层操作 , 它不决定 Version 的后续状态 , 也不知道它将被如何使用 .
    */
    Version generateVersion(Long repoId);

    /* 职责实现 :
        实现Repository承诺的 在软件启动时从数据库中获取repo .
    */
    /* 接口释意 :
        无输入 , 输出数据库中的全部 repo .
    */
    /* 接口职责 :
        每个返回的 repo 都是系统所管理的某一个 repo 的独立投影 , 而不是全部 repo 的汇总 .
        本方法由 RepoManageEngine 在软件启动时调用 .
    */
    List<Repo> loadRepos();

    /* 职责实现 :
        实现Repository承诺的 在需要还原时从数据库中获得version .
    */
    /* 接口释意 :
        输入所属 repoId 与要获取的 versionId .
    */
    /* 接口职责 :
        取出该 version 的文件夹结构 , 每个文件的 metaData 与 chunk 顺序表 ,
        构造出已持有这些元信息的 Version 实例并返回 , 使其在内存中具备还原能力 .
        元信息以 FolderStructure 与 File 的形式承载 , 二者都是 Version 的子组件 .
        元信息的组装由 Version 自身完成 , 本组件只负责读出数据 .
        失败场景 : 该 versionId 在数据库中不存在时 , 抛出运行时异常 , 不返回 null .
        本方法由 **VersionEngine** 在懒加载版本时调用 .
    */
    Version loadVersion(Long repoId, Long versionId);

    /* 职责实现 :
        实现Repository承诺的 提供repo和version的刷新一致性接口 .
    */
    /* 接口释意 :
        输入已被 Repo 备份填充的 version .
    */
    /* 接口职责 :
        把该 version 备份产生的一切数据持久化到数据库 :
        一 , 该版本的文件夹结构 ;
        二 , 全部文件的基本信息 ( 相对路径 , 大小 , 修改时间 , 权限 , 属主属组 ) ;
        三 , 每个文件的历史身份 ( fileId 与 intnlFileId ) ;
        四 , 每个文件的 chunk 哈希顺序表 .
        使运行时状态与数据库状态保持一致 .
        **本方法由 VersionEngine 在卸载版本时调用** :
        Version 的备份动作 ( initBackUp ) 自身不写数据库 ,
        备份产生的数据统一在卸载时落库 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 versionEngine.unLoadVersion(repoId) 实现" .
    */
    void saveVersion(Version version);

    /* 职责实现 :
        查询某个 version 引用到的全部 chunk 哈希 .
    */
    /* 接口释意 :
        输入所属的 repoId 与 versionId .
    */
    /* 接口职责 :
        读出该 version 在 chunk 引用关系表1 中所占的全部 chunk 哈希 ,
        即"这个版本需要哪些 chunk" .
        供版本删除动作使用 : 版本被删除后 , 它所占的那些 chunk 引用行即被清除 ,
        而其中已无任何版本引用的 chunk 便成为无头 chunk , 需另行清理 .
        本方法只查询 , 不做任何删除 .
    */
    List<String> listChunkHashesOfVersion(Long repoId, Long versionId);

    /* 职责实现 :
        删除一个 version 在数据库中的记录 .
    */
    /* 接口释意 :
        输入所属 repoId 与要删除的 versionId .
    */
    /* 接口职责 :
        把该 version 的元信息记录从数据库中移除 , 使其不再是一个历史版本 .
        本组件只管元信息记录的删除 , **不管 chunk 引用关系的清理** :
        后者属于 chunk 管理器的职责 , 且必须先删表1 中该版本的行 ,
        再据此判断哪些 chunk 失去了全部版本引用 .
        本方法由 VersionEngine 在删除版本时调用 .
        **本方法承载的是"伪删除"** :
        真正的元信息清除 , 由一次写回动作 ( refreshVersion ) 扫描待删除标记后完成 ,
        使删除与随后的落库 , 落在同一次持久化往返里 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
    */
    void removeVersion(Long repoId, Long versionId);

    /* 职责实现 :
        把一个 repo 的当前状态写回数据库 , 并在其已被标记待删除时 , 真正清除其全部数据 .
    */
    /* 接口释意 :
        输入运行时 repo .
    */
    /* 接口职责 :
        **本接口是"伪删除"的落笔处** :
        Repo.removeSelf() 只在内存中打一个标记 , 再调用本接口 ;
        本接口在写回标记之外 , 还要扫描该标记 ,
        若其已被置上 , 便把该 repo 的**全部**数据一并清除 :
        一 , 其名下全部 version 的元信息记录 ;
        二 , 其全部 chunk 引用关系 ;
        三 , 其全部自动备份设置 ;
        四 , 其自身的记录 .
        原话 : "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
                这个接口内部会扫描这个标记 , 如果 isRemoved=true ,
                那么其就会将整个repo的全部数据删除掉" .
        **清除 chunk 引用关系与删除 chunk 物理文件 , 须由 chunk 管理器完成** :
        本组件不持有 chunk 仓库路径 , 也不认识 chunk .
        故本接口负责数据库一侧 , 物理一侧由调用方另行安排 ;
        两者必须**先引用后文件** , 否则会产生悬挂引用 .
        **它同时承担 repo 的刷新一致性** :
        把该 repo 的当前状态 ( 包括其路径可达状态 , 其 version 引用 ) 写回数据库 ,
        维持运行时与数据库一致 .
        它取代了旧的 refreshRepo —— 二者本就是同一个动作 ,
        合并为一份 , 避免两份写回逻辑各自漂移 .
    */
    void saveRepo(Repo repo);

    /* 职责实现 :
        把一个 repo 的路径可达状态写回数据库 .
    */
    /* 接口释意 :
        输入运行时 repo 状态 .
    */
    /* 接口职责 :
        写回 RepoStatus 所持有的那一行 .
        **该行独立于 repo 的元数据行 , 单独成行** :
        "保存 repo 元数据"与"更新路径状态"是**两条不同的不变量** ,
        各有自己的触发时机 ;
        若二者共处一行 , 两次写回就会互相覆盖 , 后写的那次把前一次顺手抹掉 ,
        这就是丢失更新 .
        原话 : "应该将 repoStatus 从 repo对象里面拆分出来作为一个对象 ,
                因为其本身 也面临着 repoAutoMaintainer 和 用户 手动触发 自动维护repo状态的
                竞争写入下 的一致性问题" .
        **该行只由 RepoStatus 写** , 别的组件连碰都不碰 ,
        于是这一行上的并发问题 , 收敛在 RepoStatus 内部一把锁里 .
    */
    void saveRepoStatus(RepoStatusState state);

    /* 职责实现 :
        读出一个 repo 的路径可达状态 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供 Repo 在实例化时 , 把该 repo 的初始状态喂给 RepoStatus .
        该 repo 从未检查过时 , 返回 null .
    */
    RepoStatusState loadRepoStatus(Long repoId);

    /* 职责实现 :
        删除一个 repo 在数据库中的记录 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        把该 repo 的记录从数据库中移除 , 使其不再是一个被维护的仓库 .
        **本方法只管 repo 自身的记录** :
        其名下 version 的元信息 , 其 chunk 引用关系 , 其自动备份设置 ,
        皆由 saveRepo 在扫描到待删除标记时一并清除 ;
        其 chunk 物理文件 , 归 chunk 管理器所有 .
        原话 : "整个repo的全部数据删除掉" .
    */
    void removeRepo(Long repoId);

    /* 职责实现 :
        读取一个 repo 是否已被标记为待删除 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供持久化层自身的级联删除 , 以及外部的查询 ,
        得知该 repo 是否已进入待删除状态 .
        该标记是"伪删除"的凭据 : 它先落在行上 , 再由一次写回动作真正触发级联清除 .
    */
    boolean isRepoRemoved(Long repoId);

    /* 职责实现 :
        读取一个 version 是否已被标记为待删除 .
    */
    /* 接口释意 :
        输入所属 repoId 与 versionId .
    */
    /* 接口职责 :
        同 isRepoRemoved , 是"伪删除"的凭据 :
        version 先把待删除标记写在行上 , 再由一次写回动作真正触发其元信息的清除 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
    */
    boolean isVersionRemoved(Long repoId, Long versionId);

    /* 职责实现 :
        实现Repository承诺的 version 的刷新一致性 .
    */
    /* 接口释意 :
        输入运行时 version .
    */
    /* 接口职责 :
        把该 version 的当前内存状态写回数据库 .
        **本方法同时是"销毁 version"的落笔处** :
        若该 version 已被标记为待删除 , 本方法在写回标记之外 ,
        还要把该 version 的元信息记录真正清除 , 使其不再是一个历史版本 .
        原话 : "version.removeSelf(); 的实现机制应该同理" .
        **它不负责 chunk 引用关系的清理** :
        那属于 chunk 管理器的职责 .
    */
    void refreshVersion(Version version);

    /* 职责实现 :
        实现Repository承诺的 为 autoBackUper 储存每个repo的自动备份间隔时间 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        读出该 repo 的自动备份状态 ; 不存在时返回 null .
    */
    AutoBackupState loadAutoBackupState(Long repoId);

    /* 职责实现 :
        实现Repository承诺的 为 autoBackUper 提供自动备份状态的刷新一致性 .
    */
    /* 接口释意 :
        输入运行时自动备份状态 .
    */
    /* 接口职责 :
        把该自动备份状态写回数据库 .
    */
    void saveAutoBackupState(AutoBackupState state);

    /* 职责实现 :
        取得指定 repo 的全部版本 id .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        供上层判断某版本是否存在 , 以及统计该 repo 的版本数量 .
    */
    List<Long> listVersionIds(Long repoId);

    /* 组件释意 :
        自动备份状态 .
    */
    /* 影射的数据 :
        1. repoId : 所属 repo .
        2. interval : 自动备份间隔 .
        3. lastBackupTime : 上次备份时间 .
        4. nextBackupTime : 下次备份时间点 .
    */
    /* 拥有的状态 :
        无 .
    */
    /* 职责和边界 :
        1. 只承载 autoBackUper 所需的自动备份相关字段 .
        2. 边界 : 不含 autoBackUpSwitch , 那是 autoBackUper 的运行时状态 .
    */
    record AutoBackupState(Long repoId, java.time.Duration interval,
                           java.time.Instant lastBackupTime, java.time.Instant nextBackupTime) {
    }

    /* 组件释意 :
        一个 repo 的路径可达状态 , 在数据库中对应的那一行 .
        它**单独成行** , 不与 repo 的元数据混在一处 ,
        理由见 saveRepoStatus .
    */
    /* 影射的数据 :
        1. repoId : 所属 repo , 亦是本行的主键 .
        2. abnormal : 目标路径当前是否已失效 .
        3. revision : 变更序号 , 每落一次库自增 . 用于识别陈旧写入 .
        4. lastCheckedAt : 上次检查时刻 .
    */
    /* 拥有的状态 :
        无 . 这是一个不可变的行 .
    */
    /* 职责和边界 :
        1. 只承载 RepoStatus 所需的状态字段 .
        2. 边界 : 不含 repo 的元数据 ( targetPath , generateTime , versionIds ) ,
           那些归 saveRepo .
        3. 边界 : 不含 chunk 相关字段 , 不含 Version 相关字段 .
    */
    record RepoStatusState(Long repoId, boolean abnormal, long revision,
                           java.time.Instant lastCheckedAt) {
    }

}
