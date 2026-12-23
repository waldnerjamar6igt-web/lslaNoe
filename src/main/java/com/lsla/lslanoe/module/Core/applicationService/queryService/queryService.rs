// 组件释意 :
//    **纯查询请求的抽象编排层** , 与 CommandService 相对 :
//        CommandService 负责"改"那一路 : 装载 → 交给业务对象 → 落库 ;
//        QueryService 负责"看"那一路 : 向引擎要数据 → 整理成给人看的形状 → 返回 .
//    它服务于用户的查询请求 , 不持有任何业务数据 , 也不写任何一个字节 .
//
//    **它为什么值得单独成层** :
//    "用户问一句话"与"库里有哪些行"之间隔着三件事 :
//        一 , **该问哪个引擎 , 问几次** ;
//        二 , **怎么排** ( 排序 , 分页 , 汇总 ) ;
//        三 , **返回什么形状** ( 给人看的记录 , 而不是持久化对象 ) .
//    这三件事以前没有归属者 : 谁想显示点什么 , 谁就在 UI 里现写一遍 ,
//    于是同一个"列版本"在不同入口里能有三份不同的实现 .
//    收在这里 , 是为了让"软件向用户提供哪些查询"有一份唯一清单 .
//    原话 : "做一个 QueryService 作为 服务于用户 的 纯查询请求 抽象编排层 ,
//            利用 QueryMapper 实现 你认为 当前软件 应该 向 用户 提供的 基本 查询 请求" .
//
//    **它只认识 QueryMapper , 不认识 CommandMapper** :
//    查询的事实来源由引擎给出 , 本层不自己读库 ; 换引擎不改本层 .
//
// 影射的数据 :
//    无 . 它不缓存任何 Repo 或 Version 实例 :
//    每次查询即取即用 , 整理成记录后立即丢弃原实例 .
//    **它也不影射结果** : 返回的每条记录都是一次查询的产物 ,
//    下次再问会重新取 , 不保证与上次相同 ( 那正是"快照"的含义 ) .
//
// 拥有的状态 :
//    无 . 除引擎引用外 , 本层不在两次调用之间记住任何东西 .
//
// 职责和边界 :
//    1. **只编排不判定** : 它不知道"这个仓库该不该备份" ,
//       也不判断"这个版本能不能还原" —— 那些是业务对象的语义 .
//    2. **只读不写** : 没有落库 , 没有锁 , 没有事务 .
//       原话 : "本组件只读 , 故它面对的竞写只有'读到稍旧的数据'这一种" .
//    3. **不做终端输出** : 它返回记录 , 不打印 .
//       要把记录变成文字 , 用 QueryFormatter ; 要印到哪里 , 是更上层的事 .
//    4. **不构造 Repo 与 Version** : 一律向引擎索取 .
//    5. **不假装一致** : 一次查询里的多次读取之间数据可能已经变了 ,
//       故每条结果上都带着"这是某一刻的视图"的事实 , 不宣称实时 .
//
// 一致性 :
//    竞写 : **本层不解决任何竞写 , 因为它不写** .
//           它面对的唯一问题是陈旧读 : 查询过程中数据可能被改 .
//           本层的处置是**如实呈现** , 而不是加锁 :
//           要更"新"的结果 , 就再查一次 .
//    原子性 : **单次查询内的多次引擎调用不构成一个快照** .
//             例如列版本时先取 id 再逐个取身份 , 其间某个版本可能已被删 ;
//             本层的做法是**跳过已经取不到的那些** ,
//             并在结果里体现出来 ( 见 VersionSummary 的缺失处理 ) ——
//             不做补偿 , 也不重试 .
//
// 查询引擎 : 本层唯一的事实来源 .
//
// 职责实现 :
//        装配一个查询层 .
//
//
// 接口释意 :
//        输入查询引擎 .
//
//
// 接口职责 :
//        只记下引用 ; 不做任何 IO .
//
//
// 一致性 :
//        竞写 : 无 .
//        原子性 : 不涉及 .
//
//
// ------------------------------------------------------------------
//
// 查询一 : 我有哪些仓库
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        列出软件当前维护的全部仓库 , 每条给出"一眼能认出来"的几项 .
//
//
// 接口释意 :
//        无输入 ; 输出按 repoId 升序的仓库摘要 .
//
//
// 接口职责 :
//        回答"我有几个仓库 , 分别备份的是哪个路径 , 各有多少个版本" .
//        **它不加载任何版本内容** : 版本数取自 repo 自己那份 id 列表 .
//        这是本层最便宜的一个查询 , 也是用户最先要的那个 .
//
//
// 一致性 :
//        竞写 : 无 ( 只读 ) .
//        原子性 : 一次全量读 ; 结果是一个时刻的视图 .
//
//
// 组件释意 :
//        一个仓库的**摘要** —— 列表里的一行 .
//
//
// 影射的数据 :
//        repoId , 备份目标路径 , 目标形态 , 记录的路径状态 , 版本数 , 创建时刻 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 .
//
//
// ------------------------------------------------------------------
//
// 查询二 : 这个仓库是什么情况
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        给出一个仓库的详情 : 摘要 + 版本的时间跨度 + 自动备份设置 .
//
//
// 接口释意 :
//        输入 repoId ; 输出详情 ; 仓库不存在时抛出 IllegalArgumentException .
//
//
// 接口职责 :
//        回答"这个仓库最近一次备份是什么时候 , 多久自动备份一次" .
//        **时间跨度靠两端的身份档装载** : 只取最早与最晚两个版本 ,
//        不把中间版本的任何内容载进内存 —— 那正是显式装载档位的用处 .
//        自动备份设置取不到时如实返回空 , 不编造默认值 .
//
//
// 一致性 :
//        竞写 : 无 ( 只读 ) .
//        原子性 : 多次读取之间数据可能已变 ;
//                 例如时间跨度算完之后又备份了一次 , 该跨度就是旧的了 .
//                 本层不重试 , 也不加锁 —— 查询只需如实 .
//
//
// 只碰两端 : 版本 id 按分配次序递增 , 故尾是最早 , 头是最晚 .
//
// 组件释意 :
//        一个仓库的**详情** —— 摘要之外再加上"时间跨度"与"自动备份" .
//
//
// 影射的数据 :
//        摘要 , 版本数 , 最早 / 最晚备份时刻 , 自动备份间隔与下次时刻 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 ; 各字段来自不同时刻的读取 , 本就可能不齐 .
//
//
// ------------------------------------------------------------------
//
// 查询三 : 它有哪些历史版本 ( 分页 )
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        列出某个仓库名下的版本 , **按时间从新到旧** , 分页 .
//
//
// 接口释意 :
//        输入 repoId , 页号 ( 从 1 起 ) , 每页条数 ; 输出一页版本摘要 .
//
//
// 接口职责 :
//        回答"这个仓库的版本历史 , 最近的那一页" .
//        **只装身份档** : 每个版本只取 versionId / generateTime / targetPath ,
//        绝不为了列表去加载文件夹结构或文件 ——
//        一个仓库可能有一千个版本 , 列表没有理由把它们的内容全载进来 .
//        **分页在内存里做** : 先取全部 id ( 只是一串数字 ) , 再切一页 ,
//        页内才逐个装载身份 . 故代价与"页大小"成正比 , 与仓库总版本数无关 ——
//        除了那串 id 本身 .
//        **取不到的版本被跳过** : 取 id 与取身份之间可能有版本刚被删 ,
//        那不是错误 ; 但页内条数因此可能少于 size , 结果里如实体现 .
//
//
// 一致性 :
//        竞写 : 无 ( 只读 ) .
//        原子性 : 非快照 . 列表可能与"此刻真实的版本集合"不一致 :
//                 刚删的仍可能出现 id , 刚建的反而缺席 .
//
//
// 组件释意 :
//        一页查询结果 .
//
//
// 影射的数据 :
//        页号 , 每页条数 , 总条数 , 本页条目 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 ; items 可能因并发删除而少于 size .
//
//
// 总页数 ; 总条数为 0 时算 0 页 ( 而不是 1 页空页 ) .
//
// 组件释意 :
//        一个版本的**摘要** —— 版本列表里的一行 .
//
//
// 影射的数据 :
//        versionId , 所属 repoId , 备份时刻 , 该版本的备份目标根 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 .
//
//
// ------------------------------------------------------------------
//
// 查询四 : 这一版里到底有什么
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        给出一个版本的内容全貌 : 文件夹树 + 全部文件元信息 .
//
//
// 接口释意 :
//        输入 versionId ; 输出内容详情 ; 版本不存在时抛出 IllegalArgumentException .
//
//
// 接口职责 :
//        回答"这一版备份了哪些文件 , 各有多大" .
//        **装元信息档 , 不装 content 档** : 文件元信息足以回答"有什么、多大、何时、权限" ,
//        而每个文件的 chunk 顺序表才是内存大头 , 呈现列表不需要它 .
//        故 VersionDetail 里**没有 chunk 数** —— 那是 content 档才有的东西 ,
//        本查询刻意不取 , 以免"看一眼版本"就把它整个内容拖进内存 .
//        文件夹树与文件列表都按相对路径排序 , 使同一份数据每次呈现次序一致 .
//
//
// 一致性 :
//        竞写 : 无 ( 只读 ) .
//        原子性 : 元信息与文件夹结构来自同一次装载 , 故二者是一致的一份 ;
//                 但它与"此刻库里的版本"仍可能不同 ( 快照 ) .
//
//
// 组件释意 :
//        一个版本的**内容详情** .
//
//
// 影射的数据 :
//        摘要 , 文件夹树 ( 单文件型为 null ) , 文件元信息列表 , 本版逻辑总字节数 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 .
//
//
// 组件释意 :
//        一个文件的**元信息视图** .
//        注意它**不含 chunk 数** : 那要 content 档才拿得到 , 见 getVersion 的说明 .
//
//
// 影射的数据 :
//        相对路径 , 大小 , 修改时刻 , 权限位 , 属主 , 属组 , 文件 id , 内部身份 id .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 .
//
//
// 组件释意 :
//        文件夹树的一个节点 —— 供呈现用的只读形状 .
//
//
// 影射的数据 :
//        相对路径 , 修改时刻 , 权限位 , 属主 , 属组 , 子节点 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 .
//
//
// ------------------------------------------------------------------
//
// 查询五 : 这个仓库占了多少
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        统计一个仓库的**逻辑体量** : 版本数 , 文件总数 , 各版本文件大小之和 .
//
//
// 接口释意 :
//        输入 repoId ; 输出统计 .
//
//
// 接口职责 :
//        回答"我备份了多少东西" , 以及一个**必须说明清楚的限度** :
//        这里的字节数是**逻辑量** ( 各版本各自那份大小相加 ) ,
//        **它不是磁盘实占** ——
//        实占要看 chunk 去重之后库里真正存了多少 ,
//        那需要 chunk 侧的清单 , 本层与引擎都没有这个口子 .
//        故同时给出 logicalBytes 与 largestVersionBytes , 让人能看出"多版本叠了多少" .
//        **代价是 O(版本数) 次元信息装载** : 每个版本都要读一遍文件元信息 .
//        这是诚实的代价 : 本层不缓存 , Mapper 也没有现成的汇总查询 .
//        对版本极多的仓库 , 这个查询会慢 —— 那应当在 Mapper 侧加汇总时解决 ,
//        而不是在这里偷偷缓存 .
//
//
// 一致性 :
//        竞写 : 无 ( 只读 ) .
//        原子性 : **统计不是快照** : 逐个版本读取的过程中 ,
//                 既可能漏掉刚建的版本 , 也可能把刚删的版本算进去 .
//                 故这些数字是"查询期间所见的总和" , 不是某一刻的精确值 .
//
//
// 已被删 : 如实跳过 , 不计入 .
//
// 被多于一个版本备份过的路径数 : 说明"多版本叠了多少", 不必读 chunk .
//
// 组件释意 :
//        一个仓库的**逻辑体量统计** .
//        务必连同"它不是磁盘实占"一起读 —— 见 getRepoStats 的接口职责 .
//
//
// 影射的数据 :
//        版本数 , 文件总条数 , 逻辑总字节 , 最大单版字节数 , 被多版备份的路径数 .
//
//
// 一致性 :
//        竞写 : 无 ( 它是记录 ) .
//        原子性 : 不涉及 ; 各数字来自逐版本读取 , 不是同一刻的精确值 .
//
//
// ------------------------------------------------------------------
//
// 查询六 : 这两版差在哪
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        **用例八 : 比对两个版本的全部差别** —— 纯读 , 故归本层 .
//
//
// 接口释意 :
//        输入两个 versionId ( 前 / 后 ) ; 输出一份 VersionDiff .
//
//
// 接口职责 :
//        三步 , 与其它查询同构 —— 先验前置 , 再取快照 , 最后交给纯函数 :
//            一 , `queryMapper.requireFromSameRepo(a, b)`
//                 先拦跨仓库 : 跨仓库的内部身份不可比 , 比出来的结论是假的 ;
//            二 , `queryMapper.getVersionVOForDiff(a)` / `(b)`
//                 各取一份 CONTENT 档的**自足快照** , 取完即与 Version 实例脱钩 ;
//            三 , `VersionDiffEngine.cmpDiff(voA, voB)`
//                 纯函数比对 : 路径口径 + 身份口径 + 目录口径 + 空间账 .
//        **本层不加自己的判断** : 什么叫"内容变了" , 什么叫"换了位置" ,
//        全在 VersionDiffEngine ; 本层只保证"先验同仓 , 再取齐 , 后比对"这个次序 .
//        原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用" .
//        **它原先长在 CommandService 上 , 现已迁来** :
//        对比不写库 、 不开事务 、 不取锁 ,
//        把它放在"改"的那一层 , 会让那一层多出一个不写库的用例 ,
//        也会让它为此依赖一个查询引擎 —— 两处都不自然 .
//        原话 : "将 cmpVersionDiff 这个用例 让 queryLayer 去作" .
//        **次序不可颠倒** :
//        同仓校验必须在装载内容之前 —— 否则会先付两份全量快照的内存 ,
//        再发现它们根本不该被放在一起 .
//
//
// 一致性 :
//        竞写 : 无 —— 本查询不写任何东西 , 故不与写入方互斥 .
//        原子性 : **两次装载是两个独立快照** , 中间若有备份提交 ,
//                 后一份会包含那次备份 , 前一份不会 ;
//                 对比结论因此可能"多出"一个刚写下的变化 .
//                 这是读侧固有的陈旧问题 , 不是错误 , 但应当告知使用者
//                 ( VersionDiff 里带着两份快照的 generateTime ) .
//
//
// 一 , 先拦跨仓库 : 宁可在这里抛 , 也不要交出一份假的差异报告 .
//
// 二 , 各取一份自足快照 . 顺序即"前 → 后" , 与呈现一致 .
//
// 三 , 纯函数比对 : 不写库 , 不留实例 , 不取锁 .
//
// ------------------------------------------------------------------
//
// 共用 : 版本 id 的次序
//
// ------------------------------------------------------------------
//
// 职责实现 :
//        把 repo 自带的版本 id 列表排成**从新到旧** .
//
//
// 接口职责 :
//        **versionId 是单调分配的序列** , 故降序即"新的在前" ,
//        不必为了排序去读每个版本的 generateTime ——
//        那会让"列一页"变成"读一整库" .
//        若日后 id 分配改为非单调 , 这里要跟着改 ;
//        但那时"按时间排"就该由 Mapper 的查询承担 , 而不是在本层重排 .
//
//
// 职责实现 :
//        校验引擎交回的版本**确实装到了元信息档** .
//
//
// 接口职责 :
//        **这个校验不能省** : 引擎若给出一个只装到身份档的实例 ,
//        随后的 getFiles() 会在 Version 内部抛异常 ——
//        那会把"引擎给错了东西"报成"这个版本坏了" ,
//        调用方据此去查数据损坏 , 查到的却是别处的一个接线失误 .
//        故本层先问档位 , 不达标就当场说明缺什么 :
//        这是"让误用炸得响" , 而不是把错推给下一层 .
//        原话 : 同 Version.requireScope 的思路 —— 显式装载 , 用错就炸 .
//

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::error::error;
use crate::error::result;
use crate::module::Core::applicationService::queryService::fileVO;
use crate::module::Core::applicationService::queryService::folderNodeVO;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::mapper::queryMapper;
use crate::module::Core::domain::repository::others::metainfo::file;
use crate::module::Core::domain::repository::others::metainfo::folderStructure;
use crate::module::Core::domain::repository::repo::pathStatus;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::repo::repoType;
use crate::module::Core::domain::repository::version::version;
use crate::module::Core::domain::versionDiffEngine::others::versionDiff;
use crate::module::Core::domain::versionDiffEngine::versionDiffEngine;
use crate::module::Core::Infru::system::logging;
use crate::module::Core::Infru::system::posix::permissionSet;
use crate::module::Core::Infru::system::time::duration;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    **纯查询请求的抽象编排层**，与 CommandService 相对：
        CommandService 负责"改"那一路；
        QueryService 负责"看"那一路：向引擎要数据 → 整理成给人看的形状 → 返回。
    它只认识 QueryMapper，不认识 CommandMapper；本层只读不写。
