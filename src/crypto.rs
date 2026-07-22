//! 加密原语:MD5
//!
//! `/auth` 时将 `md5(account + secret + timestamp)` 作为 `authKey`。
//! 现行协议下滑块校验 `checkImage` 为明文 JSON,无需 AES。

use md5::Digest;
use md5::Md5;

/// 对输入做 MD5,返回 32 位小写 hex
pub fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    let bytes = hasher.finalize();
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in &bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_known_value() {
        // 与 HAR 抓包一致: md5("testtest" + timeStamp) = authKey
        let h = md5_hex("testtest1784719652681");
        assert_eq!(h, "72bf684255a7fe4afc3b387090c5c881");
    }
}
