package com.lsla.lslanoe.Domain.repository.metainfo;

import org.junit.jupiter.api.Test;

import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;

/* 组件释意 :
    验证**文件历史身份识别的判据本身** : voteOutIntnlFileId .
    判据是"某个历史身份命中的块数 , 严格超过本文件块总数的一半" .
    这一条判错的后果很具体 :
        判宽了 , 两个不相干的文件会被认成"同一文件的演进" , 历史身份失去意义 ;
        判严了 , 同一文件的每次小改都会被当成新文件 , 身份识别永远接不上 .
*/
/* 一致性 :
    纯函数 , 无状态 , 不涉及并发 .
*/
class FileIdentityVoteTest {

    private static final Long FILE_ID = 900L;
    private static final Long OLD_IDENTITY = 42L;

    /* 职责实现 :
        验证"多数块命中同一旧身份"时 , 沿用该身份 —— 这是演进被认出的正例 .
    */
    @Test
    void 多数块命中旧身份时沿用旧身份() {
        List<String> chunks = List.of("a", "b", "c", "d");

        assertEquals(OLD_IDENTITY,
                File.voteOutIntnlFileId(chunks, FILE_ID,
                        List.of(OLD_IDENTITY, OLD_IDENTITY, OLD_IDENTITY)));
    }

    /* 职责实现 :
        验证阈值是**严格大于 50%** : 恰好一半不沿用 .
    */
    /* 接口职责 :
        原话写的是 "> 50 %" , 不是 ">= 50 %" .
        2 / 4 恰好一半 , 不该被认成演进 —— 否则两个各占一半的来源谁也算不清 .
    */
    @Test
    void 恰好一半不沿用() {
        assertEquals(FILE_ID,
                File.voteOutIntnlFileId(List.of("a", "b", "c", "d"), FILE_ID,
                        List.of(OLD_IDENTITY, OLD_IDENTITY)));
    }

    /* 职责实现 :
        验证在多个候选身份之间取票数最高者 .
    */
    @Test
    void 多候选时取最高票() {
        Long other = 77L;

        assertEquals(OLD_IDENTITY,
                File.voteOutIntnlFileId(List.of("a", "b", "c", "d"), FILE_ID,
                        List.of(OLD_IDENTITY, OLD_IDENTITY, OLD_IDENTITY, other)));
    }

    /* 职责实现 :
        验证一块也没命中时 , 取自身的 fileId —— 全新文件 .
    */
    @Test
    void 无命中则为全新文件() {
        assertEquals(FILE_ID, File.voteOutIntnlFileId(List.of("a", "b"), FILE_ID, List.of()));
    }

    /* 职责实现 :
        验证空文件无票可投 , 取自身 fileId .
    */
    @Test
    void 空文件取自身身份() {
        assertEquals(FILE_ID,
                File.voteOutIntnlFileId(List.of(), FILE_ID, List.of(OLD_IDENTITY)));
    }

    /* 职责实现 :
        验证阈值的口径可被外部读到 , 且就是 0.5 .
    */
    @Test
    void 阈值是0点5() {
        assertEquals(0.5, File.evolutionThreshold());
    }
}
