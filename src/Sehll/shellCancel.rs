use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/* 跨线程共享的协作式中断令牌。
内嵌调用方可在另一线程调用 cancel，执行器会在列表项与管道阶段之间响应。 */
#[derive(Debug, Clone, Default)]
pub struct shellCancelToken {
    flag: Arc<AtomicBool>,
}

impl shellCancelToken {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /* 请求中断当前执行。 */
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    /* 清除中断标记，准备下一次执行。 */
    pub fn reset(&self) {
        self.flag.store(false, Ordering::SeqCst);
    }

    /* 是否已请求中断。 */
    pub fn isCancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}
