package com.lsla.lslanoe.Domain.VersionDiff;

import java.nio.file.Path;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    **一次目录级的搬家** : 某棵子树整体换了位置 .
    目录本身没有身份 , 故这条结论**是推断出来的** :
    若目录 R 在前一版里的全部文件 , 其内部身份恰好就是目录 N 在后一版里的全部文件身份 ,
    且两边都不为空 , 则判定"R 整体搬到了 N" .
    原话 : "利用 备份软件独有的 intnlFileId 历史身份 ... 更加精确" .

    **它是 offer , 不是 verdict** :
    它被放在 VersionDiff 的单独一栏里 , 且不会吞掉逐个文件的 MovedFile ——
    调用方若觉得推断太激进 , 可以只信文件级结论 .
*/
/* 影射的数据 :
    一 , **from / to** : 前一版与后一版的目录路径 .
    二 , **fileCount** : 该子树下的文件数 .
    三 , **intnlFileIds** : 支撑这次推断的那些身份 ( 已排序 ) .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 .
    2. 边界 : **只在身份集合完全相等时成立** ——
       部分相同不算搬家 ( 那可能只是删了几个文件 ) .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record MovedFolder(
        Path from,
        Path to,
        int fileCount,
        List<Long> intnlFileIds) {

    public MovedFolder {
        Objects.requireNonNull(from, "from");
        Objects.requireNonNull(to, "to");
        intnlFileIds = intnlFileIds == null ? List.of() : List.copyOf(intnlFileIds);
    }
}
