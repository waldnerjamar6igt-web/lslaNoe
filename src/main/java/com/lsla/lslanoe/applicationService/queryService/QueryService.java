package com.lsla.lslanoe.applicationService.queryService;

import com.lsla.lslanoe.applicationService.queryService.VersionVO;
import com.lsla.lslanoe.domain.versionDiffEngine.VersionDiff;
import com.lsla.lslanoe.domain.versionDiffEngine.VersionDiffEngine;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.version.Version;
import com.lsla.lslanoe.domain.repository.metainfo.File;
import com.lsla.lslanoe.domain.repository.metainfo.FolderStructure;

import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Objects;
import java.util.Set;
import java.util.TreeMap;

/* 组件释意 :
    **纯查询请求的抽象编排层** , 与 CommandService 相对 :
        CommandService 负责"改"那一路 : 装载 → 交给业务对象 → 落库 ;
        QueryService 负责"看"那一路 : 向引擎要数据 → 整理成给人看的形状 → 返回 .
    它服务于用户的查询请求 , 不持有任何业务数据 , 也不写任何一个字节 .

    **它为什么值得单独成层** :
    "用户问一句话"与"库里有哪些行"之间隔着三件事 :
        一 , **该问哪个引擎 , 问几次** ;
        二 , **怎么排** ( 排序 , 分页 , 汇总 ) ;
        三 , **返回什么形状** ( 给人看的记录 , 而不是持久化对象 ) .
    这三件事以前没有归属者 : 谁想显示点什么 , 谁就在 UI 里现写一遍 ,
    于是同一个"列版本"在不同入口里能有三份不同的实现 .
    收在这里 , 是为了让"软件向用户提供哪些查询"有一份唯一清单 .
    原话 : "做一个 QueryService 作为 服务于用户 的 纯查询请求 抽象编排层 ,
            利用 QueryMapper 实现 你认为 当前软件 应该 向 用户 提供的 基本 查询 请求" .

    **它只认识 QueryMapper , 不认识 CommandMapper** :
    查询的事实来源由引擎给出 , 本层不自己读库 ; 换引擎不改本层 .
*/
/* 影射的数据 :
    无 . 它不缓存任何 Repo 或 Version 实例 :
    每次查询即取即用 , 整理成记录后立即丢弃原实例 .
    **它也不影射结果** : 返回的每条记录都是一次查询的产物 ,
    下次再问会重新取 , 不保证与上次相同 ( 那正是"快照"的含义 ) .
*/
/* 拥有的状态 :
    无 . 除引擎引用外 , 本层不在两次调用之间记住任何东西 .
*/
/* 职责和边界 :
    1. **只编排不判定** : 它不知道"这个仓库该不该备份" ,
       也不判断"这个版本能不能还原" —— 那些是业务对象的语义 .
    2. **只读不写** : 没有落库 , 没有锁 , 没有事务 .
       原话 : "本组件只读 , 故它面对的竞写只有'读到稍旧的数据'这一种" .
    3. **不做终端输出** : 它返回记录 , 不打印 .
       要把记录变成文字 , 用 QueryFormatter ; 要印到哪里 , 是更上层的事 .
    4. **不构造 Repo 与 Version** : 一律向引擎索取 .
    5. **不假装一致** : 一次查询里的多次读取之间数据可能已经变了 ,
       故每条结果上都带着"这是某一刻的视图"的事实 , 不宣称实时 .
*/
/* 一致性 :
    竞写 : **本层不解决任何竞写 , 因为它不写** .
           它面对的唯一问题是陈旧读 : 查询过程中数据可能被改 .
           本层的处置是**如实呈现** , 而不是加锁 :
           要更"新"的结果 , 就再查一次 .
    原子性 : **单次查询内的多次引擎调用不构成一个快照** .
             例如列版本时先取 id 再逐个取身份 , 其间某个版本可能已被删 ;
             本层的做法是**跳过已经取不到的那些** ,
             并在结果里体现出来 ( 见 VersionSummary 的缺失处理 ) ——
             不做补偿 , 也不重试 .
*/
public class QueryService {

    /* 查询引擎 : 本层唯一的事实来源 . */
    private final com.lsla.lslanoe.domain.mapper.QueryMapper queryMapper;

