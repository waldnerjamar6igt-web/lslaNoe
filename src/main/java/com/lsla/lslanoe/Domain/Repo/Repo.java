package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Repo.Enum.RepoStatusChange;
import com.lsla.lslanoe.Domain.Persistence.Repository;
import com.lsla.lslanoe.Domain.Repo.chunkManager.ChunkCacheInRAM;
import com.lsla.lslanoe.Domain.Repo.chunkManager.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.Repo.chunkManager.ChunkFileSys;
import com.lsla.lslanoe.Domain.Repo.version.Version;
import java.nio.file.Path;
import java.util.List;
import java.util.Objects;

/* 组件释意
    这是一个较重的业务对象 , 是单例对象 , 每个 Repo 都是该自动备份软件备份目标仓库的 投影 .
    需要在内存中持续存在 , 直到 整个软件 在 用户要求 下 对 其影射的 目标目录 彻底停止维护(删除) , Repo才进行销毁 .
*/
/* 持有的数据 :
    一 , 自身的身份与目标 .
        即本 Repo 是谁 , 它守护的是哪个路径 , 那个路径是个目录还是个文件 .
        原话 : "一个 Repo 指向本机的一个路径 ; 该路径只能是一个文件或一个文件夹" .

    二 , 本 Repo 的 chunk 机制子组件 , 共两个 , 分工明确 :
        一 , **ChunkCacheInRAM** : 持有 chunk 缓存 , 即 chunk 版本引用关系 ( chunkHash - versionId )
            与 chunk 文件引用关系 ( chunkHash - intnlFileId ) .
            它负责在 Repo 实例化时从数据库加载缓存 ,
            在版本备份与版本删除后刷新缓存 , 并把内存中的缓存同步到数据库 .
            **它的更新缓存的接口只由本 Repo 调用** :
            原话 : "其更新缓存的接口 只应该被 repo调用" .
            它还提供"当前时刻的缓存快照" , 供备份过程中的身份识别投票使用 .
            依据 : "chunkCacheInRAM 持有的是 缓存 , 包括 chunk版本引用关系 chunkHash - versionId
                    和 chunk与文件引用关系chunkHash-intnlFileId" .
        二 , **ChunkFileSys** : 持有本 Repo 的 chunk 文件仓库路径 , 以及
            一个"无畏并发同时新增写"的安全缓存 .
            它是 chunk 文件的**唯一写入口** : 新增与删除 chunk 一律经由它 .
            它也是并发去重的裁决点 : 备份期间多个 File 并发切出同一块时 ,
            由它原子地判定该由谁写盘 .
            依据 : "chunkFileSys 持有的就是 chunk文件仓库的 增删 权限 ,
                    并且 维护 一个高一致性 高并发 新增写 安全的 缓存 ,
                    其职责就是 新增 和 删除 chunk必须调用他" ;
                   "chunkFileSys 持有的数据是 仓库文件路径 和 一个 无畏并发同时新增写的缓存" .
        **本 Repo 自身不持有 chunk 仓库路径 , 更不对 chunk 文件作任何操作** :
        那条路径归 ChunkFileSys 独占 , 上层均不持有 .
        依据 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" .
        **本 Repo 是缓存改写的发起方** : 备份结束后 ,
        本 Repo 把 Version 产出的汇总结果交给 ChunkCacheInRAM 统一落库 ;
        版本删除后 , 本 Repo 把 versionId 交给它清理版本引用 .
        Version 与 File 只读缓存 , 备份结束后由本 Repo 把汇总结果交给它统一落库 .

    三 , Version 生命周期管理组件 的操控权限 
        即 VersionEngine . Version 的创建 , 懒加载与卸载都由它负责 ,
        因为 Version 的生命周期较为复杂 , 集中到专门的组件里管理 , 比散落在本 Repo 中更清晰 .
        原话 : "Version这个对象的 生命周期比较复杂 , 我认为需要 组建来管理Version的生命周期 ,
                包括 创建 , 懒加载 , 只读加载(此时Version不允许写操作) , 和 卸载 ,
                这些内容不能直接交给Repo管理 , 应该 创建一个 子组件 VersionEngine 来进行管理" .
        本 Repo **不直接持有 Version** , 一律经由它取得 .

    四 , 通往持久化数据的通道
        即读写自身数据所依赖的持久化抽象层 .
        原话 : "实例化Repo可以读写 自身及自身的历史Version在数据库中的数据" .
*/
/* 拥有的状态 :
    isAbnormal : 如果为 true , 则表明 Repo的要备份的目标路径失效了 (无法找到或者无法访问) , 如果为 false 则表明目标路径可以访问 , 可以正常备份 .

    另有一项由懒加载机制产生的过程状态 : 当前是否正持有已加载的 Version . 该状态由 VersionEngine 维护 ,
    它不是对外暴露的业务状态 , 只用于保证"一个操作结束后一定卸载" .
*/
/* 职责和边界 :
    对于目标路径进行备份操作 , 备份产生并且维护Version . 维护自身(不可新创建自身但可以删除) .
    实例化Repo可以读写 自身及自身的历史Version在数据库中的数据 .

    调用Version的还原职责 , 可以将Version 整体(包括其文件结构 , 文件 , 文件的metaData) 还原到指定路径下 .
    调用Version的维护备份产生的历史职责 , 提供对其的清理删除 操作 .
        在删除Version后, 进行维护chunk , 对于当前repo管理的chunk仓库做 去重处理 .

    彻底将自身影射的Repo停止维护(删除Version数据和chunk仓库等 , 销毁自身) .
    维护自身路径可达是否发生异常 , 并且提供检查后恢复异常的措施 .

    边界 :
    1. **Version 的整个生命周期由 VersionEngine 负责** . 外部不接触 Version :
       备份与还原时 , 本 Repo 经由 VersionEngine 取得 Version 的引用 ,
       操作完毕由 VersionEngine 卸载 . Version 的还原接口不开放给外部 ,
       不存在绕过本 Repo 直接还原某个 Version 的路径 .
       本 Repo **不自行实现 Version 的加载与卸载机制** , 那两项由 VersionEngine 承担 ;
       本 Repo 只负责"何时加载 , 何时卸载" .
    2. 本 Repo 只管理自己的 chunk 仓库 , 无法察觉其他 Repo 的 chunk 仓库 , 也不做跨 Repo 的全局去重 .
    3. 本 Repo 不分配 repoId 与 versionId , 那由 Repository 负责 .
    4. 本 Repo 的创建与销毁经由 RepoManageEngine 进行 , 该引擎只管理本 Repo 的生命周期 ,
       不转发备份与还原动作 . 使用者取得本 Repo 的引用后 , 直接调用 backUp / restoreVersionTo 即可 .
    5. 本 Repo 的职责限于 : 调用 Version 完成备份 , 以及维护本 Repo 仓库自身的状态 .
       备份的内在过程由 Version 完成 , 本 Repo 不代为编排 .
    6. **本 Repo 是 chunk 缓存改写的发起方** : 备份结束后 ,
       本 Repo 把 Version 产出的汇总结果交给 chunk 仓库组件 , 由它统一落库 .
       Version 与 File 自身不改写缓存 .
    7. **本 Repo 对 chunk 仓库的全部操作 , 一律经由 ChunkFileSys 完成** ,
       不直接接触 chunk 文件仓库 , 不直接读写 chunk 引用表 .
       原话 : "其对于 chunk文件仓库 没有写的权限" ;
              "其职责就是 新增 和 删除 chunk必须调用他" .
    8. **本 Repo 不持有 chunk 仓库的路径 , 也不对它作任何操作** .
       那条路径归 ChunkFileSys 独占 ;
       本 Repo 自身不创建 , 不删除 , 不写入 , 不遍历 chunk 文件 .
    9. **本 Repo 实例化的同时 , 其 chunk 缓存即被加载** :
       否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
       该加载由 ChunkCacheInRAM 完成 , 本 Repo 只在构造时触发它 .
    10. **本 Repo 是缓存快照的取用者** :
        备份开始前 , 本 Repo 向 ChunkCacheInRAM 取一次当前时刻的缓存快照 ,
        把它交给 Version.initBackUp , 再由 Version 层层传给各 File 用于投票 .
        快照一经取出便不再变化 , 故投票结果不受线程调度影响 .
*/


