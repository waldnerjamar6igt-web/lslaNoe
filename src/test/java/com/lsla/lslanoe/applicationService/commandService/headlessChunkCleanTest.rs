#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]

// 组件释意：
//    验证无头 chunk 清理链路的职责边界，以及它已并入 removeVersion 的事务编排：
//      一，判定在 Repo：chunkHashOfRepoHistory - chunkHashsOfRepo -> chunksWaitingDlt；
//      二，表2 命中行由 Mapper.saveForCleanHeadLessChunk 清除；
//      三，chunk 内容由 ChunkManager.saveForCleanHeadLessChunk 在同一事务中删除；
//      四，未装载事实集合的 Repo 不允许清理。
// 一致性：单线程，不涉及并发。

#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use lslaNoe::error::error;
use lslaNoe::module::Core::applicationService::commandService::{self, commandPorts};
use lslaNoe::module::Core::applicationService::lock::repoLockManager;
use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::mapper::commandMapper;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::repo::repo;
use lslaNoe::module::Core::domain::repository::repo::repoFactory;
use lslaNoe::module::Core::Infru::system::time::now;
use testSupport::{repoRow, sqliteChunkManager, sqliteMapper, versionRow};

fn setup(
    repoId: i64,
    versions: &[(i64, Vec<&str>)],
    store: &[&str],
) -> (sqliteMapper, Arc<sqliteChunkManager>) {
    let (mapper, chunks) = testSupport::newSqlitePair("headless");
    testSupport::seedRepo(
        &mapper,
        repoRow {
            repoId,
            targetPath: Some(PathBuf::from("/tmp/x")),
            generateTime: now(),
            versionIds: versions.iter().map(|(id, _)| *id).collect(),
        },
        pathStatus::reachable,
    );
    for (versionId, refs) in versions {
        testSupport::seedVersion(
            &mapper,
            versionRow {
                repoId,
                versionId: *versionId,
                generateTime: now(),
                targetPath: PathBuf::from("/tmp/x"),
                folderStructure: None,
                files: Vec::new(),
            },
        );
        testSupport::seedVersionChunkRefs(&mapper, *versionId, refs);
    }
    for h in store {
        testSupport::seedChunkIdentity(&mapper, repoId, h, 1);
        chunks.writeChunk(repoId, h, b"x").unwrap();
    }
    (mapper, chunks)
}

/* 职责实现 :
    验证只把"表1 里没人要"的块记成无头，被引用的块一个不记。
*/
#[test]
fn 只记表1里没人引用的块() {
    let (mut mapper, chunks) = setup(
        7,
        &[(100, vec!["alive-1", "alive-2"]), (101, vec!["alive-2"])],
        &["alive-1", "alive-2", "headless-1", "headless-2"],
    );
    let mut repo = mapper.getRepoForCleanChunk(7).unwrap();
    assert_eq!(
        repo.getChunkHashsOfRepo(),
        &HashSet::from(["alive-1".to_string(), "alive-2".to_string()])
    );
    assert_eq!(
        repo.getChunkHashOfRepoHistory(),
        &HashSet::from([
            "alive-1".to_string(),
            "alive-2".to_string(),
            "headless-1".to_string(),
            "headless-2".to_string()
        ])
    );
    assert!(repo.getChunksWaitingDlt().is_empty());
    assert_eq!(repo.cleanHeadlessChunk().unwrap(), 2);
    assert_eq!(
        repo.getChunksWaitingDlt(),
        &HashSet::from(["headless-1".to_string(), "headless-2".to_string()])
    );
}

/* 职责实现 :
    验证 Repo 只判定不删除：扫描后 chunksWaitingDlt 已记录，但 chunk 文件与表2 均未变化。
*/
#[test]
fn 扫完之后一块也没少删除要等落库那一步() {
    let (mut mapper, chunks) = setup(7, &[(100, vec!["alive"])], &["alive", "orphan"]);
    let mut repo = mapper.getRepoForCleanChunk(7).unwrap();
    repo.cleanHeadlessChunk().unwrap();

    assert_eq!(
        chunks.listHashesFor(7).unwrap(),
        HashSet::from(["alive".to_string(), "orphan".to_string()])
    );
    assert_eq!(
        testSupport::table2Keys(&mapper),
        HashSet::from(["alive".to_string(), "orphan".to_string()])
    );
}

/* 职责实现 :
    验证 removeVersion 在同一事务内完成清理：删版本后按当前/历史集合差，
  Mapper 清除表2 命中行，ChunkManager 删除对应 chunk 内容。
*/
#[test]
fn 删版本时同事务清理表2与chunk文件() {
    let (mapper, chunks) = setup(
        7,
        &[(100, vec![]), (101, vec!["alive"])],
        &["alive", "orphan-1", "orphan-2"],
    );
    let mut layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("headless-chunks"),
    );

    commandService::removeVersion(&mut layer, 100).unwrap();
    assert!(!testSupport::hasVersion(&mapper, 100));
    assert!(testSupport::hasVersion(&mapper, 101));
    assert_eq!(
        chunks.listHashesFor(7).unwrap(),
        HashSet::from(["alive".to_string()])
    );
    let identities: HashSet<String> = testSupport::table2Keys(&mapper);
    assert_eq!(identities, HashSet::from(["alive".to_string()]));
}

/* 职责实现 :
    验证未装载两样事实的 Repo 做清理会当场失败。
*/
#[test]
fn 没装载事实的Repo不许清理() {
    let mut bare = repoFactory::newRepo(
        7,
        Some(PathBuf::from("/tmp/x")),
        now(),
        Vec::new(),
        pathStatus::reachable,
    );
    assert!(matches!(
        bare.cleanHeadlessChunk(),
        Err(error::illegalState(_))
    ));
    assert!(bare.getChunksWaitingDlt().is_empty());
}

/* 保留对 BTreeMap / HashMap 类型的引用（供后续扩展）。 */
#[allow(dead_code)]
fn keep(_: BTreeMap<i64, u8>, _: HashMap<u8, u8>, _: &repo) {}
