package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Repo.Enum.RepoStatusChange;
import com.lsla.lslanoe.Domain.Persistence.Repository;
import com.lsla.lslanoe.Domain.Repo.repoImplChildComponent.RepoChunkSupport;
import java.nio.file.Path;
import java.util.Objects;

/* 组件释意
    这是一个较重的业务对象 , 是单例对象 , 每个 Repo 都是该自动备份软件备份目标仓库的 投影 .
    需要在内存中持续存在 , 直到 整个软件 在 用户要求 下 对 其影射的 目标目录 彻底停止维护(删除) , Repo才进行销毁 .
*/
/* 持有的数据 :
    一 , 自身的身份与目标
        即本 Repo 是谁 , 它守护的是哪个路径 , 那个路径是个目录还是个文件 .
        原话 : "一个 Repo 指向本机的一个路径 ; 该路径只能是一个文件或一个文件夹" .

    二 , 在文件系统中其对应的 chunk 仓库的所有者身份
        即本 Repo 的 chunk 仓库在哪 , 以及通往 chunk 机制的门面 .
        原话 : "在文件系统中其对应的chunk仓库的所有者" ;
               "one repo's all version use one same chunkRepo" .
        同一个 Repo 的所有版本共用这一个 chunk 仓库 .

    三 , 懒持有 Version 备份产生的历史 Version
        (因为性能考虑 , 故将Version拆分为Repo的子组件 , 在语言和思维逻辑上Version依然为Repo的一部分 ,
        但是在代码上做了拆分(lazyLoad), Version在内存中的实例会占用大量的内存 , 故此分离 , 只有在需要的时候才将其实例化
        对其进行操作 , 操作结束后一定要调用卸载函数对其进行持久化卸载和销毁) .
        即当前在内存中持有(懒加载进来)的那个 Version . 同一时刻至多一个 , 操作结束必须卸载 .

    四 , 通往持久化数据的通道
        即产生 version , 维护 version , 读写自身数据所依赖的持久化抽象层 .
        原话 : "实例化Repo可以读写 自身及自身的历史Version在数据库中的数据" .
*/
/* 拥有的状态 :
    isAbnormal : 如果为 true , 则表明 Repo的要备份的目标路径失效了 (无法找到或者无法访问) , 如果为 false 则表明目标路径可以访问 , 可以正常备份 .

    另有一项由懒加载机制产生的过程状态 : 当前是否正持有已加载的 Version . 它不是对外暴露的业务状态 ,
    只用于保证"一个操作结束后一定卸载" .
*/
/* 职责和边界 :
    对于目标路径进行备份操作 , 备份产生并且维护Version . 维护自身(不可新创建自身但可以删除) .
    实例化Repo可以读写 自身及自身的历史Version在数据库中的数据 . 

    实现Version的lazyLoad , 在需要的情况下 从 持久化数据中 懒加在指定或者全部Version 到自身 .
    调用Version的还原职责 , 可以将Version 整体(包括其文件结构 , 文件 , 文件的metaData) 还原到指定路径下 .
    调用Version的维护备份产生的历史职责 , 提供对其的清理删除 操作 .
        在删除Version后, 进行维护chunk , 对于当前repo管理的chunk仓库做 去重处理 .

    彻底将自身影射的Repo停止维护(删除Version数据和chunk仓库等 , 销毁自身) .
    维护自身路径可达是否发生异常 , 并且提供检查后恢复异常的措施 .

    边界 :
    1. **Version 的整个生命周期由本 Repo 负责** . 外部不接触 Version :
       备份时由本 Repo 自行产生并填充 Version , 还原时由本 Repo 自行懒加载与卸载 .
       Version 的还原接口不开放给外部 , 不存在绕过本 Repo 直接还原某个 Version 的路径 .
    2. 本 Repo 只管理自己的 chunk 仓库 , 无法察觉其他 Repo 的 chunk 仓库 , 也不做跨 Repo 的全局去重 .
    3. 本 Repo 不分配 repoId 与 versionId , 那由 Repository 负责 .
    4. 本 Repo 的创建与销毁经由 RepoManageEngine 进行 , 该引擎只管理本 Repo 的生命周期 ,
       不转发备份与还原动作 . 使用者取得本 Repo 的引用后 , 直接调用 backUp / restoreVersionTo 即可 .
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

    /* 本 Repo 的 chunk 仓库路径 , 即 备份库/<repoId>/chunks/ . 本 Repo 是它的所有者 . */
    private final Path chunkRepoPath;

    /* 本 Repo 的 chunk 支撑门面 . 它是本 Repo 接触 chunk 机制的唯一入口 ,
       其内部持有切分器 / chunk 仓库 / 内存缓存 / 引用表组件 / 投票器 , 这些组件只服务于本 Repo . */
    private final RepoChunkSupport chunkSupport;

    /* 持久化抽象层 . 本 Repo 借它产生 version , 维护 version , 以及读写自身在数据库中的数据 . */
    private final Repository repository;

    /* 目标路径是否失效 . 为 true 时表明无法找到或无法访问 , 不可备份 . */
    boolean isAbnormal ;

    /* 当前在内存中持有(懒加载进来)的那个 Version . 同一时刻至多一个 , 操作结束必须卸载 . */
    private Version loadedVersion;

    /* 职责实现 :
        构造一个 Repo 投影 , 指定其身份 , 目标路径 , chunk 仓库路径 , chunk 支撑与持久化抽象层 .
    */
    /* 接口释意 :
        输入 repoId , 目标本体路径 , chunk 仓库路径 , chunk 支撑门面 , 持久化抽象层 .
    */
    /* 接口职责 :
        把本 Repo 的身份与目标固定下来 . 目标形态由目标路径的实际形态推得 ,
        因为一个路径要么是目录要么是文件 , 不存在第三种情形 .
        持久化抽象层的注入使本 Repo 能够自行读写自身及历史Version在数据库中的数据 ,
        从而实现 lazyLoad .
    */
    public Repo(Long repoId, Path targetPath, Path chunkRepoPath, RepoChunkSupport chunkSupport,
            Repository repository) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.targetPath = Objects.requireNonNull(targetPath, "targetPath");
        this.chunkRepoPath = Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        this.chunkSupport = Objects.requireNonNull(chunkSupport, "chunkSupport");
        this.repository = Objects.requireNonNull(repository, "repository");
        this.repoType = java.nio.file.Files.isDirectory(targetPath) ? RepoType.DIRECTORY : RepoType.FILE;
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

    public Path getChunkRepoPath() {
        return chunkRepoPath;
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
            第一步向 Repository 申请一个已分配 id 但尚未初始化的 Version ;
            第二步令该 Version 完成其备份初始化 : 由 Version 内部扫描目标树 ,
            多线程地令各 File 各自完成切分与投票 , 并在全部文件完成后统一刷新 chunk 缓存 ;
            第三步把该 Version 持久化 , 使其成为本 Repo 的一个历史版本 .
            Version 的整个生命周期由本 Repo 负责 , 外部无需也无需接触 Version .
            本接口只读自身 targetPath , 只写本 Repo 的 chunk 仓库 .
        */
        Version version = repository.generateVersion(repoId);
        try {
            version.initBackUp(targetPath, chunkSupport.chunker(), chunkSupport.chunkRepo(),
                    chunkSupport.chunkCacheInDB(), chunkSupport.chunkCacheInRAM(),
                    chunkSupport.voter());
        } catch (java.io.IOException | java.sql.SQLException e) {
            throw new IllegalStateException("备份失败: repo " + repoId, e);
        }
        repository.saveVersion(version);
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
            懒加载指定版本 , 依据其内存中的元信息与本 Repo 的 chunk 仓库将其还原到指定位置 ,
            操作结束后必定卸载该版本 .
            目录型 Repo 在输出位置下建以原目录名命名的子目录 , 内含该目录树 ;
            文件型 Repo 在输出位置下直接写出该文件本身 .
        */
        try {
            LazyLoadVersion(versionId);
            Version version = loadedVersion;
            if (version == null) {
                throw new IllegalStateException("版本加载失败: " + versionId);
            }
            version.restoreTo(resolveOutputRoot(path), chunkRepoPath);
        } catch (java.io.IOException e) {
            throw new IllegalStateException("还原失败: version " + versionId, e);
        } finally {
            unLoadVersion();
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
            将Version从数据库中实例化后,调用其删除操作 , 并且维护 chunk仓库 .
        */
        throw new UnsupportedOperationException("版本删除实现待补");
    }

    private Version LazyLoadVersion(Long versionId) {
        /* 职责实现 : 实现Repo Version的 lazyLoad

        */
        /* 接口释意 :
            输入要加载的版本 id .
        */
        /* 接口职责 :
            从持久化数据中把指定版本连同其文件夹结构 , 文件metaData 与 chunk顺序表一并加载进内存 ,
            使其可以被还原 . 加载期间 , 内存中的元信息与数据库中的元信息同时存在 ,
            还原只依赖内存中的这一份 .
        */

        /* 失败场景 :
            1. 该Repo已经有 加载成功的 Version .
            2. 不存在对应VersionId的 Version 在数据库中 , 无法实例化 .
         */

        if (loadedVersion != null) {
            throw new IllegalStateException("本 Repo 已持有加载中的 Version: " + loadedVersion.getVersionId());
        }
        loadedVersion = repository.loadVersion(repoId, versionId);
        if (loadedVersion == null) {
            throw new IllegalStateException("版本不存在: repo " + repoId + " / version " + versionId);
        }
        return loadedVersion;
    }


    private void unLoadVersion() {
        /* 职责实现 :
            实现Repo Version的 lazyLoad 后卸载 .
        */
        /* 接口释意 :
            在每个Repo内每个操作加载了Version后 , 在操作结束时 ,
            一定要对Version进行卸载 , 以结束其生命周期 , 绝对不可以让Version 活到 操作结束之后 . 否则会违反Version的生命周期原则 ,
            造成很严重的泄漏问题 .
        */
        /* 接口职责 :
            将Repo当前持有的Version实例全部 持久化 卸载 销毁 . 确保Repo最终在操作完成后最终处于无Version懒加载状态
        */
        /* 失败场景 :
            无 , 如果没有Version 处于 加载状态 , 那么算作是幂等 , 不算做是失败 .
         */

        loadedVersion = null;
    }



}