    /* 职责实现 :
        装配一个查询层 .
    */
    /* 接口释意 :
        输入查询引擎 .
    */
    /* 接口职责 :
        只记下引用 ; 不做任何 IO .
    */
    /* 一致性 :
        竞写 : 无 .
        原子性 : 不涉及 .
    */
    public QueryService(com.lsla.lslanoe.domain.mapper.QueryMapper queryMapper) {
        this.queryMapper = Objects.requireNonNull(queryMapper, "queryMapper");
    }

    /* ------------------------------------------------------------------ */
    /* 查询一 : 我有哪些仓库 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        列出软件当前维护的全部仓库 , 每条给出"一眼能认出来"的几项 .
    */
    /* 接口释意 :
        无输入 ; 输出按 repoId 升序的仓库摘要 .
    */
    /* 接口职责 :
        回答"我有几个仓库 , 分别备份的是哪个路径 , 各有多少个版本" .
        **它不加载任何版本内容** : 版本数取自 repo 自己那份 id 列表 .
        这是本层最便宜的一个查询 , 也是用户最先要的那个 .
    */
    /* 一致性 :
        竞写 : 无 ( 只读 ) .
        原子性 : 一次全量读 ; 结果是一个时刻的视图 .
    */
    public List<RepoSummary> listRepos() {
        List<RepoSummary> out = new ArrayList<>();
        for (Repo repo : queryMapper.listRepos()) {
            out.add(RepoSummary.of(repo));
        }
        out.sort(Comparator.comparing(RepoSummary::repoId));
        return out;
    }

    /* 组件释意 :
        一个仓库的**摘要** —— 列表里的一行 .
    */
    /* 影射的数据 :
        repoId , 备份目标路径 , 目标形态 , 记录的路径状态 , 版本数 , 创建时刻 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 .
    */
    public record RepoSummary(Long repoId, Path targetPath, String repoType,
            PathStatus pathStatus, int versionCount, Instant generateTime) {

        static RepoSummary of(Repo repo) {
            return new RepoSummary(repo.getRepoId(), repo.getTargetPath(),
                    repo.getRepoType() == null ? null : repo.getRepoType().name(),
                    repo.getPathStatus(), repo.getVersionIds().size(), repo.getGenerateTime());
        }
    }

    /* ------------------------------------------------------------------ */
    /* 查询二 : 这个仓库是什么情况 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        给出一个仓库的详情 : 摘要 + 版本的时间跨度 + 自动备份设置 .
    */
    /* 接口释意 :
        输入 repoId ; 输出详情 ; 仓库不存在时抛出 IllegalArgumentException .
    */
    /* 接口职责 :
        回答"这个仓库最近一次备份是什么时候 , 多久自动备份一次" .
        **时间跨度靠两端的身份档装载** : 只取最早与最晚两个版本 ,
        不把中间版本的任何内容载进内存 —— 那正是显式装载档位的用处 .
        自动备份设置取不到时如实返回空 , 不编造默认值 .
    */
    /* 一致性 :
        竞写 : 无 ( 只读 ) .
        原子性 : 多次读取之间数据可能已变 ;
                 例如时间跨度算完之后又备份了一次 , 该跨度就是旧的了 .
                 本层不重试 , 也不加锁 —— 查询只需如实 .
    */
    public RepoDetail getRepo(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        Repo repo = queryMapper.getRepo(repoId).orElseThrow(() -> new IllegalArgumentException(
                "没有这个仓库 : " + repoId + " ( 查询的是某一刻的视图 , 它可能刚被删除 )"));

        List<Long> versionIds = sortedVersionIdsDesc(repo);
        Instant earliest = null;
        Instant latest = null;
        /* 只碰两端 : 版本 id 按分配次序递增 , 故尾是最早 , 头是最晚 . */
        if (!versionIds.isEmpty()) {
            earliest = queryMapper.getVersionIdentity(versionIds.get(versionIds.size() - 1))
                    .map(Version::getGenerateTime).orElse(null);
            latest = queryMapper.getVersionIdentity(versionIds.get(0))
                    .map(Version::getGenerateTime).orElse(null);
        }

        com.lsla.lslanoe.domain.mapper.QueryMapper.AutoBackupView auto = queryMapper.getAutoBackup(repoId).orElse(null);

        return new RepoDetail(RepoSummary.of(repo), versionIds.size(), earliest, latest,
                auto == null ? null : auto.interval(),
                auto == null ? null : auto.nextBackupTime());
    }

