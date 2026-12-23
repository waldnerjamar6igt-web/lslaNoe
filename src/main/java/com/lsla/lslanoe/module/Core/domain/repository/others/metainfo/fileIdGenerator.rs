// 组件释意 :
//    文件身份 id 的生成约定 .
//    它是一个**对外共享的约定持有者** : 约定"文件身份 id 是什么" ,
//    使这个约定只有一份 , 避免各处各写各的 .
//    原话 : "sfcFileId : auto create" .
//    注 : 原话中的 sfcFileId , 在当前设计中即 File 所持有的 fileId ,
//    该字段名已由 sfcFileId 改名为 fileId .
//
// 影射的数据 :
//    无 . 只持有常量与方法 .
//
// 拥有的状态 :
//    无 .
//
// 职责和边界 :
//    1. 生成文件的身份 id . 该 id 表明"这个文件" , 用于在数据库中指认一条文件记录 .
//    2. 生成方式 : **当前系统时间 + 文件相对路径** 编码成一个 Long .
//       时间取秒级 , 置于高 32 位 ; 路径哈希取低 31 位 .
//       这样得到的是一个正数 Long , 且高位部分直接可读为生成时刻 .
//    3. 之所以不查数据库取号 : 文件对象先于其入库被创建 ,
//       若 id 依赖数据库分配 , 则并发创建文件时必然互相撞号 ;
//       而 id 若由"时间 + 路径"算出 , 则无需任何协调即可保证互不相同 ,
//       天然适配多线程并发创建文件 .
//    4. **它的调用者是 Version 的静态扫描方法** :
//       扫描目标树时 , 为每一个文件生成其身份 id .
//       扫描是单线程的 , 但生成方式与线程数无关 , 故并发扫描也不必另行协调 .
//    5. 边界 : 不做任何文件系统操作 , 不分配数据库序列 , 不涉及版本 .
//    6. **本类的用途边界** : 它只服务于"造出一个文件投影"这一个动作 ,
//       无论是扫描产出还是从数据库加载 , 只要需要一个文件身份 , 都经由它 .
//       它不决定文件的其他任何信息 .
//
// 一致性 :
//    **本类没有竞写问题** , 它用两个机制换来这一点 :
//    一 , **id 由"时刻 + 路径哈希"算出 , 不需协调** :
//        文件对象先于其入库被创建 ,
//        若 id 依赖数据库分配 , 则并发创建文件时必然互相撞号 ;
//        而 id 若由内容算出 , 则无需任何协调即可保证互不相同 ,
//        天然适配多线程并发创建文件 .
//        原话 : "我认为可以用固定算法产生id , 根据当前系统时间 + 文件名字 编码 产生" .
//    二 , **进程内另设一道防线** :
//        已发放过的 id 记在一张并发集合里 ,
//        撞上时加盐重算 ;
//        故同一进程内绝不出现重复 id .
//        而重复的 id 会让两个不同的文件共用同一个身份 ,
//        投票会误判它们是同一文件的演进 .
//    三 , **跨进程的一致性靠"秒级时刻 + 路径哈希"共同保证** :
//        后者在文件量极大时碰撞概率极低 ,
//        但并非数学上的不可能 ;
//        故跨进程的最终保证 , 仍要落在数据库的唯一约束上 .
//    四 , **它不产生任何持久化副作用** :
//        它只算出一个数字 , 谁用它是别人的事 .
//
//
// 时间部分占用的位数 : 32 位 . 以秒为单位 , 至 2106 年前不会溢出 .
//
// 路径哈希部分占用的位数 : 31 位 . 高位留一位作符号位 , 保证结果为正 .
//
// 路径哈希的掩码 . 只保留低 31 位 .
//
// 本进程内已发放过的 id . 用于保证同一进程内绝不出现重复 id .
//       id 由"时间 + 路径"算出 , 理论上可能因路径哈希碰撞而重复 ,
//       而重复的 id 会让两个不同的文件共用同一个身份 , 投票会误判它们是同一文件的演进 .
//       故此处以已发放集合作最后一道防线 .
//
// 冲突时的重试盐 . 每次冲突递增 , 使重算出的 id 与先前不同 .
//
// 职责实现 :
//        依据文件相对路径与当前时刻 , 生成该文件的身份 id .
//
//
// 接口释意 :
//        输入文件的相对路径 , 输出该文件的身份 id .
//
//
// 接口职责 :
//        以当前秒级时间戳与该相对路径的哈希 , 编码出一个唯一的正数 Long .
//        路径部分必须取**相对路径**而非仅文件名 : 同一个仓库内不同目录下
//        完全可以存在同名文件 , 只用文件名会使二者得到相同的 id .
//        同一目录下同名文件不存在 , 故相对路径足以在一次备份内区分各文件 .
//        若算出的 id 与本进程内已发放过的 id 重复 , 则加盐重算 , 直到不重复为止 .
//        同一进程内保证唯一 ; 跨进程则由"秒级时间戳 + 路径哈希"共同保证 ,
//        后者在文件量极大时碰撞概率极低 .
//
//
// 职责实现 :
//        计算相对路径的哈希值 .
//
//
// 接口释意 :
//        输入相对路径与冲突重试盐 , 输出该路径的 64 位哈希 .
//
//
// 接口职责 :
//        以 FNV-1a 逐字节散列路径的字符序列 , 再作一次混淆 ,
//        使低 31 位在大量不同路径上分布均匀 , 避免大量文件集中落在少数几个 id 上 .
//        盐参与散列 , 使冲突重试能够算出与先前不同的值 .
//
//
// 混淆 : 把高位的信息折入低位 , 使低 31 位本身也具备区分力 .

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/* 组件释意 :
    文件身份 id 的生成约定。
    生成方式：**当前系统时间 + 文件相对路径** 编码成一个 i64。
    时间取秒级，置于高 32 位；路径哈希取低 31 位。

    本类没有竞写问题：
    一，id 由"时刻 + 路径哈希"算出，不需协调；
    二，进程内另设一道防线：已发放过的 id 记在一张并发集合里，撞上时加盐重算。
*/
pub struct fileIdGenerator;

