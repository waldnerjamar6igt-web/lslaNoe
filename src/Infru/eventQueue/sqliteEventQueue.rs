use std::path::Path;

use apalis_sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions, SqliteStorage};

use crate::error::{error, result};

// 组件释意 :
//    基于 apalis-sqlite 的队列后端装配点 .
//    它只持有一个 SQLite 连接池 , 完成 apalis 队列表结构的初始化 ,
//    并向调用方提供泛型后端 ; 不注册 worker , 不投递任务 , 不解释任务载荷 .
//
// 依赖与冲突处理 :
//    本项目的 rusqlite 0.43 与 apalis-sqlite 1.2 的 sqlx 0.9.1
//    共用同一个 libsqlite3-sys 0.40 , 避免两个 crate 同时链接 sqlite3 .
//    因此这里不直接依赖 sqlx , 只使用 apalis-sqlite 重新导出的类型 .
#[derive(Clone)]
pub struct sqliteEventQueue {
    pool: SqlitePool,
}

impl sqliteEventQueue {
    // 接口职责 :
    //    打开指定路径的 SQLite 数据库 , 建好 apalis 队列表后返回装配点 .
    //    不创建业务表 , 不启动 worker .
    pub async fn open(path: &Path) -> result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .map_err(|e| error::db(format!("打开事件队列数据库失败: {e}")))?;
        SqliteStorage::setup(&pool)
            .await
            .map_err(|e| error::db(format!("初始化事件队列表失败: {e}")))?;
        Ok(Self { pool })
    }

    // 接口职责 :
    //    用内存数据库构造装配点 , 供测试使用 .
    pub async fn inMemory() -> result<Self> {
        let pool = SqlitePool::connect(":memory:")
            .await
            .map_err(|e| error::db(format!("打开内存事件队列失败: {e}")))?;
        SqliteStorage::setup(&pool)
            .await
            .map_err(|e| error::db(format!("初始化内存事件队列表失败: {e}")))?;
        Ok(Self { pool })
    }

    // 接口职责 :
    //    暴露连接池引用 , 供上层在需要时做只读查询或事务装配 .
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    // 接口职责 :
    //    给出 apalis 的 SQLite 后端 ; 上层用它装配 worker 或投递任务 .
    //    这里不绑定具体任务类型 , 也不触发任何业务行为 .
    pub fn storage<T>(&self) -> SqliteStorage<T> {
        SqliteStorage::new(&self.pool)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rusqlite::Connection;

    use super::*;

    #[tokio::test]
    async fn open_creates_apalis_schema_on_file_database() {
        let path = std::env::temp_dir().join(format!(
            "lslaNoe-event-queue-{}-{}.sqlite3",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let queue = sqliteEventQueue::open(&path).await.unwrap();
        let _ = queue.storage::<Vec<u8>>();

        let conn = Connection::open(&path).unwrap();
        let table: String = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'Jobs'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table, "Jobs");

        drop(conn);
        drop(queue);
        fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn in_memory_queue_is_independent() {
        let queue = sqliteEventQueue::inMemory().await.unwrap();
        let _ = queue.storage::<Vec<u8>>();
    }
}
