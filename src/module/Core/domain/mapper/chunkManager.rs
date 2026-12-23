// 组件释意：
//     chunk 存储（SQLite）与输出端口（ChunkManager）。
//     独占负责 SQLite 中 chunk 内容的增、删、改、查及相关输出操作：
//       - writeChunk / readChunk：单块写入（幂等、并发安全）与读取；
//       - insertChunk：把 temp/<versionId> 临时目录中的新 chunk 写入 SQLite；
//       - saveForCleanHeadLessChunk：按 Repo.chunksWaitingDlt 删除指定 chunk 内容；
//       - removeRepoChunks：删除某 repo 的全部 chunk 内容；
//       - listHashesFor / bytesOfRepo：输出某 repo 当前 chunk 哈希清单与字节内容。
//
//  职责边界：
//    本端口只负责 chunk 内容本身及其 CRUD/输出；
//    表1（chunkHash-versionId）与表2（chunkHash-intnlFileId）的登记、查询与清除归 Mapper；
//    “哪些历史 chunk 待删除”的集合差判定归 Repo.cleanHeadlessChunk；
//    本组件不持有业务数据，不自行开启/提交/回滚事务，也不决定备份/还原业务规则；
//    其所有 SQLite 操作由 CommandService 编排并加入同一个事务。
//
//  并发、幂等与存储：
//    实现类型必须 Send + Sync；writeChunk 幂等且并发调用安全。
//    备份阶段由 Version/File 将新 chunk 暂存到 temp/<versionId>，
//    再由 insertChunk 写入 SQLite，编排方随后清理临时目录；
//    临时目录中的暂存文件目前不纳入 SQLite 事务。

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::error::result;
use crate::module::Core::domain::repository::repo::repo;

/* chunk 存储（SQLite）与输出端口。
要求实现类型 Send + Sync；writeChunk 幂等且并发调用安全。
本端口独占 chunk 内容增删改查与输出并参与 CommandService 开启的事务；
表1/表2 归 Mapper，无头判定归 Repo。 */
pub trait chunkManager: Send + Sync {
    /* 职责 : 把一个 chunk 写入存储。
    幂等；写入原子；**并发调用安全**。 */
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()>;

    /* 职责 : 依哈希读取 chunk 字节。
    不存在时返回错误。 */
    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>>;

    /* 职责 : 将临时目录中待写入的 chunk 新增写入 SQLite 存储。 */
    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()>;

    /* 职责 : 按 Repo.chunksWaitingDlt 在同一事务中删除 SQLite 里对应的 chunk 内容。 */
    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()>;

    /* 职责 : 在同一事务中删除某 repo 的全部 chunk 内容（removeRepo 用例）。 */
    fn removeRepoChunks(&self, repoId: i64) -> result<()>;

    /* 职责 : 查询输出某 repo 当前全部 chunkHash 清单。 */
    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>>;

    /* 职责 : 查询输出某 repo 当前全部 chunk 字节（chunkHash -> content）。 */
    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>>;
}

/* Arc<T> 与 &T 的转发实现：使调用方可以共享同一份 ( 并发安全的 ) 端口。 */
impl<t: chunkManager + ?Sized> chunkManager for Arc<t> {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        (**self).writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        (**self).readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        (**self).insertChunk(repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        (**self).saveForCleanHeadLessChunk(repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        (**self).removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        (**self).listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        (**self).bytesOfRepo(repoId)
    }
}

impl<t: chunkManager + ?Sized> chunkManager for &t {
    fn writeChunk(&self, repoId: i64, chunkHash: &str, content: &[u8]) -> result<()> {
        (**self).writeChunk(repoId, chunkHash, content)
    }

    fn readChunk(&self, repoId: i64, chunkHash: &str) -> result<Vec<u8>> {
        (**self).readChunk(repoId, chunkHash)
    }

    fn insertChunk(&self, repoId: i64, tempChunkFolderPath: &Path) -> result<()> {
        (**self).insertChunk(repoId, tempChunkFolderPath)
    }

    fn saveForCleanHeadLessChunk(&self, repo: &repo) -> result<()> {
        (**self).saveForCleanHeadLessChunk(repo)
    }

    fn removeRepoChunks(&self, repoId: i64) -> result<()> {
        (**self).removeRepoChunks(repoId)
    }

    fn listHashesFor(&self, repoId: i64) -> result<HashSet<String>> {
        (**self).listHashesFor(repoId)
    }

    fn bytesOfRepo(&self, repoId: i64) -> result<HashMap<String, Vec<u8>>> {
        (**self).bytesOfRepo(repoId)
    }
}
