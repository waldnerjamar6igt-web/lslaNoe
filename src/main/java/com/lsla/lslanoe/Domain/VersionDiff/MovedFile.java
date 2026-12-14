package com.lsla.lslanoe.Domain.VersionDiff;

import com.lsla.lslanoe.Domain.RepoQueryEngine.FileVO;

import java.nio.file.Path;
import java.util.Objects;

/* 组件释意 :
    **一次"搬家"**:同一个历史内部身份 , 出现在两个不同的路径上 .
    它是 intnlFileId 带来的、按路径比对永远看不出来的那类变化 .
    原话 : "利用 备份软件独有的 intnlFileId 历史身份可以 实现 更加精确的 文件变化说明" .

    **为什么它必须单独成一条 , 而不能并进 FileDiff** :
    因为 FileDiff 是"一个路径上的结论" ,
    而搬家涉**两个路径** —— 前一版在 A , 后一版在 B .
    若硬塞进 FileDiff , 那条记录的 relativePath 该填哪个都说不通 .
*/
/* 影射的数据 :
    一 , **from / to** : 前一版与后一版的路径 .
    二 , **intnlFileId** : 搬家前后不变的那个身份 , 也是判定这次搬家的唯一依据 .
    三 , **contentChanged** : 搬家的同时内容是否也变了 .
        纯改名 ( false ) 与"改名的同时改了内容" ( true ) 是两件不同的事 .
    四 , **before / after** : 两侧的完整 FileVO , 供呈现时取用 ( 大小 , 属性等 ) .
*/
/* 拥有的状态 :
    全部字段都是 final 的 record 分量 .
*/
/* 职责和边界 :
    1. 只承载数据 .
    2. 边界 : **不推断"为什么搬"** ; 也不合并目录级搬家 ( 那见 MovedFolder ) .
*/
/* 一致性 :
    竞写 : 不存在 ( 不可变 ) .
    原子性 : 构造一次即成定格 .
*/
public record MovedFile(
        Path from,
        Path to,
        Long intnlFileId,
        boolean contentChanged,
        FileVO before,
        FileVO after) {

    public MovedFile {
        Objects.requireNonNull(from, "from");
        Objects.requireNonNull(to, "to");
        Objects.requireNonNull(intnlFileId, "intnlFileId");
        Objects.requireNonNull(before, "before");
        Objects.requireNonNull(after, "after");
    }
}
