package com.lsla.lslanoe.Domain.VersionDiff;

import java.util.List;
import java.util.Objects;

/* 组件释意 :
    一个文件**内容**的变化明细 .
    它的判据是 chunk 顺序表 —— **入参 VO 给出的那张指纹** :
    两张表逐项相同 , 即视为内容相同 ( 同一份内容切两次得到同一张清单 ) ;
    两张表若不同 , 还能说出**差在哪些块上** .
    **它不读字节 , 也不对"怎么切"提任何要求** :
    切分怎么来 , 是备份时的事 ; 本记录只陈述"两张表怎么样" .
    原话 : "利用现有的数据 VersionVO ... 可以实现 更加精确的 文件变化说明" .
*/
/* 影射的数据 :
    一 , **equal** : 前后两张块清单是否逐项相同 ( 且本轮可验证 ) .
        **它不等于"我比对过字节"** : 值对象里没有字节 ;
        语义是"内容指纹一致" . 若某一侧没装内容 , 本值取 false
        ( 不可验证时不得声称未变 ) , 具体见 VersionDiff.notes .
    二 , **sizeChanged / sizeBefore / sizeAfter** : 大小是否变 / 前后值 .
        **它与 equal 不总是一致的方向** :
        内容可以变而大小不变 ( 等长改写 ) , 也可以变且变大小 ;
        故两者分开报 , 不互相推导 .
    三 , **chunksBefore / chunksAfter** : 前后切出的块数 .
    四 , **sharedChunks / onlyInBefore / onlyInAfter** : 前后两张表的集合运算结果 ,
        即"复用了几块 , 丢了几块 , 新写了几块" —— 这是空间账 .
    五 , **changedChunkCount** : 按下标逐位比对 , 值不同的位置个数 .
        它衡量"改动是局部的还是全局重排" :
        局部改写的文件 , changedChunkCount 远小于 onlyInAfter 。
    六 , **firstChangedChunkIndexes** : 前若干个不同位置的下标 ( 有上限 , 免得列表过长 ) .
        用来回答"改在文件的哪一段" .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 , 构造后不可变 .
*/
/* 职责和边界 :
    1. 只承载数据 . 计算全在 VersionDiffEngine .
    2. **不谎报精度** : 它只到"块"这一层 , 报不了字节偏移 ;
       块内改了哪几个字节 , 光凭哈希看不出来 .
    3. 边界 : 不解释业务 , 不格式化 .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record ContentChange(
        boolean equal,
        boolean sizeChanged,
        long sizeBefore,
        long sizeAfter,
        int chunksBefore,
        int chunksAfter,
        int sharedChunks,
        int onlyInBefore,
        int onlyInAfter,
        int changedChunkCount,
        List<Integer> firstChangedChunkIndexes) {

    public ContentChange {
        Objects.requireNonNull(firstChangedChunkIndexes, "firstChangedChunkIndexes");
        firstChangedChunkIndexes = List.copyOf(firstChangedChunkIndexes);
    }
}