*/
pub struct queryService<q: queryMapper> {
    /* 查询引擎：本层唯一的事实来源。 */
    queryMapper: q,
}

/* 一个仓库的**摘要** —— 列表里的一行。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct repoSummary {
    pub repoId: i64,
    pub targetPath: Option<PathBuf>,
    pub repoType: Option<String>,
    pub pathStatus: pathStatus,
    pub versionCount: i32,
    pub generateTime: instant,
}

impl repoSummary {
    pub fn of(repo: &repo) -> Self {
        Self {
            repoId: repo.getRepoId(),
            targetPath: repo.getTargetPath().map(|p| p.to_path_buf()),
            repoType: repo.getRepoType().map(|t: repoType| t.name().to_string()),
            pathStatus: repo.getPathStatus(),
            versionCount: repo.getVersionIds().len() as i32,
            generateTime: repo.getGenerateTime(),
        }
    }
}

/* 一个仓库的**详情** —— 摘要之外再加上"时间跨度"与"自动备份"。 */
#[derive(Debug, Clone)]
pub struct repoDetail {
    pub summary: repoSummary,
    pub versionCount: i32,
    pub earliestVersionTime: Option<instant>,
    pub latestVersionTime: Option<instant>,
    pub autoBackupInterval: Option<duration>,
    pub nextAutoBackupTime: Option<instant>,
}

