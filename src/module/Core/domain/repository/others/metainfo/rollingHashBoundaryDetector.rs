// 组件释意 :
//    用**滚动哈希**判定内容定义切分 ( CDC ) 切点的一个实现 .
//    它把最近若干字节的内容压成一个哈希 ;
//    当哈希的低位恰好全为零时 , 就在此处下刀 .
//    于是"切点由内容决定"而不是由偏移决定 :
//    文件开头插入少量字节后 , 其后的切点仍会落在同样的内容特征处 ,
//    跨版本去重的前提因此成立 .
//    原话 : "one repo's all version use one same chunkRepo , it's a design i made , is solve the chunk repetitive issue" .
//
//    **为什么用"低位全零"作判据** :
//    它使切点出现的概率为 1/2^k , 故平均每 2^k 字节切一刀 ——
//    取 k 使 2^k 落在目标块长附近 , 块长自然集中在目标值周围 .
//    这比"哈希小于某阈值"更容易控制 , 也比固定长度切分更能抵抗插入 .
//
// 影射的数据 :
//    无 . 它只持有滚动窗口的中间值 .
//
// 拥有的状态 :
//    当前滚动哈希 , 以及已喂入本块的字节数 .
//
// 职责和边界 :
//    1. 判定给定的字节区间内 , 何处应当切下一块 .
//    2. 边界 : 纯计算 , 不触碰文件系统与数据库 .
//    3. 边界 : 不认识 chunk 的内容哈希 ——
//       它只回答"在哪里切" , 不回答"这块叫什么" .
//
// 一致性 :
//    本类是**非线程安全**的 : 每次都由切分线程各自 new 一个 .
//    reset() 之后状态即清零 , 故同一个实例可以被复用于多个块与多个文件 ;
//    这一点由切分循环保证 —— 每切出一块前先 reset .
//
// 滚动窗口长度 : 只看最近这么多字节的内容特征 .
//
// 切点判据的掩码 : 哈希落在此掩码之内 ( 即低位全零 ) 时下刀 .
//
// 每个字节值对哈希的固定贡献 , 由固定种子生成 —— 同一个种子必得同一张表 .
//
// 当前滚动哈希 .
//
// 已喂入本块的字节数 , 用于窗口预热 .
//
// 职责实现 :
//        依目标块长造一个检测器 .
//
//
// 接口释意 :
//        输入目标块长 ( 字节 ) .
//
//
// 接口职责 :
//        由目标块长推得"切点概率的分母" : 让平均块长落在目标值附近 .
//        targetChunkSize 越小 , 掩码越短 , 切点越密 .
//
//
// 职责实现 :
//        复位到初始状态 .
//
//
// 接口释意 :
//        无输入 .
//
//
// 接口职责 :
//        清除滚动窗口的中间值 , 使下一个块从零起算 ——
//        切点只依赖本块内的内容 , 不受上一块影响 .
//
//
// 职责实现 :
//        在给定字节区间内寻找下一个内容定义切点 .
//
//
// 接口释意 :
//        输入字节数组 , 以及该区间在数组中的起止下标 ( 起含 , 止不含 ) .
//
//
// 接口职责 :
//        自 from 起向后扫描 , 找到第一个"低位全零"的下标并返回 .
//        返回的下标**属于前一块的末尾** , 即块的范围是 [ 上一切点 , 本切点 ) .
//        未找到时返回 -1 .
//        **只在窗口预热完成之后才判切点** : 前 WINDOW 个字节还没有足够的内容特征 ,
//        在那之前下刀与内容无关 .
//
//
// 职责实现 :
//        生成每个字节值对哈希的固定贡献表 .
//
//
// 接口释意 :
//        输入种子 .
//
//
// 接口职责 :
//        用固定种子生成 256 个 64 位随机值 .
//        种子固定 , 故同一份内容在任何一次备份中都得到同一串哈希 ,
//        切点因而可复现 —— 这是去重能成立的另一个前提 .
//

use crate::error::error;
use crate::error::result;
use crate::module::Core::domain::repository::others::metainfo::chunkBoundaryDetector;

