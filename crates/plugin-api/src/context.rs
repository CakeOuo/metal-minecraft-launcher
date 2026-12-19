use crate::event::EventBus;
use crate::service::{ErasedService, ServiceKey, ServiceLookup};

/// 插件与内核之间唯一的桥梁。
/// 插件只能通过它发布事件、订阅事件、注册服务、请求服务。
pub trait HostContext: Send + Sync {
    fn event_bus(&self) -> &dyn EventBus;

    fn register_service(&self, key: ServiceKey, service: ErasedService);

    fn get_service(&self, key: &ServiceKey) -> ServiceLookup;
}