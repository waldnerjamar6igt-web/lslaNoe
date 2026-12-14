package com.lsla.lslanoe.Domain.VersionDiff;

import com.lsla.lslanoe.Domain.RepoQueryEngine.VersionVO;

import java.util.List;
import java.util.Objects;

/* 组件释意 :
    **一次版本对比的全部产出** .
    它把"两版之间到底差在哪"分作四栏 , 每栏口径不同 , 互不重叠 :
        一 , **files** —— 按路径口径 : 每个路径上发生了什么 ( 增 / 删 / 内容变 / 属性变 / 未变 / 身份被顶替 ) ;
        二 , **moves** —— 按身份口径 : 同一个 intnlFileId 换了位置 ( 按路径永远看不出来 ) ;
        三 , **folders** —— 目录自身的增删与属性变化 ;
        四 , **movedFolders** —— 由文件身份**推断**出的整体目录搬家 .
    外加两笔总账 : summary ( 条数与字节 ) 与 chunkDelta ( 块层面的空间账 ) .

    **四栏为什么必须分开** :
    "同一个文件换了位置" 与 "两个文件各删各增" 在路径视角下长得一模一样 ,
    只有靠 intnlFileId 才分得开 .
    若把搬家硬塞进 files 那一栏 , 一条记录就得同时指两个路径 , 语义立刻塌掉 .
    故**路径口径归 files / folders , 身份口径归 moves / movedFolders** ,
    两边各自说得清 .
*/
/* 影射的数据 :
    一 , **repoId** : 两版共属的 repo ( 对比要求同仓 , 见 VersionDiffEngine ) .
    二 , **before / after** : 参与对比的两份 VersionVO , 原样留一份供调用方取用 .
    三 , **summary / chunkDelta** : 两笔总账 .
    四 , **files / moves / folders / movedFolders** : 四栏明细 .
    五 , **notes** : **对比过程中退化或存疑之处** , 一句话一条 .
        例如"某一侧缺少历史身份 , 搬家判定未生效" ;
             "某个身份被多个路径复用 , 搬家只是就近配对" .
        它存在的理由 : 让"看不出来的差别"不被静悄悄地当成"没有差别" .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 . 计算全在 VersionDiffEngine .
    2. **列表次序是确定的** : 一律按路径排序 , 便于稳定呈现与测试 .
    3. 边界 : 不格式化 , 不输出 , 不写库 , 不改任何一版 .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 ;
           但两份 VO 是两次查询的结果 , 未必同一瞬间 ( 见 VersionVO 的一致性 ) .
*/
public record VersionDiff(
        Long repoId,
        VersionVO before,
        VersionVO after,
        DiffSummary summary,
        ChunkDelta chunkDelta,
        List<FileDiff> files,
        List<MovedFile> moves,
        List<FolderDiff> folders,
        List<MovedFolder> movedFolders,
        List<String> notes) {

    public VersionDiff {
        Objects.requireNonNull(repoId, "repoId");
        Objects.requireNonNull(before, "before");
        Objects.requireNonNull(after, "after");
        Objects.requireNonNull(summary, "summary");
        Objects.requireNonNull(chunkDelta, "chunkDelta");
        files = files == null ? List.of() : List.copyOf(files);
        moves = moves == null ? List.of() : List.copyOf(moves);
        folders = folders == null ? List.of() : List.copyOf(folders);
        movedFolders = movedFolders == null ? List.of() : List.copyOf(movedFolders);
        notes = notes == null ? List.of() : List.copyOf(notes);
    }
}
