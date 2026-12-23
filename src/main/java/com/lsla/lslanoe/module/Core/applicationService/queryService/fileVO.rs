// 组件释意 :
//    一个 File 的**只读数据体** ( Value Object ) .
//    它是 File 在"查询 / 对比"这一侧的形态 : 只带数据 , **不带行为** .
//    原话 : "fileVO 和 folderStructionVO 是 file 以及 folderStruction 的 record形式 ,
//            是没有行为的 record数据体" .
//
//    **为什么不直接把 File 交出去** :
//    一 , File 是备份动作的执行单元 , 身上带着切分与投票的能力 ;
//        查询与对比只需要它的数据 , 不需要给它任何可执行的面 ;
//    二 , File 的字段可变 ( 切分过程中逐个填充 ) ;
//        而一份"呈现用的快照"必须是不可变的 , 否则调用方拿到的视图会在手里变 .
//    故 query 侧把 File 复制成一个 record , 一次定格 .
//
// 影射的数据 :
//    逐项照抄 File 的元信息 , 一项不多一项不少 :
//    一 , **relativePath** : 相对备份目标根的位置 ; 单文件型 repo 下是空路径 .
//    二 , **size** : 字节数 .
//    三 , **lastModifiedTime** : 源文件的最后修改时刻 .
//    四 , **permissions** : POSIX 权限位 ; 不支持该属性时为空集 .
//    五 , **owner / group** : 属主与属组 .
//    六 , **chunkHashList** : 该文件的内容按顺序切出的 chunk 哈希 .
//        **它是内容的指纹** : 内容定义切分是确定性的 ,
//        故两个文件的清单逐项相同 ⇔ 两个文件内容逐字节相同 .
//        对比功能依赖这条性质 , 故它必须在 VO 里 .
//    七 , **fileId** : 文件在本版本内的 id .
//    八 , **intnlFileId** : **文件的历史内部身份** ( 跨版本稳定 ) ;
//        未完成身份识别时为 null .
//        它是备份软件独有的那份信息 , 也是"这个文件是不是那个文件的后来者"
//        唯一答得出的依据 .
//    **不影射 versionId 与 repoId** : 它们属于整个 VersionVO , 逐文件重复没有意义 .
//
// 拥有的状态 :
//    全部字段都是 final 的 record 分量 , 构造后不可变 .
//    **没有可写的状态 , 也没有任何延时计算** .
//
// 职责和边界 :
//    1. **只承载数据** : 不提供比较 , 不提供格式化 , 不提供任何判定 ——
//       连"内容是否相同"这种最轻的判断也不给它 .
//       比较归 VersionDiffEngine ; 呈现归调用方 .
//       本类里**没有任何方法** ( record 自动生成的访问器不算 ) .
//    2. **不可变** : 集合分量在构造时复制成不可变副本 .
//    3. 边界 : **不认识 Version , 不认识 Repo , 不认识数据库** .
//
// 一致性 :
//    竞写 : **不存在** . 本类型不可变 , 没有会被并发改写的分量 ;
//           故并发读同一份 VO 永远看到同一份数据 .
//    原子性 : 构造一次即成定格 , 此后没有写入 , 也就不存在"半个快照" .

use std::path::PathBuf;

use crate::module::Core::Infru::system::posix::permissionSet;
use crate::module::Core::Infru::system::time::instant;

/* 组件释意 :
    一个 File 的**只读数据体**（Value Object）。
    它是 File 在"查询 / 对比"这一侧的形态：只带数据，**不带行为**。

    一致性：不存在竞写；本类型不可变，并发读同一份 VO 永远看到同一份数据。
*/
#[derive(Debug, Clone)]
pub struct fileVO {
    pub relativePath: PathBuf,
    pub size: i64,
    pub lastModifiedTime: instant,
    pub permissions: permissionSet,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub chunkHashList: Vec<String>,
    pub fileId: i64,
    pub intnlFileId: Option<i64>,
}

impl fileVO {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        relativePath: PathBuf,
        size: i64,
        lastModifiedTime: instant,
        permissions: permissionSet,
        owner: Option<String>,
        group: Option<String>,
        chunkHashList: Vec<String>,
        fileId: i64,
        intnlFileId: Option<i64>,
    ) -> Self {
        Self {
            relativePath,
            size,
            lastModifiedTime,
            permissions,
            owner,
            group,
            chunkHashList,
            fileId,
            intnlFileId,
        }
    }
}