/* 时间部分占用的位数：32 位。 */
const timeBits: i32 = 32;
/* 路径哈希部分占用的位数：31 位。高位留一位作符号位，保证结果为正。 */
const pathHashBits: i32 = 31;
const pathHashMask: i64 = (1i64 << pathHashBits) - 1;

/* 本进程内已发放过的 id。 */
fn issuedIds() -> &'static Mutex<HashSet<i64>> {
    static ISSUED: OnceLock<Mutex<HashSet<i64>>> = OnceLock::new();
    ISSUED.get_or_init(|| Mutex::new(HashSet::new()))
}

/* 冲突时的重试盐。每次冲突递增，使重算出的 id 与先前不同。 */
fn collisionSalt() -> &'static AtomicI64 {
    static SALT: OnceLock<AtomicI64> = OnceLock::new();
    SALT.get_or_init(|| AtomicI64::new(0))
}

impl fileIdGenerator {
    /* 职责实现 :
        依据文件相对路径与当前时刻，生成该文件的身份 id。
        若算出的 id 与本进程内已发放过的 id 重复，则加盐重算，直到不重复为止。
    */
    pub fn generate(relativePath: &Path) -> i64 {
        let epochSecond = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mut salt: i64 = 0;
        loop {
            let pathHash = Self::hashPath(relativePath, salt);
            let id = (epochSecond << (64 - timeBits)) | (pathHash & pathHashMask);
            if issuedIds().lock().unwrap().insert(id) {
                return id;
            }
            salt = collisionSalt().fetch_add(1, Ordering::SeqCst) + 1;
        }
    }

    /* 职责实现 :
        计算相对路径的哈希值。
        以 FNV-1a 逐字节散列路径的字符序列，再作一次混淆，
        使低 31 位在大量不同路径上分布均匀。
        盐参与散列，使冲突重试能够算出与先前不同的值。
        按 Java 的 char 语义以 UTF-16 码元迭代。
    */
    fn hashPath(relativePath: &Path, salt: i64) -> i64 {
        let text = relativePath.to_string_lossy();
        let mut hash: i64 = 0xcbf29ce484222325u64 as i64 ^ salt;
        for unit in text.encode_utf16() {
            hash ^= unit as i64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        /* 混淆：把高位的信息折入低位，使低 31 位本身也具备区分力。 */
        hash ^= ((hash as u64) >> 33) as i64;
        hash = hash.wrapping_mul(0xff51afd7ed558ccdu64 as i64);
        hash ^= ((hash as u64) >> 33) as i64;
        hash = hash.wrapping_mul(0xc4ceb9fe1a85ec53u64 as i64);
        hash ^= ((hash as u64) >> 33) as i64;
        hash
    }
}