public class Repo {

    /* 目标形态 : 目录型还是文件型 . */
    public enum RepoType {
        /* 目标是一个文件夹 . 还原时在输出位置下建以原目录名命名的子目录 , 内含该目录树 . */
        DIRECTORY,
        /* 目标是一个文件 . 还原时在输出位置下直接写出该文件本身 . */
        FILE
    }

    /* 本 Repo 的 id . 由 Repository 分配 . 它同时也是本 Repo 在备份库中的目录名 ,
       也是 chunk 引用关系表中用于区分各 Repo 的组成部分 . */
    private final Long repoId;

    /* 要备份的目标本体路径 . */
    private final Path targetPath;

    /* 本 Repo 的目标形态 . 目录型与文件型在扫描方式与还原输出形态上不同 . */
    private final RepoType repoType;

    /* 本 Repo 的 chunk 缓存组件 . 它持有 chunk 的两条引用关系的内存镜像 ,
       负责缓存的加载 , 刷新 , 与数据库同步 , 并提供缓存快照 .
       **它的更新缓存的接口只由本 Repo 调用** . */
    private final ChunkCacheInRAM chunkCacheInRAM;

    /* 本 Repo 的 chunk 文件系统组件 . 它独占本 Repo 的 chunk 仓库路径 ,
       负责 chunk 文件的增删 , 并裁决并发写入 .
       本 Repo 自身不接触 chunk 文件 , 一律经由它行事 . */
    private final ChunkFileSys chunkFileSys;

