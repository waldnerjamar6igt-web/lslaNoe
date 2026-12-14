package com.lsla.lslanoe.domain.versionDiffEngine;

import com.lsla.lslanoe.applicationService.queryService.FolderNodeVO;

import java.nio.file.Path;
import java.util.Objects;

/* 组件释意 :
    **一个文件夹在两版之间的结论 —— 只有"有"与"没有"两种** .
    原话 : "在 cmpDiff 不应该管文件夹的迁移和任何变化 ,
            如果 文件夹 路径 和 名称 直接对不上 , 就认为文件夹直接被删除了 ,
            如果 较新的 version 中出现了 之前 version 不存在的 文件夹路径 , 就直接表明 是新增" .

    故本记录**只有两种取值** : 新增 与 删除 .
    两版都存在的目录 , 不出记录 , 也不比较它的修改时刻 / 权限 / 属主 ——
    那些在文件夹身上不作为"差异"呈现 .
    **目录改名 / 换位置也不判** :
    按路径对不上就是删 , 新路径出现就是增 ;
    要判"这个目录搬了家" , 就得靠它下面文件的身份去推断 ,
    那是**推断**而非目录自身的事实 , 故不做 .
*/
/* 影射的数据 :
    一 , **path** : 该目录的路径 ( 根是空路径 ; 根两版都有 , 故永远不出记录 ) .
    二 , **kind** : ADDED 或 REMOVED .
    三 , **node** : 该侧的快照 ( 新增取后一版 , 删除取前一版 ) ;
        留一份是为了呈现时能取到它的属性 , 但属性本身**不参与判定** .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 .
    2. **不比较属性** : 目录的权限 / 属主 / 修改时刻变了 , 不属于本用例呈现的差异 .
    3. 边界 : 不含"移动", 不含"未变" .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record FolderDiff(
        Path path,
        FolderChangeKind kind,
        FolderNodeVO node) {

    public FolderDiff {
        Objects.requireNonNull(path, "path");
        Objects.requireNonNull(kind, "kind");
        Objects.requireNonNull(node, "node");
    }

    /* 组件释意 :
        一个文件夹的变化 , 只有两种 .
    */
    /* 职责和边界 :
        1. 按路径判 : 对不上即删 , 新出现即增 .
        2. 边界 : 没有"改名"与"移动"这两种 —— 见 FolderDiff 的说明 .
    */
    /* 一致性 :
        竞写 : 不涉及 ( 枚举常量 ) .
        原子性 : 不涉及 .
    */
    public enum FolderChangeKind {

        /* 只在后一版存在 : 新建了该路径 . */
        ADDED,

        /* 只在前一版存在 : 该路径没有了 . */
        REMOVED
    }
}
