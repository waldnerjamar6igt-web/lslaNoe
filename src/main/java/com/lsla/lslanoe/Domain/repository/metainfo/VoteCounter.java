package com.lsla.lslanoe.Domain.repository.metainfo;

import java.util.HashMap;
import java.util.Map;

/* 组件释意 :
    投票计票器 .
    它是 File 在切分过程中使用的一个小工具 , 用于统计"本次切分命中了各身份的多少次" .
    切分是逐块串行进行的 , 每切出一块便拿它的哈希去问"这块命中过哪些既有身份" ,
    命中则对应身份得票 . 全部切完后 , 得票最多的身份即本次文件最可能的归属 .
    **现状 : 本类有用 , 但它服务的那套投票流程尚未接上** ——
    喂票进来的命中结果原本取自一份已删除的身份快照 ( 见 File.voteOutIntnlFileId ) .
    原话 : "and let versionFile's chunk's chunkHash to hit cache , to count which intnlFile ocr most frquently .
            get the intnlFileId" .
    它被抽出为独立文件 , 是为了不让 File.java 承载两个顶层类型 .
    **它是单个文件切分过程中的局部对象** : 每个正在备份的文件各持一个 ,
    由该文件所在的线程独占使用 , 切分结束即失去意义 .
*/
/* 影射的数据 :
    身份 id -> 所得票数 .
*/
/* 拥有的状态 :
    计票过程中不断变化 . 计票结束 , 其内容即成为该文件身份判定的依据 .
*/
/* 职责和边界 :
    1. 为命中的身份累加票数 , 并给出票数最多的身份 .
    2. 边界 : 只管计票 , 不做判定 . 是否沿用某个身份是调用方(File)的事 ,
       判定所用的阈值也在调用方 .
    3. 边界 : 不触碰文件系统 , 不触碰数据库 , 不认识 chunk .
    4. 边界 : 非线程安全 . 它是单个文件切分过程内的局部对象 , 由该文件的线程独占使用 .
*/
/* 一致性 :
    **本类是非线程安全的 , 而这是有意的** :
    它是单个文件切分过程内的局部对象 , 由该文件的线程独占使用 .
    一 , **它不受任何锁保护** , 故用起来很快 ——
        计票在切分过程中被调用极其频繁 .
    二 , **它不被跨线程共享 , 故不存在竞写** :
        一个文件只由一个线程切分 ,
        该线程独占这个计票器 .
    三 , **它的结果在切分结束后才被读取** :
        同一线程内的读写 , 中间隔着写入 , 故可见性无虞 .
    四 , **若将来改为多线程切分同一文件** ,
        本类就必须改为并发结构 , 或者每个线程各持一个 ,
        最后汇总 ;
        届时的正确性依赖于"计票本身可交换"这一性质 ——
        计数与 , 本就与顺序无关 .

*/
class VoteCounter {

    /* 身份 id -> 所得票数 . */
    private final Map<Long, Integer> tally = new HashMap<>();

    /* 职责实现 :
        为某个身份累加一票 .
    */
    /* 接口释意 :
        输入身份 id .
    */
    /* 接口职责 :
        记录该身份被本次切分命中一次 .
    */
    void count(Long intnlFileId) {
        tally.merge(intnlFileId, 1, Integer::sum);
    }

    /* 职责实现 :
        取得票数最多的身份 .
    */
    /* 接口释意 :
        无输入 , 输出票数最多的身份 id .
    */
    /* 接口职责 :
        在所有被命中的身份中挑出票数最高者 . 无任何身份被命中时返回 null .
        票数相同时取 id 较小者 , 使结果与遍历顺序无关 , 保证同样输入必得同样结果 .
    */
    Long topIdentity() {
        Long best = null;
        int bestCount = -1;
        for (Map.Entry<Long, Integer> entry : tally.entrySet()) {
            if (entry.getValue() > bestCount
                    || (entry.getValue() == bestCount && (best == null || entry.getKey() < best))) {
                best = entry.getKey();
                bestCount = entry.getValue();
            }
        }
        return best;
    }

    /* 职责实现 :
        取得某身份所得的票数 .
    */
    /* 接口释意 :
        输入身份 id , 输出其票数 .
    */
    /* 接口职责 :
        供判定比例时使用 . 该身份未被命中过时返回 0 .
    */
    int votesOf(Long intnlFileId) {
        return tally.getOrDefault(intnlFileId, 0);
    }
}
