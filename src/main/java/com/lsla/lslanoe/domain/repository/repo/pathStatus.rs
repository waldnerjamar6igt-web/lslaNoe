// 组件释意 :
//    备份目标路径的**可达状态** —— 一份被记录在库里的判定结果 , 而不是实时事实 .
//
// 影射的数据 :
//    1. 库里 repo 行上的 pathStatus 列 .
//
// 拥有的状态 :
//    无 . 本类型只是一个取值 , 不带行为 , 也不带任何可变数据 .
//
// 职责和边界 :
//    1. 只回答"上一次检查时 , 这个目标路径可达吗" .
//    2. **它不是权限模型 , 也不是错误报告** :
//       它只分辨"能不能读" , 不解释为什么不能 .
//       理由 : 判定要问两件事 , 而这两件事的结论对备份是同一件事 —— 现在动不了 .
//       原话 : "检查repo所影射的备份目标路径是否可以达到 ,
//               是否有权限对文件进行读取操作" .
//    3. **存在不等于可达** : 一个目录可以存在 , 却对它没有读权限 ;
//       此时若记成 REACHABLE , 备份会在扫描途中失败 , 而状态始终说正常 .
//       故 UNREACHABLE 涵盖"不存在"与"不可读"两种情形 .
//
// 一致性 :
//    竞写 : 不涉及 —— 它是值 , 没有会被并发改动的内部状态 .
//    原子性 : 单个枚举常量天然原子 .
//
// 上一次检查时 , 路径存在且可读 .
//
// 上一次检查时 , 路径不存在或不可读 —— 对备份而言是同一件事 : 现在动不了 .

/* 组件释意 :
    备份目标路径的**可达状态** —— 一份被记录在库里的判定结果，而不是实时事实。

    一致性：不涉及竞写，它是值，没有会被并发改动的内部状态。
*/
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum pathStatus {
    /* 上一次检查时，路径存在且可读。 */
    reachable,

    /* 上一次检查时，路径不存在或不可读 —— 对备份而言是同一件事：现在动不了。 */
    unreachable,
}

impl pathStatus {
    pub fn name(self) -> &'static str {
        match self {
            pathStatus::reachable => "REACHABLE",
            pathStatus::unreachable => "UNREACHABLE",
        }
    }
}

impl std::fmt::Display for pathStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