    /* 组件释意 :
        一个仓库的**详情** —— 摘要之外再加上"时间跨度"与"自动备份" .
    */
    /* 影射的数据 :
        摘要 , 版本数 , 最早 / 最晚备份时刻 , 自动备份间隔与下次时刻 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 ; 各字段来自不同时刻的读取 , 本就可能不齐 .
    */
    public record RepoDetail(RepoSummary summary, int versionCount, Instant earliestVersionTime,
            Instant latestVersionTime, java.time.Duration autoBackupInterval,
            Instant nextAutoBackupTime) {
    }

    /* ------------------------------------------------------------------ */
    /* 查询三 : 它有哪些历史版本 ( 分页 ) */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        列出某个仓库名下的版本 , **按时间从新到旧** , 分页 .
    */
    /* 接口释意 :
        输入 repoId , 页号 ( 从 1 起 ) , 每页条数 ; 输出一页版本摘要 .
    */
    /* 接口职责 :
        回答"这个仓库的版本历史 , 最近的那一页" .
        **只装身份档** : 每个版本只取 versionId / generateTime / targetPath ,
        绝不为了列表去加载文件夹结构或文件 ——
        一个仓库可能有一千个版本 , 列表没有理由把它们的内容全载进来 .
        **分页在内存里做** : 先取全部 id ( 只是一串数字 ) , 再切一页 ,
        页内才逐个装载身份 . 故代价与"页大小"成正比 , 与仓库总版本数无关 ——
        除了那串 id 本身 .
        **取不到的版本被跳过** : 取 id 与取身份之间可能有版本刚被删 ,
        那不是错误 ; 但页内条数因此可能少于 size , 结果里如实体现 .
    */
    /* 一致性 :
        竞写 : 无 ( 只读 ) .
        原子性 : 非快照 . 列表可能与"此刻真实的版本集合"不一致 :
                 刚删的仍可能出现 id , 刚建的反而缺席 .
    */
    public Page<VersionSummary> listVersions(Long repoId, int page, int size) {
        Objects.requireNonNull(repoId, "repoId");
        if (page < 1) {
            throw new IllegalArgumentException("页号从 1 起 , 收到 : " + page);
        }
        if (size < 1) {
            throw new IllegalArgumentException("每页条数必须为正 , 收到 : " + size);
        }

        Repo repo = queryMapper.getRepo(repoId).orElseThrow(() -> new IllegalArgumentException(
                "没有这个仓库 : " + repoId));
        List<Long> ids = sortedVersionIdsDesc(repo);

        int from = Math.min((page - 1) * size, ids.size());
        int to = Math.min(from + size, ids.size());

        List<VersionSummary> items = new ArrayList<>(to - from);
        for (Long versionId : ids.subList(from, to)) {
            queryMapper.getVersionIdentity(versionId)
                    .ifPresent(v -> items.add(VersionSummary.of(v)));
        }
        return new Page<>(page, size, ids.size(), items);
    }

    /* 组件释意 :
        一页查询结果 .
    */
    /* 影射的数据 :
        页号 , 每页条数 , 总条数 , 本页条目 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 ; items 可能因并发删除而少于 size .
    */
    public record Page<T>(int page, int size, int total, List<T> items) {

        /* 总页数 ; 总条数为 0 时算 0 页 ( 而不是 1 页空页 ) . */
        public int totalPages() {
            return total == 0 ? 0 : (total + size - 1) / size;
        }
    }

    /* 组件释意 :
        一个版本的**摘要** —— 版本列表里的一行 .
    */
    /* 影射的数据 :
        versionId , 所属 repoId , 备份时刻 , 该版本的备份目标根 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 .
    */
    public record VersionSummary(Long versionId, Long repoId, Instant generateTime,
            Path targetPath) {

        static VersionSummary of(Version version) {
            return new VersionSummary(version.getVersionId(), version.getRepoId(),
                    version.getGenerateTime(), version.getTargetPath());
        }
    }

