package com.lsla.lslanoe.Domain.VersionDiff;

import com.lsla.lslanoe.Domain.RepoQueryEngine.FileVO;

import java.nio.file.Path;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    **一个文件在两版之间的结论** .
    它是 cmpDiff 的主要产出 : 一个路径上发生了什么 , 一句话说得清 ,
    且这句话用上了 intnlFileId —— 光是"这个路径的文件变了"是不够的 ,
    真正要说清的是"**是不是同一个文件的后来者**" .
*/
/* 影射的数据 :
    一 , **relativePath** : 该结论所在的路径 ( 出现在哪一版就在哪一版 ) .
    二 , **kind** : 结论的种类 , 见 ChangeKind .
    三 , **intnlFileId** : 参与判断的历史内部身份 ; 无法判定时为 null .
    四 , **before / after** : 该路径在前 / 后一版的 FileVO ;
        只有一侧存在时 , 另一侧为 null .
    五 , **content** : 内容差异明细 ; 两侧都存在时才有 , 否则为 null .
    六 , **metadata** : 属性差异列表 ; 两侧都存在时才有 , 否则为空 .
    七 , **explanation** : 一句中文结论 , 直接把"这是什么变化"说出来 .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 , 构造后不可变 .
*/
/* 职责和边界 :
    1. 只承载数据 . 判定与措辞全在 VersionDiffEngine .
    2. **explanation 与 kind 不重复** : kind 是机器可判的枚举 ,
       explanation 是给人看的一句话 ; 两者由同一处事实产生 , 不会互相矛盾 .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record FileDiff(
        Path relativePath,
        ChangeKind kind,
        Long intnlFileId,
        FileVO before,
        FileVO after,
        ContentChange content,
        List<MetadataChange> metadata,
        String explanation) {

    public FileDiff {
        Objects.requireNonNull(relativePath, "relativePath");
        Objects.requireNonNull(kind, "kind");
        Objects.requireNonNull(explanation, "explanation");
        metadata = metadata == null ? List.of() : List.copyOf(metadata);
    }

    /* 组件释意 :
        一个路径上的变化种类 .
        **六个种类 , 其中 REPLACED_IDENTITY 要靠入参提供的身份字段才分得出** :
        它表示"路径没变 , 但站在这个路径上的已经不是同一个文件" .
        身份字段缺失时 , 本种类不会被判出 ( 见 VersionDiffEngine ) .
    */
    /* 职责和边界 :
        1. 每个值只回答"这是什么变化" , 不含程度与原因 .
        2. **ADDED / REMOVED 按路径口径** :
           若某个"新增"其实是老文件换了位置 , 它不会被记成 ADDED ,
           而是记成 MOVED ( 见 MovedFile ) .
    */
    /* 一致性 :
        竞写 : 不涉及 ( 枚举常量 ) .
        原子性 : 不涉及 .
    */
    public enum ChangeKind {

        /* 只在前一版存在 —— 被删掉了 ( 且它的身份没有在后者里出现 ) . */
        REMOVED,

        /* 只在后一版存在 —— 是新出现的文件 ( 它的身份在前一版里没出现过 ) . */
        ADDED,

        /* 两版同一路径 , 同一历史身份 , **内容变了** :
           这是最典型的"同一个文件被改写" . */
        CONTENT_CHANGED,

        /* 两版同一路径 , 同一历史身份 , **内容一模一样 , 只有属性变了** :
           权限 / 属主 / 属组 / 修改时刻 . */
        METADATA_CHANGED,

        /* 两版同一路径 , 同一历史身份 , 内容与属性**都没变** . */
        UNCHANGED,

        /* 两版同一路径 , **历史身份不同** :
           站在这个路径上的已经是另一个文件了 ( 删一个再建一个 , 或从别处搬来顶替 ) .
           它可能连内容都不一样 , 也可能内容完全相同 ( 复制过来的 ) ——
           故本种类**不断言内容是否变化** , 内容差异另见 content 字段 . */
        REPLACED_IDENTITY
    }
}
