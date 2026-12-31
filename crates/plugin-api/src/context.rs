use std::path::PathBuf;

use crate::capability::PluginCapability;
use crate::event::EventBus;
use crate::plugin::PluginId;
use crate::service::{ErasedService, ServiceKey, ServiceLookup};

/// 绑定到具体插件的上下文。
/// 插件只能通过它访问事件总线、服务注册表、自身配置/数据目录和已授予能力。
pub trait PluginContext: Send + Sync {
    fn id(&self) -> &PluginId;

    fn config_dir(&self) -> PathBuf;

    fn data_dir(&self) -> PathBuf;

    fn event_bus(&self) -> &dyn EventBus;

    fn register_service(&self, key: ServiceKey, service: ErasedService);

    fn get_service(&self, key: &ServiceKey) -> ServiceLookup;

    fn has_capability(&self, capability: PluginCapability) -> bool;
}