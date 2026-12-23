//! 时间类型：对应原 Java 的 java.time.Instant / Duration。

pub use chrono::{DateTime, Utc};

/* 组件释意 :
    Instant 对应 java.time.Instant —— 一个 UTC 时刻。
    Duration 对应 java.time.Duration 的常用部分（非负时间跨度）。
*/
pub type instant = DateTime<Utc>;
pub type duration = std::time::Duration;

/* 当前时刻，对应 Instant.now()。 */
pub fn now() -> instant {
    Utc::now()
}

/* 纪元时刻，对应 Instant.EPOCH。 */
pub fn epoch() -> instant {
    DateTime::from_timestamp(0, 0).expect("epoch 合法")
}

/* 由秒级时间戳构造，对应 Instant.ofEpochSecond(secs)。 */
pub fn fromEpochSecond(secs: i64) -> instant {
    DateTime::from_timestamp(secs, 0).expect("时间戳合法")
}

/* 由 SystemTime 转成 Instant。 */
pub fn fromSystemTime(t: std::time::SystemTime) -> instant {
    DateTime::<Utc>::from(t)
}

/* 转回 SystemTime，供文件时间设置使用。 */
pub fn toSystemTime(i: instant) -> std::time::SystemTime {
    i.into()
}

/* 解析 RFC3339 文本，对应 Instant.parse。 */
pub fn parseRfc3339(s: &str) -> instant {
    DateTime::parse_from_rfc3339(s)
        .expect("非法 RFC3339 时刻")
        .with_timezone(&Utc)
}

/* 对应 Java Instant.to_string()：ISO-8601，UTC 以 Z 结尾。 */
pub fn instantToString(i: instant) -> String {
    i.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

/* 按系统时区排成 yyyy-MM-dd HH:mm:ss，对应 QueryFormatter 的 DateTimeFormatter。 */
pub fn formatLocal(i: instant) -> String {
    use chrono::Local;
    i.with_timezone(&Local)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}
