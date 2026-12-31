use std::any::{Any, TypeId};
use std::sync::Arc;

/// 擦除后的事件负载：底层是 Arc<E>，可低成本克隆给多个订阅者。
pub trait Event: Any + Send + Sync + 'static {}
impl<T: Any + Send + Sync + 'static> Event for T {}

/// 事件分发语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchMode {
    /// 所有订阅者独立并行处理，互不阻塞。
    Parallel,
    /// 串行/瀑布流：前一个处理结果影响后一个（后续由总线实现支持）。
    Waterfall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscriptionToken(pub u64);

pub type ErasedEvent = Arc<dyn Any + Send + Sync>;

/// 擦除后的事件处理器。
pub trait EventHandler: Send + Sync {
    fn handle(&self, event: ErasedEvent);
}

impl<F> EventHandler for F
where
    F: Fn(ErasedEvent) + Send + Sync,
{
    fn handle(&self, event: ErasedEvent) {
        self(event);
    }
}

/// 对象安全的事件总线契约，插件只通过它访问总线。
pub trait EventBus: Send + Sync {
    fn publish_erased(&self, event: ErasedEvent);

    fn subscribe_erased(
        &self,
        event_type: TypeId,
        handler: Arc<dyn EventHandler>,
    ) -> SubscriptionToken;

    fn unsubscribe(&self, token: SubscriptionToken);
}

pub trait EventBusExt: EventBus {
    fn publish<E: Event>(&self, event: E) {
        let erased: ErasedEvent = Arc::new(event);
        self.publish_erased(erased);
    }

    fn subscribe<E: Event, H>(&self, handler: H) -> SubscriptionToken
    where
        H: Fn(Arc<E>) + Send + Sync + 'static,
    {
        let wrapped = move |erased: ErasedEvent| {
            if let Ok(ev) = erased.downcast::<E>() {
                handler(ev);
            }
        };
        let handler: Arc<dyn EventHandler> = Arc::new(wrapped);
        self.subscribe_erased(TypeId::of::<E>(), handler)
    }
}

impl<T: EventBus + ?Sized> EventBusExt for T {}