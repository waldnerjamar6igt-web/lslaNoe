package com.lsla.lslanoe.Domain.VersionDiffEngine;

import java.util.Objects;

/* 组件释意 :
    一个文件在**某一项属性**上的变化 . 只带前后两个值 , 不带判定 .
    原话 : "将 两个 版本的 全部差别 直观的展示出来" .
*/
/* 影射的数据 :
    一 , **field** : 变化的是哪一项 ( 字段名 , 用固定字符串 , 见 VersionDiffEngine ) .
    二 , **before / after** : 该项在前一版 / 后一版里的值 , 已转成字符串 .
*/
/* 拥有的状态 :
    两个 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 .
    2. **它不解释"为什么变"** : 只陈述前后值 .
    3. **after 为 null 表示该属性在后者中不存在** ( 例如源文件不再有该属性 ) .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record MetadataChange(String field, String before, String after) {

    public MetadataChange {
        Objects.requireNonNull(field, "field");
    }
}
