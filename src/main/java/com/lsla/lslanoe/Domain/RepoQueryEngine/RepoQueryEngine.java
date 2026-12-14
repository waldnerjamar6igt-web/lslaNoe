package com.lsla.lslanoe.Domain.RepoQueryEngine;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.Repo;
import com.lsla.lslanoe.Domain.repository.Version;
import com.lsla.lslanoe.Domain.repository.metainfo.File;
import com.lsla.lslanoe.Domain.repository.metainfo.FolderStructure;

import java.sql.SQLException;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    Repo 信息 搜索 读取 引擎
    **它也是"版本具体信息"的呈现之处** :
    Version 自身不提供面向使用者的纯读查询 ,
    那一路归本组件 .
    原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
            后面如果用户需要的话 就让 QueryEngine去实现即可" .
*/
/* 拥有的数据 :
    每个Repo的持久化数据(包括其Version部分) 的读入 权限 . 不具有任何写权限 .
*/
/* 拥有的状态 :
    无
*/
/* 职责和边界 :
    1. 查询软件当前维护的所有Repo的RepoIds , 在终端打印
    2. 查询指定 Repo 的详细数据 , 返回其 id , 维护路径 , 以及 pathStatus .
    3. 列出 指定 的Repo 部分 Version 的 VersionId , 及其备份时间 .
    4. 边界 : **不改动任何数据** . 它只读 , 只呈现 .
    5. 边界 : **版本的具体信息 , 归本组件呈现** ;
       Version 自身不开放面向使用者的纯读查询 .
       原话 : "后面如果用户需要的话 就让 QueryEngine去实现即可" .
    6. 边界 : **本组件不构造 Repo 与 Version** :
       它只读 Mapper 装配好的实例 ;
       即便要呈现一个版本的详情 , 也是向 Mapper 索取 ,
       而不是自行造一个 Version .
       原话 : "repo和version都必须通过mapper组件来实例化" .
    7. **现状 : 三个查询方法都还没有实现** , 调用即抛"查询实现待补" .
       本组件目前只是契约 , 不产生任何可用结果 .
*/
/* 一致性 :
    **本组件只读 , 故它面对的竞写只有"读到稍旧的数据"这一种 ,
    而那对查询而言是可以接受的** .
    一 , **它不持有任何状态** , 也不做任何写入 ;
        故它永远不会把数据写坏 .
    二 , **它读到的可能是一个正在被改变的快照** :
        例如某个版本刚被删除 , 查询仍可能列出它 ;
        或某个 repo 刚被创建 , 查询可能还看不到它 .
        这类陈旧读**不构成错误** , 只需在界面上说明 .
    三 , **它与写入方之间没有互斥关系** :
        写入方 ( Repo / Mapper ) 的锁 , 拦不住读 ;
        故本组件**不应当依赖那些锁来保证自己看到一致的快照** ,
        而应当在呈现时说明"这是一个时刻的视图" .
    四 , **对比所需的"同仓"判定归本组件** ( requireFromSameRepo ) :
        跨仓库的文件身份不可比 , 故谁的版本同仓 , 谁有资格被放在一起比 ,
        是装载之前就要拦下的事 .
*/
public class RepoQueryEngine implements com.lsla.lslanoe.Domain.QueryLayer.QueryEngine {

    /* 持久化抽象层 . 本组件只读它 , 从不写它 —— 见"职责和边界"第 4 条 .
       **它不缓存任何 Repo 或 Version 实例** : 每次查询即取即用 , 用完即弃 ,
       故本组件不会变成又一个"管别人生命周期"的东西 . */
    private final Mapper mapper;

