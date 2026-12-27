use std::sync::{Arc, Mutex};
use std::time::Duration;

use plugin_api::{Event, EventBus, EventBusExt};
use tokio::task::JoinHandle;

/// 合并高频事件，只周期性地把“最新值”发布到事件总线。
pub struct ProgressThrottler<T: Event> {
    bus: Arc<dyn EventBus>,
    latest: Arc<Mutex<Option<T>>>,
    interval: Duration,
}

impl<T: Event> ProgressThrottler<T> {
    pub fn new(bus: Arc<dyn EventBus>, interval: Duration) -> Self {
        Self {
            bus,
            latest: Arc::new(Mutex::new(None)),
            interval,
        }
    }

    /// 非阻塞覆盖最新值。真正发布发生在后台 flusher 的 tick 上。
    pub fn publish_latest(&self, value: T) {
        let mut guard = self.latest.lock().expect("throttle lock poisoned");
        *guard = Some(value);
    }

    /// 立即取出并发布当前最新值（如果有）。
    pub fn flush_now(&self) {
        let maybe = {
            let mut guard = self.latest.lock().expect("throttle lock poisoned");
            guard.take()
        };
        if let Some(value) = maybe {
            self.bus.as_ref().publish(value);
        }
    }

    /// 启动后台 flusher。返回的 JoinHandle 可通过 abort 停止。
    pub fn spawn_flusher(self: &Arc<Self>) -> JoinHandle<()> {
        let this = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(this.interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                ticker.tick().await;
                this.flush_now();
            }
        })
    }
}