/* 组件释意 :
    用**滚动哈希**判定内容定义切分 ( CDC ) 切点的一个实现。
    它把最近若干字节的内容压成一个哈希；当哈希的低位恰好全为零时，就在此处下刀。

    本类是**非线程安全**的：每次都由切分线程各自 new 一个。
    reset() 之后状态即清零，故同一个实例可以被复用于多个块与多个文件。
*/
/* 滚动窗口长度：只看最近这么多字节的内容特征。 */
const window: i32 = 32;

pub struct rollingHashBoundaryDetector {
    /* 切点判据的掩码：哈希落在此掩码之内（即低位全零）时下刀。 */
    mask: i64,

    /* 每个字节值对哈希的固定贡献，由固定种子生成 —— 同一个种子必得同一张表。 */
    gear: [i64; 256],

    /* 当前滚动哈希。 */
    hash: i64,

    /* 已喂入本块的字节数，用于窗口预热。 */
    fed: i32,
}

impl rollingHashBoundaryDetector {
    /* 职责实现 :
        依目标块长造一个检测器。
        由目标块长推得"切点概率的分母"：让平均块长落在目标值附近。
    */
    pub fn new(targetChunkSize: i32) -> result<Self> {
        if targetChunkSize <= 0 {
            return Err(error::illegalArgumentOf(format!(
                "目标块长必须为正: {targetChunkSize}"
            )));
        }
        let mut bits: i32 = 1;
        while (1i64 << bits) < targetChunkSize as i64 && bits < 62 {
            bits += 1;
        }
        let mask = (1i64 << bits) - 1;
        Ok(Self {
            mask,
            gear: Self::gearTable(0x9E3779B97F4A7C15u64 as i64),
            hash: 0,
            fed: 0,
        })
    }

    /* 职责实现 :
        生成每个字节值对哈希的固定贡献表。
        种子固定，故同一份内容在任何一次备份中都得到同一串哈希，切点因而可复现。
        这里复刻 java.util.Random 的 LCG，保证与原实现的表逐项相同。
    */
    fn gearTable(seed: i64) -> [i64; 256] {
        let mut table = [0i64; 256];
        let mut rng = javaRandom::new(seed);
        for slot in table.iter_mut() {
            *slot = rng.nextLong();
        }
        table
    }
}

impl chunkBoundaryDetector for rollingHashBoundaryDetector {
    /* 职责实现 :
        复位到初始状态。
    */
    fn reset(&mut self) {
        self.hash = 0;
        self.fed = 0;
    }

    /* 职责实现 :
        在给定字节区间内寻找下一个内容定义切点。
        只在窗口预热完成之后才判切点。
    */
    fn nextBoundary(&mut self, buffer: &[u8], from: i32, to: i32) -> i32 {
        let start = from.max(0) as usize;
        let end = (to.min(buffer.len() as i32)).max(0) as usize;
        let mut i = start;
        while i < end {
            self.hash = (self.hash << 1).wrapping_add(self.gear[buffer[i] as usize]);
            self.fed += 1;
            if self.fed >= window && (self.hash & self.mask) == 0 {
                return i as i32;
            }
            i += 1;
        }
        -1
    }
}

/* java.util.Random 的最小复刻：仅用于 gearTable 的确定性生成。 */
struct javaRandom {
    seed: i64,
}

impl javaRandom {
    const multiplier: i64 = 0x5DEECE66D;
    const addend: i64 = 0xB;
    const mask: i64 = (1i64 << 48) - 1;

    fn new(seed: i64) -> Self {
        Self {
            seed: (seed ^ Self::multiplier) & Self::mask,
        }
    }

    fn next(&mut self, bits: i32) -> i32 {
        self.seed = (self
            .seed
            .wrapping_mul(Self::multiplier)
            .wrapping_add(Self::addend))
            & Self::mask;
        (self.seed >> (48 - bits)) as i32
    }

    fn nextLong(&mut self) -> i64 {
        let hi = self.next(32) as i64;
        let lo = self.next(32) as i64; /* Java 中 int 提升为 long 时符号扩展 */
        (hi << 32).wrapping_add(lo)
    }
}
