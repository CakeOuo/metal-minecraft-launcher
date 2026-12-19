use std::sync::Arc;

use plugin_api::{ErasedEvent, Event, EventBus, EventBusExt};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

/// 并行广播的显式入口。
///
/// 内部仍然走 EventBus::publish，因此每个订阅者会被 TokioEventBus
/// 独立 spawn 到 task 中，互不阻塞。
pub struct ParallelDispatcher<'a> {
    bus: &'a dyn EventBus,
}

impl<'a> ParallelDispatcher<'a> {
    pub fn new(bus: &'a dyn EventBus) -> Self {
        Self { bus }
    }

    pub fn emit<E: Event>(&self, event: E) {
        self.bus.publish(event);
    }

    pub fn emit_erased(&self, event: ErasedEvent) {
        self.bus.publish_erased(event);
    }

    /// 批量发布：每个事件内部仍是并行 fanout，事件之间按顺序提交。
    pub fn emit_batch<E: Event>(&self, events: impl IntoIterator<Item = E>) {
        for event in events {
            self.bus.publish(event);
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FanoutReport {
    pub completed: usize,
    pub failed: usize,
}

/// 直接对一组 handler 做受控并发 fanout。
///
/// 与 EventBus 的订阅表无关，handler 由调用方显式传入，
/// 适合测试、结果聚合或需要限制并发数的场景。
pub async fn fanout<E, H>(
    event: Arc<E>,
    handlers: impl IntoIterator<Item = H>,
    max_concurrency: usize,
) -> FanoutReport
where
    E: Event,
    H: Fn(Arc<E>) + Send + Sync + 'static,
{
    let semaphore = Arc::new(Semaphore::new(max_concurrency.max(1)));
    let mut set = JoinSet::new();

    for handler in handlers {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .expect("semaphore closed");
        let event = Arc::clone(&event);
        set.spawn(async move {
            let _permit = permit;
            handler(event);
        });
    }

    let mut report = FanoutReport::default();
    while let Some(res) = set.join_next().await {
        match res {
            Ok(()) => report.completed += 1,
            Err(err) => {
                tracing::error!(?err, "parallel fanout task failed");
                report.failed += 1;
            }
        }
    }

    report
}