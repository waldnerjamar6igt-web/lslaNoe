package com.lsla.lslanoe.Domain.repository.Version.util;

import java.nio.file.Path;

/* 组件释意 :
    文件身份 id 的生成约定 .
    它与 ChunkNaming 同为 chunk / 文件机制对外共享的约定持有者 :
    ChunkNaming 约定"chunk 文件叫什么" , 本类约定"文件身份 id 是什么" .
    抽出来是为了让这个约定只有一份 , 避免各处各写各的 .
    原话 : "sfcFileId : auto create" .
    注 : 原话中的 sfcFileId , 在当前设计中即 File 所持有的 fileId ,
    该字段名已由 sfcFileId 改名为 fileId .
*/
/* 影射的数据 :
    无 . 只持有常量与方法 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 生成文件的身份 id . 该 id 表明"这个文件" , 用于在数据库中指认一条文件记录 .
    2. 生成方式 : **当前系统时间 + 文件相对路径** 编码成一个 Long .
       时间取秒级 , 置于高 32 位 ; 路径哈希取低 31 位 .
       这样得到的是一个正数 Long , 且高位部分直接可读为生成时刻 .
    3. 之所以不查数据库取号 : 文件对象先于其入库被创建 ,
       若 id 依赖数据库分配 , 则并发创建文件时必然互相撞号 ;
       而 id 若由"时间 + 路径"算出 , 则无需任何协调即可保证互不相同 ,
       天然适配多线程并发创建文件 .
    4. **它的调用者是 Version 的静态扫描方法** :
       扫描目标树时 , 为每一个文件生成其身份 id .
       扫描是单线程的 , 但生成方式与线程数无关 , 故并发扫描也不必另行协调 .
    5. 边界 : 不做任何文件系统操作 , 不分配数据库序列 , 不涉及版本 .
    6. **本类的用途边界** : 它只服务于"造出一个文件投影"这一个动作 ,
       无论是扫描产出还是从数据库加载 , 只要需要一个文件身份 , 都经由它 .
       它不决定文件的其他任何信息 .
*/
/* 一致性 :
    **本类没有竞写问题** , 它用两个机制换来这一点 :
    一 , **id 由"时刻 + 路径哈希"算出 , 不需协调** :
        文件对象先于其入库被创建 ,
        若 id 依赖数据库分配 , 则并发创建文件时必然互相撞号 ;
        而 id 若由内容算出 , 则无需任何协调即可保证互不相同 ,
        天然适配多线程并发创建文件 .
        原话 : "我认为可以用固定算法产生id , 根据当前系统时间 + 文件名字 编码 产生" .
    二 , **进程内另设一道防线** :
        已发放过的 id 记在一张并发集合里 ,
        撞上时加盐重算 ;
        故同一进程内绝不出现重复 id .
        而重复的 id 会让两个不同的文件共用同一个身份 ,
        投票会误判它们是同一文件的演进 .
    三 , **跨进程的一致性靠"秒级时刻 + 路径哈希"共同保证** :
        后者在文件量极大时碰撞概率极低 ,
        但并非数学上的不可能 ;
        故跨进程的最终保证 , 仍要落在数据库的唯一约束上 .
    四 , **它不产生任何持久化副作用** :
        它只算出一个数字 , 谁用它是别人的事 .

*/
public final class FileIdGenerator {

    /* 时间部分占用的位数 : 32 位 . 以秒为单位 , 至 2106 年前不会溢出 . */
    private static final int TIME_BITS = 32;

    /* 路径哈希部分占用的位数 : 31 位 . 高位留一位作符号位 , 保证结果为正 . */
    private static final int PATH_HASH_BITS = 31;

    /* 路径哈希的掩码 . 只保留低 31 位 . */
    private static final long PATH_HASH_MASK = (1L << PATH_HASH_BITS) - 1;

    /* 本进程内已发放过的 id . 用于保证同一进程内绝不出现重复 id .
       id 由"时间 + 路径"算出 , 理论上可能因路径哈希碰撞而重复 ,
       而重复的 id 会让两个不同的文件共用同一个身份 , 投票会误判它们是同一文件的演进 .
       故此处以已发放集合作最后一道防线 . */
    private static final java.util.Set<Long> ISSUED_IDS = java.util.concurrent.ConcurrentHashMap.newKeySet();

    /* 冲突时的重试盐 . 每次冲突递增 , 使重算出的 id 与先前不同 . */
    private static final java.util.concurrent.atomic.AtomicLong COLLISION_SALT =
            new java.util.concurrent.atomic.AtomicLong();

    private FileIdGenerator() {
    }

    /* 职责实现 :
        依据文件相对路径与当前时刻 , 生成该文件的身份 id .
    */
    /* 接口释意 :
        输入文件的相对路径 , 输出该文件的身份 id .
    */
    /* 接口职责 :
        以当前秒级时间戳与该相对路径的哈希 , 编码出一个唯一的正数 Long .
        路径部分必须取**相对路径**而非仅文件名 : 同一个仓库内不同目录下
        完全可以存在同名文件 , 只用文件名会使二者得到相同的 id .
        同一目录下同名文件不存在 , 故相对路径足以在一次备份内区分各文件 .
        若算出的 id 与本进程内已发放过的 id 重复 , 则加盐重算 , 直到不重复为止 .
        同一进程内保证唯一 ; 跨进程则由"秒级时间戳 + 路径哈希"共同保证 ,
        后者在文件量极大时碰撞概率极低 .
    */
    public static Long generate(Path relativePath) {
        long epochSecond = java.time.Instant.now().getEpochSecond();
        long salt = 0;
        while (true) {
            long pathHash = hashPath(relativePath, salt);
            long id = (epochSecond << (Long.SIZE - TIME_BITS)) | (pathHash & PATH_HASH_MASK);
            if (ISSUED_IDS.add(id)) {
                return id;
            }
            salt = COLLISION_SALT.incrementAndGet();
        }
    }

    /* 职责实现 :
        计算相对路径的哈希值 .
    */
    /* 接口释意 :
        输入相对路径与冲突重试盐 , 输出该路径的 64 位哈希 .
    */
    /* 接口职责 :
        以 FNV-1a 逐字节散列路径的字符序列 , 再作一次混淆 ,
        使低 31 位在大量不同路径上分布均匀 , 避免大量文件集中落在少数几个 id 上 .
        盐参与散列 , 使冲突重试能够算出与先前不同的值 .
    */
    private static long hashPath(Path relativePath, long salt) {
        String text = relativePath.toString();
        long hash = 0xcbf29ce484222325L ^ salt;
        for (int i = 0; i < text.length(); i++) {
            hash ^= text.charAt(i);
            hash *= 0x100000001b3L;
        }
        /* 混淆 : 把高位的信息折入低位 , 使低 31 位本身也具备区分力 . */
        hash ^= (hash >>> 33);
        hash *= 0xff51afd7ed558ccdL;
        hash ^= (hash >>> 33);
        hash *= 0xc4ceb9fe1a85ec53L;
        hash ^= (hash >>> 33);
        return hash;
    }

}