/* 一页查询结果。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct page<t> {
    pub page: i32,
    pub size: i32,
    pub total: i32,
    pub items: Vec<t>,
}

impl<t> page<t> {
    pub fn new(page: i32, size: i32, total: i32, items: Vec<t>) -> Self {
        Self {
            page,
            size,
            total,
            items,
        }
    }

    /* 总页数；总条数为 0 时算 0 页（而不是 1 页空页）。 */
    pub fn totalPages(&self) -> i32 {
        (self.total + self.size - 1) / self.size
    }
}

/* 职责实现 :
    校验分页请求的形状：页号从 1 起，每页条数必须为正。
    输入校验归分页形状辅助函数，编排层只调用。
*/
pub fn validatePageParams(page: i32, size: i32) -> result<()> {
    if page < 1 {
        return Err(error::illegalArgumentOf(format!(
            "页号从 1 起 , 收到 : {page}"
        )));
    }
    if size < 1 {
        return Err(error::illegalArgumentOf(format!(
            "每页条数必须为正 , 收到 : {size}"
        )));
    }
    Ok(())
}

/* 一个版本的**摘要** —— 版本列表里的一行。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct versionSummary {
    pub versionId: i64,
    pub repoId: i64,
    pub generateTime: instant,
    pub targetPath: PathBuf,
}

impl versionSummary {
    pub fn of(version: &version) -> Self {
        Self {
            versionId: version.getVersionId(),
            repoId: version.getRepoId(),
            generateTime: version.getGenerateTime(),
            targetPath: version.getTargetPath().to_path_buf(),
        }
    }
}

/* 一个版本的**内容详情**。 */
#[derive(Debug, Clone)]
pub struct versionDetail {
    pub summary: versionSummary,
    pub folderTree: Option<folderNodeView>,
    pub files: Vec<fileSummary>,
    pub totalBytes: i64,
}

