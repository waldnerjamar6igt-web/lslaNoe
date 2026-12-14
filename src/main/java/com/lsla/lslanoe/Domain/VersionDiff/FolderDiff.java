package com.lsla.lslanoe.Domain.VersionDiff;

import com.lsla.lslanoe.Domain.RepoQueryEngine.FolderNodeVO;

import java.nio.file.Path;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    **一个目录在两版之间的结论** .
    与 FileDiff 一样是"一个路径上的结论" , 但目录侧**没有身份** :
    FolderStructure 里没有 intnlFileId 一类跨版本稳定的标识 ,
    故目录的增删改只能按路径比对 , 目录的"搬家"只能靠它下面的文件推断 .
*/
/* 影射的数据 :
    一 , **relativePath** : 该目录的路径 ( 根节点是空路径 ) .
    二 , **kind** : 增 / 删 / 属性变 / 未变 , 见 FolderChangeKind .
    三 , **before / after** : 两侧的节点快照 ; 只有一侧存在时另一侧为 null .
    四 , **metadata** : 属性差异 ( 权限 / 属主 / 属组 / 修改时刻 ) .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 .
    2. 边界 : **只报该目录自身这一层** ; 子目录各自成条 ,
       故整棵树的差异是这些条目的集合 , 不层层嵌套 .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record FolderDiff(
        Path relativePath,
        FolderChangeKind kind,
        FolderNodeVO before,
        FolderNodeVO after,
        List<MetadataChange> metadata) {

    public FolderDiff {
        Objects.requireNonNull(relativePath, "relativePath");
        Objects.requireNonNull(kind, "kind");
        metadata = metadata == null ? List.of() : List.copyOf(metadata);
    }

    /* 组件释意 :
        一个目录节点的变化种类 .
    */
    /* 职责和边界 :
        1. 只有四种 ; **目录没有"身份被顶替"这一说** ,
           因为目录本就没有身份 .
    */
    /* 一致性 :
        竞写 : 不涉及 ( 枚举常量 ) .
        原子性 : 不涉及 .
    */
    public enum FolderChangeKind {

        /* 只在前一版存在 : 该目录被删掉了 . */
        REMOVED,

        /* 只在后一版存在 : 新建了该目录 . */
        ADDED,

        /* 两版同一路径 , 目录属性 ( 权限 / 属主 / 属组 / 修改时刻 ) 有变 . */
        METADATA_CHANGED,

        /* 两版同一路径 , 属性也没变 . */
        UNCHANGED
    }
}
