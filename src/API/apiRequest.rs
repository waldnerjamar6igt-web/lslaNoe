// API 层统一请求模型。
//
// CLI 前端（argv 数组）与 Shell 指令（单行文本）都先解析成本枚举，
// 再交给 apiService::execute 统一执行；两种操作方式共享同一份能力清单，
// 覆盖写用例、查询用例与只读校验用例。

use std::path::PathBuf;

use crate::module::autoBackup::api::autoCli::AutoCommand;

/* 全部可执行操作。字段名保持小驼峰，与核心用例参数一一对应。 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum apiRequest {
    /* 元命令：返回指令帮助。 */
    help,

    /* 写用例一：创建仓库并指向 targetPath；intervalSecs 为 None 时跟随全局默认间隔。 */
    generateRepo {
        targetPath: PathBuf,
        intervalSecs: Option<i64>,
        autoEnabled: bool,
    },

    /* 写用例二：备份指定仓库，生成新版本。 */
    backUpRepo {
        repoId: i64,
    },

    /* 写用例三：把指定版本还原到 targetPath。 */
    restoreVersionTo {
        versionId: i64,
        targetPath: PathBuf,
    },

    /* 写用例四：删除指定版本（含同事务无头 chunk 清理）。 */
    removeVersion {
        versionId: i64,
    },

    /* 写用例五：删除整个仓库及其版本与 chunk。 */
    removeRepo {
        repoId: i64,
    },

    /* 写用例六：重新检查并维护仓库目标路径状态。 */
    maintainRepoPathStatus {
        repoId: i64,
    },

    /* 查询一：列出全部仓库摘要。 */
    listRepos,

    /* 查询二：查看单个仓库详情。 */
    getRepo {
        repoId: i64,
    },

    /* 查询三：分页列出某个仓库的版本摘要。 */
    listVersions {
        repoId: i64,
        page: i32,
        size: i32,
    },

    /* 查询四：查看某个版本的内容详情。 */
    getVersion {
        versionId: i64,
    },

    /* 查询五：查看某个仓库的逻辑体量统计。 */
    getRepoStats {
        repoId: i64,
    },

    /* 查询六：对比同一仓库的两个版本。 */
    cmpVersionDiff {
        versionIdBefore: i64,
        versionIdAfter: i64,
    },

    /* 查询七：检验某个版本引用的 chunk 是否完整可读。 */
    verifyVersion {
        versionId: i64,
    },

    /* 查询八：检验仓库所有版本引用的 chunk 与库存结构风险。 */
    verifyRepo {
        repoId: i64,
    },

    /* 自动备份命令组：状态查询、启停与间隔设置。 */
    autoCommand {
        command: AutoCommand,
    },
}