    /* ------------------------------------------------------------------ */
    /* 查询四 : 这一版里到底有什么 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        给出一个版本的内容全貌 : 文件夹树 + 全部文件元信息 .
    */
    /* 接口释意 :
        输入 versionId ; 输出内容详情 ; 版本不存在时抛出 IllegalArgumentException .
    */
    /* 接口职责 :
        回答"这一版备份了哪些文件 , 各有多大" .
        **装元信息档 , 不装 content 档** : 文件元信息足以回答"有什么、多大、何时、权限" ,
        而每个文件的 chunk 顺序表才是内存大头 , 呈现列表不需要它 .
        故 VersionDetail 里**没有 chunk 数** —— 那是 content 档才有的东西 ,
        本查询刻意不取 , 以免"看一眼版本"就把它整个内容拖进内存 .
        文件夹树与文件列表都按相对路径排序 , 使同一份数据每次呈现次序一致 .
    */
    /* 一致性 :
        竞写 : 无 ( 只读 ) .
        原子性 : 元信息与文件夹结构来自同一次装载 , 故二者是一致的一份 ;
                 但它与"此刻库里的版本"仍可能不同 ( 快照 ) .
    */
    public VersionDetail getVersion(Long versionId) {
        Objects.requireNonNull(versionId, "versionId");
        Version version = queryMapper.getVersionMetaInfo(versionId)
                .orElseThrow(() -> new IllegalArgumentException(
                        "没有这个版本 : " + versionId + " ( 查询的是某一刻的视图 , 它可能刚被删除 )"));
        requireMetaInfo(version, "呈现一个版本的内容");

        List<FileSummary> files = new ArrayList<>();
        for (File file : version.getFiles()) {
            files.add(FileSummary.of(file));
        }
        files.sort(Comparator.comparing(f -> f.relativePath().toString()));

        FolderNodeView tree = version.getFolderStructure() == null
                ? null
                : FolderNodeView.of(version.getFolderStructure());

        return new VersionDetail(VersionSummary.of(version), tree, files,
                totalBytes(files));
    }

    /* 组件释意 :
        一个版本的**内容详情** .
    */
    /* 影射的数据 :
        摘要 , 文件夹树 ( 单文件型为 null ) , 文件元信息列表 , 本版逻辑总字节数 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 .
    */
    public record VersionDetail(VersionSummary summary, FolderNodeView folderTree,
            List<FileSummary> files, long totalBytes) {
    }

    /* 组件释意 :
        一个文件的**元信息视图** .
        注意它**不含 chunk 数** : 那要 content 档才拿得到 , 见 getVersion 的说明 .
    */
    /* 影射的数据 :
        相对路径 , 大小 , 修改时刻 , 权限位 , 属主 , 属组 , 文件 id , 内部身份 id .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 .
    */
    public record FileSummary(String relativePath, long size, Instant lastModifiedTime,
            Set<java.nio.file.attribute.PosixFilePermission> permissions,
            String owner, String group, Long fileId, Long intnlFileId) {

        static FileSummary of(File file) {
            return new FileSummary(file.getRelativePath().toString(), file.getSize(),
                    file.getLastModifiedTime(), file.getPermissions(),
                    file.getOwner(), file.getGroup(), file.getFileId(), file.getIntnlFileId());
        }
    }

    /* 组件释意 :
        文件夹树的一个节点 —— 供呈现用的只读形状 .
    */
    /* 影射的数据 :
        相对路径 , 修改时刻 , 权限位 , 属主 , 属组 , 子节点 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 .
    */
    public record FolderNodeView(String relativePath, Instant lastModifiedTime,
            Set<java.nio.file.attribute.PosixFilePermission> permissions,
            String owner, String group, List<FolderNodeView> children) {

        static FolderNodeView of(FolderStructure node) {
            List<FolderNodeView> kids = new ArrayList<>();
            for (FolderStructure child : node.getChildren()) {
                kids.add(of(child));
            }
            kids.sort(Comparator.comparing(FolderNodeView::relativePath));
            return new FolderNodeView(node.getRelativePath() == null ? "" : node.getRelativePath().toString(),
                    node.getLastModifiedTime(), node.getPermissions(),
                    node.getOwner(), node.getGroup(), List.copyOf(kids));
        }
    }