    /* 职责实现 :
        装配一个查询引擎 .
    */
    /* 接口释意 :
        输入持久化抽象层 .
    */
    /* 接口职责 :
        只记下这个只读通道 ; 不做任何 IO , 不预先装载任何数据 .
        **本组件不自行创建 Mapper** : 生命周期在装配时已定 .
    */
    /* 一致性 :
        竞写 : 无 . 本方法只做一次引用装配 .
        原子性 : 不涉及 .
    */
    public RepoQueryEngine(Mapper mapper) {
        this.mapper = Objects.requireNonNull(mapper, "mapper");
    }

    /* 职责实现 :
        实现 QueryEngine 的**五个读原语** : 全部是 Mapper 上对应接口的一行转发 .
    */
    /* 接口职责 :
        **本组件不再是"边查边打印"的东西** :
        它只交数据 ; 排成什么样归 QueryLayer , 印到哪里归更上层 .
        原先这里那三个 void + 在终端打印的方法已删除 ——
        它们既没有实现 , 也没有调用者 , 且把"输出"混进了"查询" .
        原话 : "做一个 QueryLayer 作为 服务于用户 的 纯查询请求 抽象编排层" .
    */
    /* 一致性 :
        竞写 : 无 ( 只读 ) .
        原子性 : 每个方法都是一次读取 ; 方法之间不构成快照 .
    */
    @Override
    public List<Repo> listRepos() {
        return mapper.loadRepos();
    }

    @Override
    public java.util.Optional<Repo> getRepo(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        for (Repo repo : mapper.loadRepos()) {
            if (repoId.equals(repo.getRepoId())) {
                return java.util.Optional.of(repo);
            }
        }
        return java.util.Optional.empty();
    }

    @Override
    public List<Long> listVersionIds(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        return mapper.listVersionIds(repoId);
    }

    @Override
    public java.util.Optional<Version> getVersionIdentity(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        return java.util.Optional.ofNullable(mapper.getVersionIdentity(versionId));
    }

    @Override
    public java.util.Optional<Version> getVersionMetaInfo(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        return java.util.Optional.ofNullable(mapper.getVersionMetaInfo(versionId));
    }

    @Override
    public java.util.Optional<AutoBackupView> getAutoBackup(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        Mapper.AutoBackupState state = mapper.loadAutoBackupState(repoId);
        if (state == null) {
            return java.util.Optional.empty();
        }
        return java.util.Optional.of(new AutoBackupView(state.repoId(), state.interval(),
                state.lastBackupTime(), state.nextBackupTime()));
    }

    /* 职责实现 :
        **用例八 的第一步 : 拦下跨仓库的对比** .
    */
    /* 接口释意 :
        输入两个 versionId ; 无输出 , 不同仓即抛异常 .
    */
    /* 接口职责 :
        只比两个版本的**归属** ( repoId ) , 不比内容 :
        两个版本各自可能属于不同的 repo , 而跨仓库的文件历史身份不可比 ——
        同一串 intnlFileId 在 A 仓与 B 仓各是一个独立的东西 ,
        强行拿来对比会得出"大量搬家"这种假结论 .
        故必须在装载任何内容之前拦下 。
        **它只装配身份档** ( getVersionIdentity ) :
        判归属不需要一条 File 记录 , 故不付那份内存 .
        原话 : "queryEngine.requireFromSameRepo(version_1_Id , version_2_Id)" .
    */
    /* 一致性 :
        竞写 : 无 . 纯读 .
        原子性 : 两次身份读取不在一个事务里 ;
                 期间若某个版本被删 , 后一次读取会抛异常 —— 那是正确结果 ,
                 因为对比的前提 ( 两版都在 ) 已经不成立 .
    */
    @Override
    public void requireFromSameRepo(Long versionId1, Long versionId2) throws SQLException {
        Objects.requireNonNull(versionId1, "versionId1");
        Objects.requireNonNull(versionId2, "versionId2");

        Version v1 = mapper.getVersionIdentity(versionId1);
        Version v2 = mapper.getVersionIdentity(versionId2);

        if (!Objects.equals(v1.getRepoId(), v2.getRepoId())) {
            throw new IllegalArgumentException(
                    "两个版本不属于同一个 repo : " + versionId1 + " 属于 #" + v1.getRepoId()
                            + " , " + versionId2 + " 属于 #" + v2.getRepoId()
                            + " ; 跨仓库的文件内部身份不可比 , 故拒绝对比");
        }
    }

