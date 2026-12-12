package com.lsla.lslanoe.Domain.repository.common.chunk;

/* 组件释意 :
    chunk 内容哈希的计算 .
    这是一个**无状态的静态工具类** : 它不持有任何数据 ,
    只提供"给一段字节 , 算出它的 chunk 哈希"这一个纯函数 .
    **它为何独立于 File** :
    哈希是"chunk 是什么"这件事 , 与"一个文件如何被切分"是两件事 ;
    且它被写入侧 ( 切分时 ) 与校验侧共同需要 ,
    故与切分机制解耦 , 单独成一处 .
    原话 : "切分和投票的机制可以做成File的静态函数方法" ;
           "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
*/
/* 影射的数据 :
    无 . 只持有静态方法 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 计算一段字节的 SHA-256 摘要 , 作为该 chunk 的哈希 .
    2. 边界 : 不触碰文件系统 , 不触碰数据库 , 不认识 chunk 引用关系 .
    3. 边界 : 不负责寻找切点 . 边界检测与内容哈希是两回事 :
       前者回答"在哪里切" , 后者回答"这块叫什么" .
*/
public final class ChunkHashes {

    private ChunkHashes() {
    }

    /* 职责实现 :
        计算一段字节的 SHA-256 摘要 .
    */
    /* 接口释意 :
        输入字节数组 , 输出其十六进制摘要 .
    */
    /* 接口职责 :
        供切分时为每一块算出其身份 .
        **摘要相同即内容相同** , 这正是跨版本去重得以成立的前提 :
        同一份内容无论切多少次 , 都算出同一个哈希 ,
        从而在 chunk 仓库中指向同一份数据 .
    */
    /* 一致性 :
        竞写 : 无 . 它是纯函数 , 不读共享状态 , 不产生副作用 .
        原子性 : 不涉及 . 本接口不触及任何数据 .
    */
    public static String sha256(byte[] content) {
        try {
            java.security.MessageDigest digest = java.security.MessageDigest.getInstance("SHA-256");
            byte[] raw = digest.digest(content);
            StringBuilder hex = new StringBuilder(raw.length * 2);
            for (byte b : raw) {
                hex.append(Character.forDigit((b >> 4) & 0xF, 16));
                hex.append(Character.forDigit(b & 0xF, 16));
            }
            return hex.toString();
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 不可用", e);
        }
    }

}
