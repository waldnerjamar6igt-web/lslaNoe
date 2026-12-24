// 组件释意 :
//    **读侧的持久化端口** .
//    改名与归位 : 原 QueryEngine / QueryService.QueryEngine →
//    QueryMapper / repository.QueryMapper .
//    它不再是一个"引擎" , 而是与 CommandMapper 对称的那一半 :
//    **一个回答"怎么写" , 一个回答"读什么"** .
//    原来的中间层 ( QueryEngine 端口 + RepoQueryEngine 实现 ) 已取消 ——
//    那两层做的事情 , 就是本接口本身 .
//    原话 : "queryEngine 不必进行保留 , 直接将其职责交给 queryMapper即可" ;
//           "当前的mapper 既便利了 command 用例 也便利了 query用例 ,
//            将 mapper 中 服务于 queryLayer 的部分拆分到 queryMapper" .
//    它只回答"库里现在有什么" , 一个字节也不写 , 一份缓存也不留 .
//    与 CommandMapper 的区别不在于能力 , 而在于**站位** :
//        CommandMapper 面向"让数据变化" , 它有权写 ;
//        本端口面向"看清数据现在是什么" , **它没有任何写方法** .
//    于是查询侧即便拿到了最宽的权限 , 也写不坏任何东西 ——
//    这是把一份"什么都能做"的 Mapper 拆成两半的直接收益 .
//    **两者可以是同一个实现** ( 同一个库 、 同一条连接 ) ,
//    但被拆成两个类型之后 , 依赖方向就各自独立了 :
//    命令侧与服务侧互不需要对方的端口 .
//
// 影射的数据 :
//    无 . 它不持有任何业务数据 , 每次调用即取即用 .
//
// 拥有的状态 :
//    无 .
//
// 职责和边界 :
//    1. **列出全部 repo** : 供"我有哪些仓库"这一类问题 .
//    2. **按 id 取一个 repo** : 供"这个仓库是什么" .
//    3. **列出一个 repo 名下的版本 id** : 供"它有哪些历史版本" .
//    4. **按 id 取一个版本的两种档位** : 身份与元信息 .
//       两档分开 , 与 Mapper 的显式装载同一条思路 :
//       列清单只需身份 , 呈现内容才需元信息 .
//    5. **取一份可比对的版本快照** , 以及**判定两版同仓** :
//       供"这两版差在哪" —— 对比是纯读 , 故它归本端口 , 而不归写侧 .
//       快照是**自足的只读模型** ( VersionVO ) :
//       装载完即与 Version 实例脱钩 , 比对只依赖它 , 不再回头读库 .
//       它之所以不直接交 Version : 对比要的是"路径 + 身份 + 目录 + 空间账" ,
//       那几样是呈现口径 , 与持久化口径不是一回事 .
//    边界 :
//    1. **只读** : 没有任何写方法 , 也不该有 .
//       原话 : "本组件 只读 , 故它面对的竞写只有'读到稍旧的数据'这一种" .
//    2. **不构造 Repo 与 Version** : 只向 Mapper 索取 .
//    3. **不做呈现** : 它给的是数据 , 不是字符串 .
//       把数据排成给人看的形状 , 是 QueryService 的事 ;
//       把字符串印到终端 , 是更上层的事 .
//    4. **不做聚合** : 它不统计 , 不排序 , 不分页 ——
//       那些是 QueryService 的编排 .
//
// 一致性 :
//    竞写 : **只有"读到稍旧的数据"这一种** , 且它对查询而言是可以接受的 .
//           读到的是某一刻的快照 : 某个版本可能刚被删 , 某个 repo 可能刚被建 ,
//           查询仍可能列出它或看不到它 .
//           这类陈旧读不构成错误 , 只需在呈现时说明 .
//    原子性 : **单次调用是原子的 ; 多次调用之间不是** .
//             故"列 repo → 再取它的版本"这两步之间 , 数据可能已经变了 ;
//             本端口不提供跨调用的快照 , QueryService 也不假装有 .
//
// 职责 : 列出库里全部 repo .
//       输入 : 无 .
//       输出 : 全部 repo 的投影 , 顺序由实现决定 ( 本层不假定 ) .
//       一致性 : 单次查询原子 ; 读到的可能已被别人改过 .
//
// 职责 : 按 id 取一个 repo .
//       输入 : repoId .
//       输出 : 该 repo ; 不存在时为空 .
//       一致性 : 单次查询原子 .
//
// 职责 : 列出一个 repo 名下的版本 id .
//       输入 : repoId .
//       输出 : 版本 id 列表 , 顺序由实现决定 ; 仓库不存在时为空表 .
//       一致性 : 单次查询原子 ; 与随后的装载不是 .
//
// 职责 : 按 id 取一个版本的**身份档** ( 装得最少 ) .
//       输入 : versionId .
//       输出 : 只带身份与目标路径的版本 ; 不存在时为空 .
//       一致性 : 单次查询原子 .
//
// 职责 : 按 id 取一个版本的**元信息档** ( 含文件夹结构与文件元信息 , 不含 chunk 顺序表 ) .
//       输入 : versionId .
//       输出 : 带元信息的版本 ; 不存在时为空 .
//       一致性 : 单次查询原子 .
//
// 职责 : 判定两个版本是否属于同一个 repo .
//       输入 : 两个 versionId .
//       输出 : 无 ; 不同仓即抛出 IllegalArgumentException .
//       一致性 : 两次身份读取不在一个事务里 ;
//                 期间若某个版本被删 , 读取会抛异常 —— 那是正确结果 ,
//                 因为"两版都在"这个前提已经不成立 .
//
// 职责 : 取一份**自足的**版本快照 , 供对比使用 .
//       输入 : versionId .
//       输出 : 该版本的全貌 ( 结构 + 每个文件的身份与 chunk 顺序表 ) .
//       一致性 : 单次读取原子 ; 与另一次读取不构成快照 .
//
// 职责 : 查一个版本所属的 repoId , 供 CommandService 在取锁前确定锁键 .
//       输入 : versionId .
//       输出 : 该版本所属 repoId ; 不存在时失败 .
//       边界 : 纯只读查询 , 不取锁也不还锁 .
//       一致性 : 单次查询原子 .

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::error::{error, result};
use crate::module::Core::applicationService::queryService::chunkUsageVO;
use crate::module::Core::applicationService::queryService::versionVO;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::version::version;
/* 组件释意 :
    **读侧的持久化端口**。
    它只回答"库里现在有什么"，一个字节也不写，一份缓存也不留。
    它没有任何写方法，故查询侧即便拿到了最宽的权限，也写不坏任何东西。

    一致性：只有"读到稍旧的数据"这一种；单次调用原子，多次调用之间不是。
*/
pub trait queryMapper {
    /* 职责 : 列出库里全部 repo。 */
    fn listRepos(&self) -> result<Vec<repo>>;

