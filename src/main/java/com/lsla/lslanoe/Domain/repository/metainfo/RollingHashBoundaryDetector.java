package com.lsla.lslanoe.Domain.repository.metainfo;

import java.util.Random;

/* 组件释意 :
    用**滚动哈希**判定内容定义切分 ( CDC ) 切点的一个实现 .
    它把最近若干字节的内容压成一个哈希 ;
    当哈希的低位恰好全为零时 , 就在此处下刀 .
    于是"切点由内容决定"而不是由偏移决定 :
    文件开头插入少量字节后 , 其后的切点仍会落在同样的内容特征处 ,
    跨版本去重的前提因此成立 .
    原话 : "one repo's all version use one same chunkRepo , it's a design i made , is solve the chunk repetitive issue" .

    **为什么用"低位全零"作判据** :
    它使切点出现的概率为 1/2^k , 故平均每 2^k 字节切一刀 ——
    取 k 使 2^k 落在目标块长附近 , 块长自然集中在目标值周围 .
    这比"哈希小于某阈值"更容易控制 , 也比固定长度切分更能抵抗插入 .
*/
/* 影射的数据 :
    无 . 它只持有滚动窗口的中间值 .
*/
/* 拥有的状态 :
    当前滚动哈希 , 以及已喂入本块的字节数 .
*/
/* 职责和边界 :
    1. 判定给定的字节区间内 , 何处应当切下一块 .
    2. 边界 : 纯计算 , 不触碰文件系统与数据库 .
    3. 边界 : 不认识 chunk 的内容哈希 ——
       它只回答"在哪里切" , 不回答"这块叫什么" .
*/
/* 一致性 :
    本类是**非线程安全**的 : 每次都由切分线程各自 new 一个 .
    reset() 之后状态即清零 , 故同一个实例可以被复用于多个块与多个文件 ;
    这一点由切分循环保证 —— 每切出一块前先 reset .
*/
public final class RollingHashBoundaryDetector implements ChunkBoundaryDetector {

    /* 滚动窗口长度 : 只看最近这么多字节的内容特征 . */
    private static final int WINDOW = 32;

    /* 切点判据的掩码 : 哈希落在此掩码之内 ( 即低位全零 ) 时下刀 . */
    private final long mask;

    /* 每个字节值对哈希的固定贡献 , 由固定种子生成 —— 同一个种子必得同一张表 . */
    private final long[] gear;

    /* 当前滚动哈希 . */
    private long hash;

    /* 已喂入本块的字节数 , 用于窗口预热 . */
    private int fed;

    /* 职责实现 :
        依目标块长造一个检测器 .
    */
    /* 接口释意 :
        输入目标块长 ( 字节 ) .
    */
    /* 接口职责 :
        由目标块长推得"切点概率的分母" : 让平均块长落在目标值附近 .
        targetChunkSize 越小 , 掩码越短 , 切点越密 .
    */
    public RollingHashBoundaryDetector(int targetChunkSize) {
        if (targetChunkSize <= 0) {
            throw new IllegalArgumentException("目标块长必须为正: " + targetChunkSize);
        }
        int bits = 1;
        while ((1 << bits) < targetChunkSize && bits < 62) {
            bits++;
        }
        this.mask = (1L << bits) - 1;
        this.gear = gearTable(0x9E3779B97F4A7C15L);
    }

    /* 职责实现 :
        复位到初始状态 .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        清除滚动窗口的中间值 , 使下一个块从零起算 ——
        切点只依赖本块内的内容 , 不受上一块影响 .
    */
    @Override
    public void reset() {
        this.hash = 0L;
        this.fed = 0;
    }

    /* 职责实现 :
        在给定字节区间内寻找下一个内容定义切点 .
    */
    /* 接口释意 :
        输入字节数组 , 以及该区间在数组中的起止下标 ( 起含 , 止不含 ) .
    */
    /* 接口职责 :
        自 from 起向后扫描 , 找到第一个"低位全零"的下标并返回 .
        返回的下标**属于前一块的末尾** , 即块的范围是 [ 上一切点 , 本切点 ) .
        未找到时返回 -1 .
        **只在窗口预热完成之后才判切点** : 前 WINDOW 个字节还没有足够的内容特征 ,
        在那之前下刀与内容无关 .
    */
    @Override
    public int nextBoundary(byte[] buffer, int from, int to) {
        if (buffer == null) {
            throw new IllegalArgumentException("buffer 不能为 null");
        }
        int start = Math.max(from, 0);
        int end = Math.min(to, buffer.length);
        for (int i = start; i < end; i++) {
            hash = (hash << 1) + gear[buffer[i] & 0xFF];
            fed++;
            if (fed >= WINDOW && (hash & mask) == 0L) {
                return i;
            }
        }
        return -1;
    }

    /* 职责实现 :
        生成每个字节值对哈希的固定贡献表 .
    */
    /* 接口释意 :
        输入种子 .
    */
    /* 接口职责 :
        用固定种子生成 256 个 64 位随机值 .
        种子固定 , 故同一份内容在任何一次备份中都得到同一串哈希 ,
        切点因而可复现 —— 这是去重能成立的另一个前提 .
    */
    private static long[] gearTable(long seed) {
        long[] table = new long[256];
        Random random = new Random(seed);
        for (int i = 0; i < table.length; i++) {
            table[i] = random.nextLong();
        }
        return table;
    }
}