    /* 持久化抽象层 . 本 Repo 借它读写自身在数据库中的数据 .
       它**不负责创建 Version** : Version 的创建必须经由 VersionEngine ,
       因为 Version 的生命周期由 VersionEngine 统一管理 ,
       而持久化层只是操作数据的抽象工具 , 不该越过 VersionEngine 去造出 Version . */
    private final Repository repository;

    /* 目标路径是否失效 . 为 true 时表明无法找到或无法访问 , 不可备份 . */
    boolean isAbnormal ;

    /* Version 生命周期管理组件 . 本 Repo 的 Version 由它创建 , 加载与卸载 .
       本 Repo 不直接持有 Version , 一律经由它取得 . */
    private final VersionEngine versionEngine;

    /* 职责实现 :
        构造一个 Repo 投影 , 指定其身份 , 目标路径 , chunk 支撑与持久化抽象层 .
    */
    /* 接口释意 :
        输入 repoId , 目标本体路径 , chunk 缓存组件 , chunk 文件系统组件 ,
        持久化抽象层 , Version 生命周期管理组件 .
    */
    /* 接口职责 :
        把本 Repo 的身份与目标固定下来 . 目标形态由目标路径的实际形态推得 ,
        因为一个路径要么是目录要么是文件 , 不存在第三种情形 .
        持久化抽象层的注入使本 Repo 能够自行读写自身在数据库中的数据 .
        **构造器不接收 chunk 仓库路径** : 该路径归 ChunkFileSys 独占 ,
        本 Repo 无权自行指定它在磁盘上的位置 .
        **构造的同时触发本 Repo 的 chunk 缓存加载** :
        Repo 一旦被造出来 , 就应当立刻拥有本 Repo 的全部 chunk 身份 ,
        否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
        原话 : "并且在软件Repo完成实例化的同时从数据库加载缓存到内存" .
    */
    public Repo(Long repoId, Path targetPath, ChunkCacheInRAM chunkCacheInRAM,
            ChunkFileSys chunkFileSys, Repository repository, VersionEngine versionEngine) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.targetPath = Objects.requireNonNull(targetPath, "targetPath");
        this.chunkCacheInRAM = Objects.requireNonNull(chunkCacheInRAM, "chunkCacheInRAM");
        this.chunkFileSys = Objects.requireNonNull(chunkFileSys, "chunkFileSys");
        this.repository = Objects.requireNonNull(repository, "repository");
        this.versionEngine = Objects.requireNonNull(versionEngine, "versionEngine");
        this.repoType = java.nio.file.Files.isDirectory(targetPath) ? RepoType.DIRECTORY : RepoType.FILE;
        /* 本 Repo 既然已经造出来 , 就必须立刻拥有本 Repo 的全部 chunk 身份 ,
           否则随后的备份无从投票 , 随后的还原也无从判断 chunk 是否还存在 .
           加载失败即意味着本 Repo 处于不完整状态 , 故令构造直接失败 ,
           而不是造出一个"看似可用实则残缺"的实例 . */
        try {
            chunkCacheInRAM.loadCacheFromDB();
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("chunk 缓存加载失败: repo " + repoId, e);
        }
    }

    public Long getRepoId() {
        return repoId;
    }

    public Path getTargetPath() {
        return targetPath;
    }

    public RepoType getRepoType() {
        return repoType;
    }

    public boolean isAbnormal() {
        return isAbnormal;
    }

    public void backUp() {
        /* 前置合法性 :
            当Repo处于 isAbnormal状态下 , 不可以进行此操作

        */
        if (isAbnormal) {
            throw new IllegalStateException("repo 处于异常状态 , 不可备份: " + repoId);
        }
        if (!java.nio.file.Files.exists(targetPath)) {
            throw new BackupPathUnreachableException(repoId, "备份目标路径不可达: " + targetPath);
        }

        /* 职责实现 :
            实现Repo组件承诺的备份操作 .
        */
        /* 接口释意 :
            无输入 . Version 由本 Repo 自行产生 , 不向外部暴露 .
        */
        /* 接口职责 :
            第一步经由 VersionEngine 在**数据库中**创建一个新的 Version ,
            预分配其 versionId , 该记录此时处于未初始化状态 ;
            第二步**显式加载**该 Version , 取得其实例 ;
            第三步向 chunk 缓存组件取一次**当前时刻的缓存快照** ,
            它反映的是上一次备份留下的身份分布 ,
            整个备份期间不再变化 ;
            第四步调用 Version 的 initBackUp , 把 chunk 文件系统组件与缓存快照一并传入 ,
            由 Version 内部扫描目标树 , 多线程地令各 File 各自完成切分与投票 ,
            并产出本次备份的汇总结果 ;
            第五步把汇总结果交给 chunk 缓存组件统一落库 , 并使内存缓存与引用表对齐 ;
            第六步由 VersionEngine 卸载该 Version ,
            **卸载时把本次备份产生的数据持久化到数据库** , 使其成为本 Repo 的一个历史版本 .
            原话 : "versionEngine的generateVersion(RepoId) ... 其职责是 操作数据库 ,
                    在数据库中生成未初始化的Version , 完成versionId的预先分配 ;
                    .generateVersion(RepoId) 应该返回 versionId , 此时versionEngine只是在数据库中创建 ,
                    不对其进行加载 , 要求 调用者必须手动 调用
                    VersionEngine.loadVersion(repoId,versionId)进行加载 ;
                    .loadVersion()接口 返回Version的引用 , 这时候Repo可以 调用Version提供的 initBackUp() ;
                    .initBackUp()不做数据库的写入 , 将Version备份产生的数据的持久化到数据库
                    由 versionEngine.unLoadVersion(repoId) 实现" .
            **数据库写入只发生在两处** : 第一步的建记录 , 与第四步的卸载持久化 .
            initBackUp 自身**不写数据库** , 它只在内存中完成初始化 ,
            并把新 chunk 写入 chunk 仓库 , 产出待刷新的缓存数据 .
            本 Repo 的职责限于**调用 Version 完成备份** , 备份的内在过程由 Version 自行完成 ,
            本 Repo 不代为编排 ; 同样 , 本 Repo 不直接持有 Version , 一律经由 VersionEngine 取得 .
            本接口只读自身 targetPath , 只写本 Repo 的 chunk 仓库 .
        */
        Long versionId = versionEngine.generateVersion(repoId);
        Version version = versionEngine.loadVersion(repoId, versionId);
        if (version == null) {
            throw new IllegalStateException("版本加载失败: repo " + repoId + " , version " + versionId);
        }
        /* 备份开始前 , 取一次当前时刻的缓存快照 .
           快照反映的是上一次备份留下的身份分布 , 在整个备份期间保持不变 ,
           故各 File 并发投票的结果不受线程调度影响 .
           快照是 record , 不可变 , 可被各 File 并发只读 . */
        ChunkCacheSnapshot cacheSnapshot = chunkCacheInRAM.snapshot();
        Version.BackUpSummary summary;
        try {
            summary = version.initBackUp(chunkFileSys, cacheSnapshot);
        } catch (java.io.IOException e) {
            throw new IllegalStateException("备份失败: repo " + repoId, e);
        }
        /* 备份完成后 , 由本 Repo 负责改写 chunk 缓存 :
           Version 与 File 只读缓存 , 不改写它 .
           汇总结果交由 chunk 缓存组件统一落库 : 补齐各文件的 chunk 身份 ,
           登记 chunk 与本版本的引用 , 并使内存缓存与引用表对齐 .
           **缓存的更新接口只由本 Repo 调用** . */
        try {
            chunkCacheInRAM.backUpCacheFresh(summary.fileRefs(), summary.versionId());
        } catch (java.sql.SQLException e) {
            throw new IllegalStateException("缓存改写失败: repo " + repoId, e);
        }
        /* 卸载该 Version : 它同时把本次备份产生的数据持久化到数据库 ,
           使其成为本 Repo 的一个历史版本 . */
        versionEngine.unLoadVersion(repoId);
    }

    public RepoStatusChange maintainSelfStatus(){
        /* 职责实现 :
            实现Repo组件承诺的维护自身状态 .
        */
        /* 接口释意 :
            1. 检查repo所影射的备份目标路径是否可以达到,是否有权限对文件进行读取操作
        */
        /* 接口职责 :
            检查目标路径当前是否可达 , 并据此转换自身的异常状态 ,
            返回本次检查所发生的状态变化 . 三种结果 : 未发生变化 , 由正常变为异常 , 由异常变为正常 .
        */

        boolean reachableNow = java.nio.file.Files.exists(targetPath);
        boolean abnormalNow = !reachableNow;
        if (abnormalNow == isAbnormal) {
            return RepoStatusChange.UNCHANGED;
        }
        isAbnormal = abnormalNow;
        return abnormalNow ? RepoStatusChange.BECAME_ABNORMAL : RepoStatusChange.RECOVERED_NORMAL;
    }

    public void restoreVersionTo(Long versionId , Path path) {
        /* 职责实现 :
            实现Repo承诺的 将其备份产生的 指定的历史版本整体 还原到 指定路经下的操作 .
        */
        /* 接口释意 :
            输入要还原的版本 id 与还原输出位置 .
        */
        /* 接口职责 :
            经由 VersionEngine 加载指定版本 , 取得其实例 ,
            调用其 restoreTo 依据内存中的元信息与本 Repo 的 chunk 文件系统组件
            将其还原到指定位置 , 操作结束后必定卸载该版本 .
            **本 Repo 不自行实现加载与卸载** , 那两项由 VersionEngine 承担 ;
            本 Repo 只决定何时加载 , 何时卸载 .
            **还原不需要另设"只读加载"这一路** :
            一个版本一旦完成备份 , 其元信息便不再变化 ;
            还原只是读取它 , 无需用另一个加载接口来防止误写 .
            卸载时把它原样写回数据库 , 运行时状态与数据库状态保持一致 .
            原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
                    versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
                    然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
            目录型 Repo 在输出位置下建以原目录名命名的子目录 , 内含该目录树 ;
            文件型 Repo 在输出位置下直接写出该文件本身 .
        */
        try {
            Version version = versionEngine.loadVersion(repoId, versionId);
            if (version == null) {
                throw new IllegalStateException("版本加载失败: " + versionId);
            }
            version.restoreTo(resolveOutputRoot(path), chunkFileSys);
        } catch (java.io.IOException e) {
            throw new IllegalStateException("还原失败: version " + versionId, e);
        } finally {
            versionEngine.unLoadVersion(repoId);
        }
    }

    /* 职责实现 :
        依据本 Repo 的目标形态 , 决定还原输出的根目录 .
    */
    /* 接口释意 :
        输入使用者指定的还原位置 .
    */
    /* 接口职责 :
        目录型 Repo 输出 <指定位置>/<原目录名>/ ; 文件型 Repo 输出 <指定位置>/<原文件名> .
    */
    private Path resolveOutputRoot(Path path) {
        Path fileName = targetPath.getFileName();
        String name = fileName == null ? "" : fileName.toString();
        return path.resolve(name);
    }

    public void removeSelf() {
        /* 职责实现 :
            实现Repo承诺的 删除 自身 , 彻底停止 对于影射的仓库的维护 , 并且删除Version数据的操作
        */
        /* 接口释意 :
            无输入 .
        */
        /* 接口职责 :
            删除自身所持有的任何数据,包括文件系统中的chunk仓库 , 并且调用Version删除历史数据和自身 . 销毁自身 .
        */
        throw new UnsupportedOperationException("Repo 移除实现待补");
    }

    public void removeVersion(Long versionId){
        /* 职责实现 :  实现Repo承诺的 删除备份产生的指定历史版本

        */
        /* 接口释意 :
            输入要删除的版本 id .
        */
        /* 接口职责 :
            删除一段历史 , 并维护本 Repo 的 chunk 仓库 .
            第一步经由 VersionEngine 删除该版本的元信息记录 ,
            并取回该版本曾占用的 chunk 哈希清单 ;
            第二步把 versionId 交给本 Repo 的 chunk 缓存组件 ,
            清除表1 中命中该 versionId 的行 ;
            第三步扫描并清除无头 chunk : 凡因此失去全部版本引用的 chunk ,
            其表2 的行与磁盘上的 chunk 文件都应被移除 .
            原话 : "chunkRepository的职责就是 删除 对应的chunk - version 列 ,
                    并且顺便执行一次 扫描并且清除无头chunk" ;
                   "其更新缓存的接口 只应该被 repo调用" .
            **清理无头 chunk 需两个组件配合 , 单靠其一无法完成** :
            缓存组件负责扫出哪些 chunk 已失去全部版本引用 , 并清掉它们在表2 中的行 ;
            文件系统组件负责删除磁盘上对应的 chunk 文件 .
            原话 : "其边界就是 清理无头chunk单靠其一个无法完成" ;
                   "chunkFileSys 持有的就是 chunk文件仓库的 增删 权限" .
            **本 Repo 不直接触碰 chunk 文件与引用表** , 这几步一律经由上述两个组件完成 .
        */
        List<String> removedChunkHashes = versionEngine.removeVersion(repoId, versionId);
        try {
            chunkCacheInRAM.removeCacheFresh(versionId);
            chunkCacheInRAM.cleanHeadlessChunk();
            chunkFileSys.removeHeadlessChunks(chunkCacheInRAM.listLiveChunkHashes());
        } catch (java.sql.SQLException | java.io.IOException e) {
            throw new IllegalStateException("chunk 引用清理失败: repo " + repoId, e);
        }
    }
}
