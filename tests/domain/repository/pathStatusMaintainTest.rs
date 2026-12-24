#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    验证 Repo.maintPathStatus() 自己那一件事 : 探一次 , 比一次 , 记下来 , 说清方向 .
//    落库**不在**它的职责内 —— 那归编排方的 mapper.saveForMaintPthSts(repo) .
//
// 一致性 :
//    单线程用例 . maintainRepoPathStatus 天生并发安全 , 不取门锁 ( 见 Repo.maintPathStatus 的一致性说明 ) .
//
// 职责实现 :
//        目标仍在且可读时 , 结论与记录一致 , 变化方向是"无事发生" .
//
//
// 职责实现 :
//        目标被删掉之后 , 下一次检查必须报"刚失效" , 并把自己记录的字段改过来 .
//
//
// 接口职责 :
//        这是要紧的那个方向 : 备份从此会失败 ,
//        若没人记这一笔 , 它会一直失败下去 .
//
//
// 职责实现 :
//        目标恢复之后 , 由不可达回到可达 , 报"刚恢复" .
//
//
// 职责实现 :
//        目标一直不可达时 , 第二次检查不应再报"刚失效" —— 变化只发生一次 .
//
//
// 职责实现 :
//        从未 init 过的 Repo 不能检查 —— 它还没有目标 .
//

#[path = "testSupport.rs"]
mod testSupport;

use std::fs;
use std::path::{Path, PathBuf};

use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::repo::pathStatusChange;
use lslaNoe::module::Core::domain::repository::repo::repo;
use lslaNoe::module::Core::domain::repository::repo::repoFactory;
use lslaNoe::error::error;
use lslaNoe::module::Core::Infru::system::time::now;

const repoId: i64 = 7;

fn newRepo(target: Option<PathBuf>, recorded: pathStatus) -> repo {
    repoFactory::newRepo(repoId, target, now(), Vec::new(), recorded)
}

/* 职责实现 :
    目标仍在且可读时，结论与记录一致，变化方向是"无事发生"。
*/
#[test]
fn 路径仍可达时为UNCHANGED() {
    let tmp = testSupport::tempDir("path-ok");
    let mut repo = newRepo(Some(tmp.clone()), pathStatus::reachable);

    assert_eq!(repo.maintPathStatus().unwrap(), pathStatusChange::unchanged);
    assert_eq!(repo.getPathStatus(), pathStatus::reachable);
    fs::remove_dir_all(&tmp).unwrap();
}

/* 职责实现 :
    目标被删掉之后，下一次检查必须报"刚失效"，并把自己记录的字段改过来。
*/
#[test]
fn 路径刚失效时为BECAMEUNREACHABLE() {
    let tmp = testSupport::tempDir("path-gone");
    let mut repo = newRepo(Some(tmp.clone()), pathStatus::reachable);
    fs::remove_dir_all(&tmp).unwrap();

    assert_eq!(
        repo.maintPathStatus().unwrap(),
        pathStatusChange::becameUnreachable
    );
    assert_eq!(repo.getPathStatus(), pathStatus::unreachable);
}

/* 职责实现 :
    目标恢复之后，由不可达回到可达，报"刚恢复"。
*/
#[test]
fn 路径恢复时为RECOVEREDREACHABLE() {
    let dir = testSupport::tempDir("path-recover");
    let mut repo = newRepo(Some(dir.clone()), pathStatus::unreachable);

    assert_eq!(
        repo.maintPathStatus().unwrap(),
        pathStatusChange::recoveredReachable
    );
    assert_eq!(repo.getPathStatus(), pathStatus::reachable);
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    目标一直不可达时，第二次检查不应再报"刚失效" —— 变化只发生一次。
*/
#[test]
fn 持续失效只在第一次报变化() {
    let tmp = testSupport::tempDir("path-continue");
    let missing = tmp.join("never-existed");
    let mut repo = newRepo(Some(missing), pathStatus::reachable);

    assert_eq!(
        repo.maintPathStatus().unwrap(),
        pathStatusChange::becameUnreachable
    );
    assert_eq!(repo.maintPathStatus().unwrap(), pathStatusChange::unchanged);
    fs::remove_dir_all(&tmp).unwrap();
}

/* 职责实现 :
    从未 init 过的 Repo 不能检查 —— 它还没有目标。
*/
#[test]
fn 未init的Repo不许检查() {
    let mut bare = repoFactory::newRepo(repoId, None, now(), Vec::new(), pathStatus::reachable);
    assert!(matches!(
        bare.maintPathStatus(),
        Err(error::illegalState(_))
    ));
}

/* 职责实现 :
    备份前置校验归 Repo 自己：未初始化或记录的路径状态不可达都必须拒绝。
*/
#[test]
fn 备份前置校验由Repo自己判定() {
    let tmp = testSupport::tempDir("path-require");

    let ok = newRepo(Some(tmp.clone()), pathStatus::reachable);
    assert!(ok.requirePathStatusNormal().is_ok());

    let bad = newRepo(Some(tmp.clone()), pathStatus::unreachable);
    let err = bad.requirePathStatusNormal().unwrap_err();
    assert!(matches!(err, error::backupPathUnreachable(_)));
    assert_eq!(err.code(), lslaNoe::error::errorCode::backupPathUnreachable);

    let bare = newRepo(None, pathStatus::reachable);
    assert!(matches!(
        bare.requirePathStatusNormal(),
        Err(error::illegalState(_))
    ));

    fs::remove_dir_all(&tmp).unwrap();
}

#[allow(dead_code)]
fn keep(p: &Path) {}