    /* 职责实现 :
        **用例八 的装载一步 : 把一个版本装成可供对比的 VersionVO** .
    */
    /* 接口释意 :
        输入 versionId ; 输出该版本的全貌快照 ( 含每个文件的内容指纹与历史身份 ) .
    */
    /* 接口职责 :
        **名字声明了装载多少** : "ForDiff" —— 要 CONTENT 档 .
        因为"内容变了没有"要靠每个文件的 chunk 顺序表 ,
        少了它 , 对比就只能说"文件大小变了" , 说不出"差在哪些块上" .
        原话 : "VersionVO被载入了 fileVO 和 folderStructionVO" .
        **它只做翻译 , 不做判定** :
        把 Version 的字段逐一搬进 record , 一个字节也不解释 ;
        谁变没变 , 归 VersionDiffEngine .
        **翻译之后立刻丢开 Version 实例** : 交出的 VO 是自足的快照 ,
        调用方不需要也不应该再回来看那个实例 .
    */
    /* 一致性 :
        竞写 : 无写 ; 但**读到的是一份可能稍旧的快照** ( 见类的一致性 ) .
        原子性 : 一次装载是一份独立的快照 ; 两次调用之间若有写入 ,
                 两份快照就不再来自同一瞬间 .
    */
    @Override
    public VersionVO getVersionVOForDiff(Long versionId) throws SQLException {
        Objects.requireNonNull(versionId, "versionId");

        /* 一次读取就装齐 : Version 的分档装载保证 getVersionForRestore 带全数据 . */
        Version version = mapper.getVersionForRestore(versionId);

        List<FileVO> fileVOs = new ArrayList<>();
        for (File f : version.getFiles()) {
            fileVOs.add(toFileVO(f));
        }

        return new VersionVO(version.getRepoId(), version.getVersionId(),
                version.getGenerateTime(), version.getTargetPath(),
                fileVOs, toFolderVO(version.getFolderStructure()));
    }

    /* 职责实现 :
        把一个 File 的元信息搬进不可变 record .
    */
    /* 接口职责 :
        逐项照抄 , 不解释 , 不判定 ; 未完成身份识别的文件 , intnlFileId 原样保留为 null .
    */
    /* 一致性 :
        竞写 : 无 . File 传进来即读 .
        原子性 : 单次翻译 , 无中间态可见 .
    */
    private static FileVO toFileVO(File f) {
        return new FileVO(f.getRelativePath(), f.getSize(), f.getLastModifiedTime(),
                f.getPermissions(), f.getOwner(), f.getGroup(),
                f.getChunkHashList(), f.getFileId(), f.getIntnlFileId());
    }

    /* 职责实现 :
        把一棵 FolderStructure 递归搬成 FolderNodeVO .
    */
    /* 接口职责 :
        递归深度 = 目录层数 ; 单文件型 repo 下入参为 null , 返回 null .
        逐层照抄属性 , 子节点次序保持不变 .
    */
    /* 一致性 :
        竞写 : 无 .
        原子性 : 整棵树翻译完才交出 , 不会给出半棵树 .
    */
    private static FolderNodeVO toFolderVO(FolderStructure folder) {
        if (folder == null) {
            return null;
        }
        List<FolderNodeVO> children = new ArrayList<>();
        for (FolderStructure child : folder.getChildren()) {
            children.add(toFolderVO(child));
        }
        return new FolderNodeVO(folder.getRelativePath(), folder.getLastModifiedTime(),
                folder.getPermissions(), folder.getOwner(), folder.getGroup(), children);
    }
}