    /* 职责 : 按 id 取一个 repo；不存在时为空。 */
    fn getRepo(&self, repoId: i64) -> result<Option<repo>>;

    /* 职责 : 列出一个 repo 名下的版本 id；仓库不存在时为空表。 */
    fn listVersionIds(&self, repoId: i64) -> result<Vec<i64>>;

    /* 职责 : 按 id 取一个版本的**身份档**（装得最少）；不存在时为空。 */
    fn getVersionIdentity(&self, versionId: i64) -> result<Option<version>>;

    /* 职责 : 按 id 取一个版本的**元信息档**（含文件夹结构与文件元信息，不含 chunk 顺序表）。 */
    fn getVersionMetaInfo(&self, versionId: i64) -> result<Option<version>>;

    /* 职责 : 判定两个版本是否属于同一个 repo；不同仓即抛出 IllegalArgumentException。 */
    fn requireFromSameRepo(&self, versionId1: i64, versionId2: i64) -> result<()>;

    /* 职责 : 取一份**自足的**版本快照，供对比使用。 */
    fn getVersionVoForDiff(&self, versionId: i64) -> result<versionVO>;

    /* 职责 : 查一个版本所属的 repoId，供 CommandService 在取锁前确定锁键。
    不存在时失败；纯只读查询，不参与取锁或还锁。 */
    fn getRepoIdForVersion(&self, versionId: i64) -> result<i64>;

