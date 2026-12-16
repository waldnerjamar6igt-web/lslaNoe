// chunk 内容哈希工具。
// chunkHashes::sha256 对 chunk 字节计算 SHA-256 十六进制字符串。
// 纯函数工具，不访问存储端口，不持有状态。

use sha2::{Digest, Sha256};

/* 组件释意 :
    chunk 内容哈希的计算。
    这是一个**无状态的静态工具**：它不持有任何数据，
    只提供"给一段字节，算出它的 chunk 哈希"这一个纯函数。
*/
pub struct chunkHashes;

impl chunkHashes {
    /* 职责实现 :
        计算一段字节的 SHA-256 摘要。
        摘要相同即内容相同 —— 这正是跨版本去重得以成立的前提。
    */
    pub fn sha256(content: &[u8]) -> String {
        let digest = Sha256::digest(content);
        let mut hex = String::with_capacity(digest.len() * 2);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(hex, "{:02x}", b);
        }
        hex
    }
}
