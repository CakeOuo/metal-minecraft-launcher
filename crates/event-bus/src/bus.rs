use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use plugin_api::{ErasedEvent, EventBus, EventHandler, SubscriptionToken};
use tokio::runtime::Handle;

struct SubscriberEntry {
    token: SubscriptionToken,
    handler: Arc<dyn EventHandler>,
}

/// 基于 tokio 的类型擦除事件总线。
///
/// - 按 TypeId 分组订阅者
/// - publish 时把每个 handler 放到独立 tokio task 中执行，不阻塞发布者
/// - 不在 tokio 运行时上下文中时，降级为同步派发并记录 warn
pub struct TokioEventBus {
    next_token: AtomicU64,
    subscribers: RwLock<HashMap<TypeId, Vec<SubscriberEntry>>>,
    token_index: RwLock<HashMap<SubscriptionToken, TypeId>>,
}

impl TokioEventBus {
    pub fn new() -> Self {
        Self {
            next_token: AtomicU64::new(1),
            subscribers: RwLock::new(HashMap::new()),
            token_index: RwLock::new(HashMap::new()),
        }
    }

    fn next_token(&self) -> SubscriptionToken {
        SubscriptionToken(self.next_token.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for TokioEventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus for TokioEventBus {
    fn publish_erased(&self, event: ErasedEvent) {
        // 读取底层具体类型的 TypeId
        let type_id = event.as_ref().type_id();

        let handlers: Vec<Arc<dyn EventHandler>> = {
            let map = self
                .subscribers
                .read()
                .expect("event bus subscribers lock poisoned");
            match map.get(&type_id) {
                Some(list) if !list.is_empty() => {
                    list.iter().map(|entry| Arc::clone(&entry.handler)).collect()
                }
                _ => return,
            }
        };

        if let Ok(handle) = Handle::try_current() {
            for handler in handlers {
                let event = Arc::clone(&event);
                handle.spawn(async move {
                    handler.handle(event);
                });
            }
        } else {
            // 没有 tokio 上下文时不能 spawn，直接同步派发，避免 panic
            tracing::warn!(
                "publish_erased called outside tokio runtime; dispatching synchronously"
            );
            for handler in handlers {
                handler.handle(Arc::clone(&event));
            }
        }
    }

    fn subscribe_erased(
        &self,
        event_type: TypeId,
        handler: Arc<dyn EventHandler>,
    ) -> SubscriptionToken {
        let token = self.next_token();

        {
            let mut map = self
                .subscribers
                .write()
                .expect("event bus subscribers lock poisoned");
            map.entry(event_type)
                .or_default()
                .push(SubscriberEntry { token, handler });
        }

        {
            let mut index = self
                .token_index
                .write()
                .expect("event bus token_index lock poisoned");
            index.insert(token, event_type);
        }

        token
    }

    fn unsubscribe(&self, token: SubscriptionToken) {
        let type_id = {
            let mut index = self
                .token_index
                .write()
                .expect("event bus token_index lock poisoned");
            index.remove(&token)
        };

        let Some(type_id) = type_id else {
            return;
        };

        let mut map = self
            .subscribers
            .write()
            .expect("event bus subscribers lock poisoned");

        if let Some(list) = map.get_mut(&type_id) {
            list.retain(|entry| entry.token != token);
            if list.is_empty() {
                map.remove(&type_id);
            }
        }
    }
}