    /* 职责 : 列出某仓库（versionId 为 Some 时仅该版本）在 file_chunks 中实际引用的去重 chunk 哈希。 */
    fn listReferencedChunkHashes(
        &self,
        repoId: i64,
        versionId: Option<i64>,
    ) -> result<HashSet<String>> {
        let _ = (repoId, versionId);
        Err(error::unsupportedOf(
            "queryMapper 未实现 listReferencedChunkHashes",
        ))
    }

    /* 职责 : 列出某仓库在 version_chunk_refs（清理账本）中登记的去重 chunk 哈希。 */
    fn listLedgerChunkHashes(&self, repoId: i64) -> result<HashSet<String>> {
        let _ = repoId;
        Err(error::unsupportedOf(
            "queryMapper 未实现 listLedgerChunkHashes",
        ))
    }

    /* 职责 : 列出指定 chunk 哈希在该仓库内被文件引用的位置记录，供报告受影响文件。 */
    fn listChunkUsages(&self, repoId: i64, chunkHashes: &[String]) -> result<Vec<chunkUsageVO>> {
        let _ = (repoId, chunkHashes);
        Err(error::unsupportedOf("queryMapper 未实现 listChunkUsages"))
    }

    /* 职责 : 统计指定版本在 file_chunks 中引用的去重 chunk 数，按 versionId 返回。 */
    fn countReferencedChunksByVersion(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<i64, i64>> {
        let _ = (repoId, versionIds);
        Err(error::unsupportedOf(
            "queryMapper 未实现 countReferencedChunksByVersion",
        ))
    }

    /* 职责 : 统计指定版本内每个文件 (versionId, relativePath) 引用的去重 chunk 数。 */
    fn countReferencedChunksByFile(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<(i64, PathBuf), i64>> {
        let _ = (repoId, versionIds);
        Err(error::unsupportedOf(
            "queryMapper 未实现 countReferencedChunksByFile",
        ))
    }
}

/* 为 &T 转发实现 QueryMapper，使调用方可以借用同一个读端口。 */
impl<t: queryMapper + ?Sized> queryMapper for &t {
    fn listRepos(&self) -> result<Vec<repo>> {
        (**self).listRepos()
    }
    fn getRepo(&self, repoId: i64) -> result<Option<repo>> {
        (**self).getRepo(repoId)
    }
    fn listVersionIds(&self, repoId: i64) -> result<Vec<i64>> {
        (**self).listVersionIds(repoId)
    }
    fn getVersionIdentity(&self, versionId: i64) -> result<Option<version>> {
        (**self).getVersionIdentity(versionId)
    }
    fn getVersionMetaInfo(&self, versionId: i64) -> result<Option<version>> {
        (**self).getVersionMetaInfo(versionId)
    }
    fn requireFromSameRepo(&self, versionId1: i64, versionId2: i64) -> result<()> {
        (**self).requireFromSameRepo(versionId1, versionId2)
    }
    fn getVersionVoForDiff(&self, versionId: i64) -> result<versionVO> {
        (**self).getVersionVoForDiff(versionId)
    }
    fn getRepoIdForVersion(&self, versionId: i64) -> result<i64> {
        (**self).getRepoIdForVersion(versionId)
    }
    fn listReferencedChunkHashes(
        &self,
        repoId: i64,
        versionId: Option<i64>,
    ) -> result<HashSet<String>> {
        (**self).listReferencedChunkHashes(repoId, versionId)
    }
    fn listLedgerChunkHashes(&self, repoId: i64) -> result<HashSet<String>> {
        (**self).listLedgerChunkHashes(repoId)
    }
    fn listChunkUsages(&self, repoId: i64, chunkHashes: &[String]) -> result<Vec<chunkUsageVO>> {
        (**self).listChunkUsages(repoId, chunkHashes)
    }
    fn countReferencedChunksByVersion(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<i64, i64>> {
        (**self).countReferencedChunksByVersion(repoId, versionIds)
    }
    fn countReferencedChunksByFile(
        &self,
        repoId: i64,
        versionIds: &[i64],
    ) -> result<HashMap<(i64, PathBuf), i64>> {
        (**self).countReferencedChunksByFile(repoId, versionIds)
    }
}
