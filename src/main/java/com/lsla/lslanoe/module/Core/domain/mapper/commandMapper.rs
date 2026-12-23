// 写侧持久化端口（commandMapper）。
// 只操作数据库中的元信息与引用关系：
//   repo 行、version 行、文件/文件夹元信息、表1（chunkHash-versionId）、
//   表2（chunkHash-intnlFileId）、pathStatus 与自动备份设置，以及事务边界。
//
// 职责边界：
//   - 不直接读写或删除 chunk 内容（chunk 存储于 SQLite，由 ChunkManager 操作并加入同一事务），
//     也不持有 chunkManager；chunk 内容的增删改查与输出统一由 ChunkManager 负责。
//   - 是 Repo 与 Version 的唯一装配入口（二者构造器包级私有），
//     但业务对象不持有 Mapper。
//   - 只提供单步读写与事务边界，不替业务对象编排或做业务判断。
//   - chunk 清理分工：removeVersion 删除版本时返回所属 repoId；CommandService
//     在同一事务中调用 getRepoForCleanChunk 从表1、表2 去重装载
//     chunkHashsOfRepo / chunkHashOfRepoHistory，经 Repo.cleanHeadlessChunk 算出
//     chunksWaitingDlt；saveForCleanHeadLessChunk 仅清除表2命中行，
//     chunk 内容由 ChunkManager.saveForCleanHeadLessChunk 在同一事务中删除。
//   - removeRepo 只删除库内数据与引用；chunk 内容由 CommandService 编排
//     ChunkManager.removeRepoChunks 在同一事务中删除。
//   - 事务由 CommandService 显式调用 beginTransaction / commitTransaction /
//     rollbackTransaction 编排；Mapper 与 ChunkManager 共享同一事务。

use crate::error::result;
use crate::module::Core::domain::repository::repo::repo;
use crate::module::Core::domain::repository::version::version;

/* 组件释意 :
    **写侧的持久化端口**。
    让数据变化的那些动作，外加事务边界。
    Repo 与 Version 的构造器包级私有，故外部只能向本端口要实例。

    它不持有业务对象；不替业务对象编排；也不决定数据该不该存在。
*/
pub trait commandMapper {
    /* 职责实现 :
    创建一个 repo：分配 repoId 与其创建时刻，并交出未初始化的 Repo 实例。
    不落行；调用方须依次完成 repo.init(targetPath) 与 save(repo)，并在同一事务内。 */
    fn generateRepo(&mut self) -> result<repo>;

    /* 职责实现 :
    装载一个 repo，并同时装载清理无头 chunk 所需的两份 chunkHash 集合：
    当前引用集合 chunkHashsOfRepo（表1 忽略 versionId 去重）与
    历史身份集合 chunkHashOfRepoHistory（表2 忽略 intnlFileId 去重）；
    待删除集合 chunksWaitingDlt 初始为空。 */
    fn getRepoForCleanChunk(&mut self, repoId: i64) -> result<repo>;

    /* 职责实现 :
    写回一个 repo：把它的当前内存状态落库（只写，不删）。 */
    fn save(&mut self, repo: &repo) -> result<()>;

    /* 职责实现 :
    创建一个 version：分配 versionId，写入所属 repo 的备份目标路径，
    并声明式装载（1）所属 repo 当前全部 chunkHash 关联（忽略 versionId 去重）与
    （2）仓库级历史身份识别表；version 自身不持有 versionChunkHash 字段。 */
    fn generateVersion(&mut self, repoId: i64) -> result<version>;

    /* 职责实现 :
     **显式载入之三：载全部，供还原使用**（CONTENT 档）。 */
    fn getVersionForRestore(&mut self, versionId: i64) -> result<version>;

    /* 职责实现 :
    **终结一次生成的版本**：把备份产生的元信息写入数据库；
    遍历全部 File 的 chunkHashList 提取并去重写入表1（chunkHash-versionId），
    同时新写表2（chunkHash-intnlFileId）。 */
    fn finishGenerateVersion(&mut self, version: &version) -> result<()>;

    /* 职责实现 :
    **删掉一个版本的全部数据**（version 行、表1 中属于它的行、file 记录、folderStructure 记录，
    并从 repo 行的版本列表里去掉它），返回该版本所属的 repoId；不直接删除
    SQLite 中的 chunk 内容与表2，后续清理由 CommandService 在同一事务中编排。 */
    fn removeVersion(&mut self, versionId: i64) -> result<i64>;

    /* 职责实现 :
    **删掉一个 repo 的库内数据**（版本数据、表2、自动备份设置、
    pathStatus 行、repo 行自身）；chunk 内容由 ChunkManager.removeRepoChunks
    在同一事务中删除。 */
    fn removeRepo(&mut self, repoId: i64) -> result<()>;

    /* 职责实现 :
    **无头 chunk 清理的落库一步**：将 Repo.chunksWaitingDlt 中的 chunkHash 命中数据库表2
    （chunkHash-intnlFileId）的那部分全部清除；chunk 内容由 ChunkManager
    saveForCleanHeadLessChunk 在同一事务中删除。 */
    fn saveForCleanHeadLessChunk(&mut self, repo: &mut repo) -> result<()>;

    /* 职责实现 :
    开启当前 SQLite 事务；由 CommandService 在用例入口显式调用。
    已处于事务中时返回错误，禁止嵌套事务。 */
    fn beginTransaction(&mut self) -> result<()>;

    /* 职责实现 :
    提交当前 SQLite 事务；由 CommandService 在用例全部成功后于出口显式调用。 */
    fn commitTransaction(&mut self) -> result<()>;

    /* 职责实现 :
    回滚当前 SQLite 事务，恢复表1、表2与 chunk 内容等全部事务内变更；
    由 CommandService 在用例任一步失败时于出口显式调用。 */
    fn rollbackTransaction(&mut self) -> result<()>;

    /* 职责实现 :
    装载一个 repo 的**最小身份**：只够回答"它备份的是哪一棵树"。 */
    fn getRepoForMaintainPath(&mut self, repoId: i64) -> result<repo>;

    /* 职责实现 :
    装载一个 repo，**只带 targetPath 与 pathStatus 两个字段** —— 专供用例七。 */
    fn getRepoForMaintainPathStatus(&mut self, repoId: i64) -> result<repo>;

    /* 职责实现 :
     **用例七 的落库一步**：把 Repo 重新探测所得的 pathStatus 写回库。 */
    fn saveForMaintPthSts(&mut self, repo: &repo) -> result<()>;
}