    /* ------------------------------------------------------------------ */
    /* 查询五 : 这个仓库占了多少 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        统计一个仓库的**逻辑体量** : 版本数 , 文件总数 , 各版本文件大小之和 .
    */
    /* 接口释意 :
        输入 repoId ; 输出统计 .
    */
    /* 接口职责 :
        回答"我备份了多少东西" , 以及一个**必须说明清楚的限度** :
        这里的字节数是**逻辑量** ( 各版本各自那份大小相加 ) ,
        **它不是磁盘实占** ——
        实占要看 chunk 去重之后库里真正存了多少 ,
        那需要 chunk 侧的清单 , 本层与引擎都没有这个口子 .
        故同时给出 logicalBytes 与 largestVersionBytes , 让人能看出"多版本叠了多少" .
        **代价是 O(版本数) 次元信息装载** : 每个版本都要读一遍文件元信息 .
        这是诚实的代价 : 本层不缓存 , Mapper 也没有现成的汇总查询 .
        对版本极多的仓库 , 这个查询会慢 —— 那应当在 Mapper 侧加汇总时解决 ,
        而不是在这里偷偷缓存 .
    */
    /* 一致性 :
        竞写 : 无 ( 只读 ) .
        原子性 : **统计不是快照** : 逐个版本读取的过程中 ,
                 既可能漏掉刚建的版本 , 也可能把刚删的版本算进去 .
                 故这些数字是"查询期间所见的总和" , 不是某一刻的精确值 .
    */
    public RepoStats getRepoStats(Long repoId) {
        Objects.requireNonNull(repoId, "repoId");
        Repo repo = queryMapper.getRepo(repoId).orElseThrow(() -> new IllegalArgumentException(
                "没有这个仓库 : " + repoId));

        List<Long> ids = sortedVersionIdsDesc(repo);
        int versionCount = 0;
        int fileCount = 0;
        long logicalBytes = 0L;
        long largestVersionBytes = 0L;
        TreeMap<String, Integer> pathFrequency = new TreeMap<>();

        for (Long versionId : ids) {
            java.util.Optional<Version> loaded = queryMapper.getVersionMetaInfo(versionId);
            if (loaded.isEmpty()) {
                continue; /* 已被删 : 如实跳过 , 不计入 . */
            }
            Version version = loaded.get();
            requireMetaInfo(version, "统计仓库体量");
            versionCount++;
            long versionBytes = 0L;
            for (File file : version.getFiles()) {
                fileCount++;
                versionBytes += file.getSize();
                pathFrequency.merge(file.getRelativePath().toString(), 1, Integer::sum);
            }
            logicalBytes += versionBytes;
            largestVersionBytes = Math.max(largestVersionBytes, versionBytes);
        }

        /* 被多于一个版本备份过的路径数 : 说明"多版本叠了多少", 不必读 chunk . */
        long multiVersionPaths = pathFrequency.values().stream().filter(n -> n > 1).count();

        return new RepoStats(repoId, versionCount, fileCount, logicalBytes,
                largestVersionBytes, multiVersionPaths);
    }

    /* 组件释意 :
        一个仓库的**逻辑体量统计** .
        务必连同"它不是磁盘实占"一起读 —— 见 getRepoStats 的接口职责 .
    */
    /* 影射的数据 :
        版本数 , 文件总条数 , 逻辑总字节 , 最大单版字节数 , 被多版备份的路径数 .
    */
    /* 一致性 :
        竞写 : 无 ( 它是记录 ) .
        原子性 : 不涉及 ; 各数字来自逐版本读取 , 不是同一刻的精确值 .
    */
    public record RepoStats(Long repoId, int versionCount, int fileCount, long logicalBytes,
            long largestVersionBytes, long multiVersionPaths) {
    }

