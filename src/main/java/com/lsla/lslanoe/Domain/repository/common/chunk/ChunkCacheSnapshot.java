package com.lsla.lslanoe.Domain.repository.common.chunk;

import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/* 组件释意 :
    chunk 缓存快照 .
    它是 ChunkManager 在某一时刻的内容的一份**不可变拷贝** ,
    通常由 ChunkManager 在开启窗口时交给该窗口 , 随窗口一同发出 .
    原话 : "其应该设计一个接口 , 这个接口的返回值是返回当前时刻的缓存快照 ,
            这个快照是record , file,initBackUp的 真实身份识别投票 需要 用到 这个 缓存快照" .
    **它是备份流程中"身份识别投票"的唯一依据** :
    各 File 在 initBackUp 期间只读它 , 统计"我的每一块 chunk 在缓存中命中了哪些身份" ,
    从而投票得出本文件的内部身份 .
    **它是不可变的 , 故可被多个 File 并发只读** :
    它在备份开始前一次性取得 , 备份期间不再变化 ,
    故无论多少文件并发投票 , 结果都不受线程调度影响 .
    这一点至关重要 : 若各 File 直接读一个可变的缓存 ,
    则一个文件刚登记的身份会影响另一个文件的投票 , 投票结果将随线程调度而变 .
    原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
            直到本次备份结束后才统一由Version层更新缓存" .
    **它只是数据的搬运 , 不承担任何判定** :
    判定"命中了哪些身份"是 File 的投票机制的职责 ,
    本快照只提供"某个 chunk 哈希命中了哪些身份"这一事实 .
*/
/* 影射的数据 :
    chunk 哈希 -> 命中它的内部文件身份集合 . 这是快照的全部内容 ,
    也正是投票统计所需的全部内容 .
    版本引用关系不进快照 : 投票只关心身份归属 , 不关心某个 chunk 被哪些版本引用 .
*/
/* 拥有的状态 :
    无 . 不可变值对象 .
*/
/* 职责和边界 :
    1. 提供"某个 chunk 哈希命中了哪些内部文件身份"这一查询 .
    2. 边界 : 不触碰数据库 , 不触碰文件系统 , 不改写任何东西 .
    3. 边界 : 不判断 chunk 是否还有版本需要 , 那是表1 与 ChunkManager 的职责 .
    4. 边界 : 不做投票统计 , 那是 File 的投票机制的职责 .
*/
/* 一致性 :
    **本类是不可变的 , 故它没有竞写问题** —— 这正是它存在的全部理由 .
    一 , **它在构造时深拷贝输入** :
        源映射此后如何变化 , 都不影响本快照 ;
        集合亦被拷贝为不可变者 , 使并发只读安全 .
        这是"快照"二字的全部含义 .
    二 , **多个 File 并发只读它 , 结果与线程调度无关** :
        这条性质是"投票结果可复现"的前提 ;
        若各 File 直接读一个可变的缓存 ,
        一个文件刚登记的身份会影响另一个文件的投票 .
        原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
                直到本次备份结束后才统一由Version层更新缓存" .
    三 , **快照的内容是"某个时刻的事实" , 但它不承诺那个时刻** :
        它定格于窗口打开那一刻 ,
        而那一次刻本身与数据库中表2 的内容之间 ,
        可能已有一个极短的延迟 —— 那是装载缓存的固有代价 ,
        由"备份前先装载一次"来收窄 .
*/
public record ChunkCacheSnapshot(Map<String, Set<Long>> chunkToIntnlFileIds) {

    /* 职责实现 :
        构造一个缓存快照 .
    */
    /* 接口释意 :
        输入 chunk 哈希到内部文件身份集合的映射 .
    */
    /* 接口职责 :
        **深拷贝**输入的映射 , 使快照与源映射彻底断开 :
        源映射此后如何变化 , 都不影响本快照 .
        这是"快照"二字的全部含义 .
        集合亦被拷贝为不可变者 , 使并发只读安全 .
    */
    public ChunkCacheSnapshot {
        Map<String, Set<Long>> copy = new HashMap<>();
        if (chunkToIntnlFileIds != null) {
            for (Map.Entry<String, Set<Long>> entry : chunkToIntnlFileIds.entrySet()) {
                Set<Long> ids = entry.getValue() == null
                        ? Set.of()
                        : Set.copyOf(new HashSet<>(entry.getValue()));
                copy.put(entry.getKey(), ids);
            }
        }
        chunkToIntnlFileIds = Collections.unmodifiableMap(copy);
    }

    /* 职责实现 :
        查询某个 chunk 哈希命中了哪些内部文件身份 .
    */
    /* 接口释意 :
        输入 chunk 哈希 , 输出命中它的内部文件身份集合 .
    */
    /* 接口职责 :
        供 File 的投票机制统计命中 .
        未命中时返回空集 , 而不是 null , 使调用方无须判空 .
    */
    public Set<Long> identitiesOf(String chunkHash) {
        if (chunkHash == null) {
            return Set.of();
        }
        Set<Long> ids = chunkToIntnlFileIds.get(chunkHash);
        return ids == null ? Set.of() : ids;
    }

    /* 职责实现 :
        查询某个 chunk 哈希是否命中了至少一个内部文件身份 .
    */
    /* 接口释意 :
        输入 chunk 哈希 , 输出是否命中 .
    */
    /* 接口职责 :
        供 File 判断"这一块是仓库中的既有内容 , 可直接复用 , 无须重写" .
        这是切分过程中最高频的一次判断 , 故单列一个便捷接口 .
    */
    public boolean isHit(String chunkHash) {
        return !identitiesOf(chunkHash).isEmpty();
    }

}
