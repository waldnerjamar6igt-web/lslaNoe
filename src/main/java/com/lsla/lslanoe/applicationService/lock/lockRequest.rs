// 组件释意 :
//    一次取锁的完整描述：锁以 repoId 为容器，按操作类型判定兼容性。
//    versionId 进入 removeVersion / restoreVersion 作为操作身份与日志记录；
//    兼容性不按具体 versionId 区分（同库多个 removeVersion 可并行；
//    restore 与同库任意 removeVersion 互斥）。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum lockKind {
    backUp,
    removeVersion(i64),
    restoreVersion(i64),
    removeRepo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct lockRequest {
    pub repoId: i64,
    pub kind: lockKind,
}

impl lockRequest {
    pub fn forBackUp(repoId: i64) -> Self {
        Self {
            repoId,
            kind: lockKind::backUp,
        }
    }

    pub fn forRemoveVersion(repoId: i64, versionId: i64) -> Self {
        Self {
            repoId,
            kind: lockKind::removeVersion(versionId),
        }
    }

    pub fn forRestoreVersion(repoId: i64, versionId: i64) -> Self {
        Self {
            repoId,
            kind: lockKind::restoreVersion(versionId),
        }
    }

    pub fn forRemoveRepo(repoId: i64) -> Self {
        Self {
            repoId,
            kind: lockKind::removeRepo,
        }
    }
}