/* 一个文件的**元信息视图**。注意它**不含 chunk 数**。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct fileSummary {
    pub relativePath: String,
    pub size: i64,
    pub lastModifiedTime: instant,
    pub permissions: permissionSet,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub fileId: i64,
    pub intnlFileId: Option<i64>,
}

impl fileSummary {
    pub fn of(file: &file) -> Self {
        Self {
            relativePath: file.getRelativePath().to_string_lossy().into_owned(),
            size: file.getSize(),
            lastModifiedTime: file.getLastModifiedTime(),
            permissions: file.getPermissions().clone(),
            owner: file.getOwner().map(|s| s.to_string()),
            group: file.getGroup().map(|s| s.to_string()),
            fileId: file.getFileId(),
            intnlFileId: file.getIntnlFileId(),
        }
    }
}

/* 文件夹树的一个节点 —— 供呈现用的只读形状。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct folderNodeView {
    pub relativePath: String,
    pub lastModifiedTime: instant,
    pub permissions: permissionSet,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub children: Vec<folderNodeView>,
}

impl folderNodeView {
    pub fn of(node: &folderStructure) -> Self {
        let mut kids: Vec<folderNodeView> =
            node.getChildren().iter().map(folderNodeView::of).collect();
        kids.sort_by(|a, b| a.relativePath.cmp(&b.relativePath));
        Self {
            relativePath: node.getRelativePath().to_string_lossy().into_owned(),
            lastModifiedTime: node.getLastModifiedTime(),
            permissions: node.getPermissions().clone(),
            owner: node.getOwner().map(|s| s.to_string()),
            group: node.getGroup().map(|s| s.to_string()),
            children: kids,
        }
    }
}

/* 一个仓库的**逻辑体量统计**。务必连同"它不是磁盘实占"一起读。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct repoStats {
    pub repoId: i64,
    pub versionCount: i32,
    pub fileCount: i32,
    pub logicalBytes: i64,
    pub largestVersionBytes: i64,
    pub multiVersionPaths: i64,
}

impl<q: queryMapper> queryService<q> {
    /* 职责实现 :
        装配一个查询层。只记下引用；不做任何 IO。
    */
    pub fn new(queryMapper: q) -> Self {
        logging::initialize();
        Self { queryMapper }
    }

    /* ------------------------------------------------------------------ */
    /* 查询一：我有哪些仓库 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        列出软件当前维护的全部仓库，每条给出"一眼能认出来"的几项。
        按 repoId 升序；不加载任何版本内容。
    */
    pub fn listRepos(&self) -> result<Vec<repoSummary>> {
        logging::withUseCase("listRepos", "", || {
            let mut out: Vec<repoSummary> = Vec::new();
            for repo in
                logging::withFlow("queryMapper.listRepos", "", || self.queryMapper.listRepos())?
            {
                out.push(repoSummary::of(&repo));
            }
            out.sort_by_key(|r| r.repoId);
            Ok(out)
        })
    }

    /* ------------------------------------------------------------------ */
    /* 查询二：这个仓库是什么情况 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        给出一个仓库的详情：摘要 + 版本的时间跨度 + 自动备份设置。
        时间跨度靠两端的身份档装载：只取最早与最晚两个版本。
    */
    pub fn getRepo(&self, repoId: i64) -> result<repoDetail> {
        logging::withUseCase("getRepo", &format!("repoId={repoId}"), || {
            let repo =
                logging::withFlow("queryMapper.getRepo", &format!("repoId={repoId}"), || {
                    self.queryMapper.getRepo(repoId)
                })?
                .ok_or_else(|| {
                    error::illegalArgumentOf(format!(
                        "没有这个仓库 : {repoId} ( 查询的是某一刻的视图 , 它可能刚被删除 )"
                    ))
                })?;
            let versionIds = Self::sortedVersionIdsDesc(&repo);
            /* 只碰两端：版本 id 按分配次序递增，故尾是最早，头是最晚。 */
            let earliest = match versionIds.last().copied() {
                Some(versionId) => logging::withFlow(
                    "queryMapper.getVersionIdentity",
                    &format!("versionId={versionId}"),
                    || self.queryMapper.getVersionIdentity(versionId),
                )?
                .map(|ver| ver.getGenerateTime()),
                None => None,
            };
            let latest = match versionIds.first().copied() {
                Some(versionId) => logging::withFlow(
                    "queryMapper.getVersionIdentity",
                    &format!("versionId={versionId}"),
                    || self.queryMapper.getVersionIdentity(versionId),
                )?
                .map(|ver| ver.getGenerateTime()),
                None => None,
            };
            let auto = self.queryMapper.getAutoBackup(repoId)?;
            Ok(repoDetail {
                summary: repoSummary::of(&repo),
                versionCount: versionIds.len() as i32,
                earliestVersionTime: earliest,
                latestVersionTime: latest,
                autoBackupInterval: auto.map(|a| a.interval),
                nextAutoBackupTime: auto.map(|a| a.nextBackupTime),
            })
        })
    }

    /* ------------------------------------------------------------------ */
    /* 查询三：它有哪些历史版本（分页） */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        列出某个仓库名下的版本，**按时间从新到旧**，分页。
        只装身份档；分页在内存里做；取不到的版本被跳过。
    */
    pub fn listVersions(&self, repoId: i64, page: i32, size: i32) -> result<page<versionSummary>> {
        logging::withUseCase(
            "listVersions",
            &format!("repoId={repoId}, page={page}, size={size}"),
            || {
                validatePageParams(page, size)?;
                let repo =
                    logging::withFlow("queryMapper.getRepo", &format!("repoId={repoId}"), || {
                        self.queryMapper.getRepo(repoId)
                    })?
                    .ok_or_else(|| error::illegalArgumentOf(format!("没有这个仓库 : {repoId}")))?;
                let ids = Self::sortedVersionIdsDesc(&repo);
                let from = ((page - 1) as usize)
                    .saturating_mul(size as usize)
                    .min(ids.len());
                let to = (from + size as usize).min(ids.len());
                let items = logging::withFlow(
                    "loadVersionPage",
                    &format!("repoId={repoId}, page={page}, size={size}"),
                    || -> result<Vec<versionSummary>> {
                        let mut items: Vec<versionSummary> = Vec::with_capacity(to - from);
                        for versionId in &ids[from..to] {
                            let loaded = self.queryMapper.getVersionIdentity(*versionId)?;
                            items.extend(loaded.map(|v| versionSummary::of(&v)));
                        }
                        Ok(items)
                    },
                )?;
                Ok(page::new(page, size, ids.len() as i32, items))
            },
        )
    }

    /* ------------------------------------------------------------------ */
    /* 查询四：这一版里到底有什么 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        给出一个版本的内容全貌：文件夹树 + 全部文件元信息。
        装元信息档，不装 content 档。
    */
    pub fn getVersion(&self, versionId: i64) -> result<versionDetail> {
        logging::withUseCase("getVersion", &format!("versionId={versionId}"), || {
            let version = logging::withFlow(
                "queryMapper.getVersionMetaInfo",
                &format!("versionId={versionId}"),
                || self.queryMapper.getVersionMetaInfo(versionId),
            )?
            .ok_or_else(|| {
                error::illegalArgumentOf(format!(
                    "没有这个版本 : {versionId} ( 查询的是某一刻的视图 , 它可能刚被删除 )"
                ))
            })?;
            version.requireMetaInfo("呈现一个版本的内容")?;

            let mut files: Vec<fileSummary> =
                version.getFiles()?.iter().map(fileSummary::of).collect();
            files.sort_by(|a, b| a.relativePath.cmp(&b.relativePath));

            let tree = version.getFolderStructure()?.map(folderNodeView::of);
            let totalBytes = Self::totalBytes(&files);
            Ok(versionDetail {
                summary: versionSummary::of(&version),
                folderTree: tree,
                files,
                totalBytes,
            })
        })
    }

    /* ------------------------------------------------------------------ */
    /* 查询五：这个仓库占了多少 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        统计一个仓库的**逻辑体量**：版本数，文件总数，各版本文件大小之和。
        这里的字节数是**逻辑量**，不是磁盘实占。
    */
    pub fn getRepoStats(&self, repoId: i64) -> result<repoStats> {
        logging::withUseCase("getRepoStats", &format!("repoId={repoId}"), || {
            let repo =
                logging::withFlow("queryMapper.getRepo", &format!("repoId={repoId}"), || {
                    self.queryMapper.getRepo(repoId)
                })?
                .ok_or_else(|| error::illegalArgumentOf(format!("没有这个仓库 : {repoId}")))?;
            let ids = Self::sortedVersionIdsDesc(&repo);
            let mut versionCount: i32 = 0;
            let mut fileCount: i32 = 0;
            let mut logicalBytes: i64 = 0;
            let mut largestVersionBytes: i64 = 0;
            let mut pathFrequency: BTreeMap<String, i32> = BTreeMap::new();

            for versionId in ids {
                let loaded = self.queryMapper.getVersionMetaInfo(versionId)?;
                let Some(version) = loaded else {
                    continue; /* 已被删：如实跳过，不计入。 */
                };
                version.requireMetaInfo("统计仓库体量")?;
                versionCount += 1;
                let mut versionBytes: i64 = 0;
                for file in version.getFiles()? {
                    fileCount += 1;
                    versionBytes += file.getSize();
                    let key = file.getRelativePath().to_string_lossy().into_owned();
                    *pathFrequency.entry(key).or_insert(0) += 1;
                }
                logicalBytes += versionBytes;
                largestVersionBytes = largestVersionBytes.max(versionBytes);
            }

            /* 被多于一个版本备份过的路径数。 */
            let multiVersionPaths = pathFrequency.values().filter(|&&n| n > 1).count() as i64;

            Ok(repoStats {
                repoId,
                versionCount,
                fileCount,
                logicalBytes,
                largestVersionBytes,
                multiVersionPaths,
            })
        })
    }

    /* ------------------------------------------------------------------ */
    /* 查询六：这两版差在哪 */
    /* ------------------------------------------------------------------ */

    /* 职责实现 :
        **用例八：比对两个版本的全部差别** —— 纯读，故归本层。
        次序不可颠倒：先验同仓，再各取快照（前 → 后），最后交给纯函数比对。
    */
    pub fn cmpVersionDiff(&self, versionIdBefore: i64, versionIdAfter: i64) -> result<versionDiff> {
        logging::withUseCase(
            "cmpVersionDiff",
            &format!("versionIdBefore={versionIdBefore}, versionIdAfter={versionIdAfter}"),
            || {
                /* 一，先拦跨仓库：宁可在这里抛，也不要交出一份假的差异报告。 */
                logging::withFlow(
                    "queryMapper.requireFromSameRepo",
                    &format!("versionIdBefore={versionIdBefore}, versionIdAfter={versionIdAfter}"),
                    || {
                        self.queryMapper
                            .requireFromSameRepo(versionIdBefore, versionIdAfter)
                    },
                )?;

                /* 二，各取一份自足快照。顺序即"前 → 后"，与呈现一致。 */
                let before = logging::withFlow(
                    "queryMapper.getVersionVoForDiff",
                    &format!("versionId={versionIdBefore}"),
                    || self.queryMapper.getVersionVoForDiff(versionIdBefore),
                )?;
                let after = logging::withFlow(
                    "queryMapper.getVersionVoForDiff",
                    &format!("versionId={versionIdAfter}"),
                    || self.queryMapper.getVersionVoForDiff(versionIdAfter),
                )?;

                /* 三，纯函数比对：不写库，不留实例，不取锁。 */
                logging::withFlow("versionDiffEngine.cmpDiff", "", || {
                    versionDiffEngine::cmpDiff(&before, &after)
                })
            },
        )
    }

    /* ------------------------------------------------------------------ */
    /* 共用：版本 id 的次序 */
    /* ------------------------------------------------------------------ */

    fn sortedVersionIdsDesc(repo: &repo) -> Vec<i64> {
        let mut ids: Vec<i64> = repo.getVersionIds().to_vec();
        ids.sort_by(|a, b| b.cmp(a));
        ids
    }

    fn totalBytes(files: &[fileSummary]) -> i64 {
        files.iter().map(|f| f.size).sum()
    }
}

/* 保留对 FileVO/FolderNodeVO/VersionVO 的引用（这些类型属于读侧 VO 家族，由本包导出）。 */
#[allow(dead_code)]
fn voFamilyMarker(a: Option<&fileVO>, b: Option<&folderNodeVO>, c: Option<&versionVO>) {}