    /* ------------------------------------------------------------------ */
    /* 查询六 : 这两版差在哪 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        **用例八 : 比对两个版本的全部差别** —— 纯读 , 故归本层 .
    */
    /* 接口释意 :
        输入两个 versionId ( 前 / 后 ) ; 输出一份 VersionDiff .
    */
    /* 接口职责 :
        三步 , 与其它查询同构 —— 先验前置 , 再取快照 , 最后交给纯函数 :
            一 , `queryMapper.requireFromSameRepo(a, b)`
                 先拦跨仓库 : 跨仓库的内部身份不可比 , 比出来的结论是假的 ;
            二 , `queryMapper.getVersionVOForDiff(a)` / `(b)`
                 各取一份 CONTENT 档的**自足快照** , 取完即与 Version 实例脱钩 ;
            三 , `VersionDiffEngine.cmpDiff(voA, voB)`
                 纯函数比对 : 路径口径 + 身份口径 + 目录口径 + 空间账 .
        **本层不加自己的判断** : 什么叫"内容变了" , 什么叫"换了位置" ,
        全在 VersionDiffEngine ; 本层只保证"先验同仓 , 再取齐 , 后比对"这个次序 .
        原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用" .
        **它原先长在 CommandService 上 , 现已迁来** :
        对比不写库 、 不开事务 、 不取锁 ,
        把它放在"改"的那一层 , 会让那一层多出一个不写库的用例 ,
        也会让它为此依赖一个查询引擎 —— 两处都不自然 .
        原话 : "将 cmpVersionDiff 这个用例 让 queryLayer 去作" .
        **次序不可颠倒** :
        同仓校验必须在装载内容之前 —— 否则会先付两份全量快照的内存 ,
        再发现它们根本不该被放在一起 .
    */
    /* 一致性 :
        竞写 : 无 —— 本查询不写任何东西 , 故不与写入方互斥 .
        原子性 : **两次装载是两个独立快照** , 中间若有备份提交 ,
                 后一份会包含那次备份 , 前一份不会 ;
                 对比结论因此可能"多出"一个刚写下的变化 .
                 这是读侧固有的陈旧问题 , 不是错误 , 但应当告知使用者
                 ( VersionDiff 里带着两份快照的 generateTime ) .
    */
    public VersionDiff cmpVersionDiff(Long versionIdBefore, Long versionIdAfter)
            throws java.sql.SQLException {
        Objects.requireNonNull(versionIdBefore, "versionIdBefore");
        Objects.requireNonNull(versionIdAfter, "versionIdAfter");

        /* 一 , 先拦跨仓库 : 宁可在这里抛 , 也不要交出一份假的差异报告 . */
        queryMapper.requireFromSameRepo(versionIdBefore, versionIdAfter);

        /* 二 , 各取一份自足快照 . 顺序即"前 → 后" , 与呈现一致 . */
        VersionVO before = queryMapper.getVersionVOForDiff(versionIdBefore);
        VersionVO after = queryMapper.getVersionVOForDiff(versionIdAfter);

        /* 三 , 纯函数比对 : 不写库 , 不留实例 , 不取锁 . */
        return VersionDiffEngine.cmpDiff(before, after);
    }

    /* ------------------------------------------------------------------ */
    /* 共用 : 版本 id 的次序 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        把 repo 自带的版本 id 列表排成**从新到旧** .
    */
    /* 接口职责 :
        **versionId 是单调分配的序列** , 故降序即"新的在前" ,
        不必为了排序去读每个版本的 generateTime ——
        那会让"列一页"变成"读一整库" .
        若日后 id 分配改为非单调 , 这里要跟着改 ;
        但那时"按时间排"就该由 Mapper 的查询承担 , 而不是在本层重排 .
    */
    /* 职责实现 :
        校验引擎交回的版本**确实装到了元信息档** .
    */
    /* 接口职责 :
        **这个校验不能省** : 引擎若给出一个只装到身份档的实例 ,
        随后的 getFiles() 会在 Version 内部抛异常 ——
        那会把"引擎给错了东西"报成"这个版本坏了" ,
        调用方据此去查数据损坏 , 查到的却是别处的一个接线失误 .
        故本层先问档位 , 不达标就当场说明缺什么 :
        这是"让误用炸得响" , 而不是把错推给下一层 .
        原话 : 同 Version.requireScope 的思路 —— 显式装载 , 用错就炸 .
    */
    private static void requireMetaInfo(Version version, String action) {
        if (version.getLoadedScope() == null
                || version.getLoadedScope().ordinal() < Version.LoadScope.META_INFO.ordinal()) {
            throw new IllegalStateException(action + " 需要 META_INFO 档的版本 , 但引擎交回的是 "
                    + (version.getLoadedScope() == null ? "未知档" : version.getLoadedScope())
                    + " ( versionId=" + version.getVersionId() + " ) . "
                    + "QueryMapper.getVersionMetaInfo 的实现必须交回元信息档的实例 .");
        }
    }

    private static List<Long> sortedVersionIdsDesc(Repo repo) {
        List<Long> ids = new ArrayList<>(repo.getVersionIds());
        ids.sort(Comparator.reverseOrder());
        return ids;
    }

    private static long totalBytes(List<FileSummary> files) {
        long sum = 0L;
        for (FileSummary file : files) {
            sum += file.size();
        }
        return sum;
    }
}
