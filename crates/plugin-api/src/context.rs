use std::path::PathBuf;

use crate::event::EventBus;
use crate::plugin::PluginId;
use crate::service::{ErasedService, ServiceKey, ServiceLookup};

/// 插件与内核之间唯一的桥梁。
pub trait HostContext: Send + Sync {
    fn event_bus(&self) -> &dyn EventBus;

    fn register_service(&self, key: ServiceKey, service: ErasedService);

    fn get_service(&self, key: &ServiceKey) -> ServiceLookup;

    /// 该插件的用户配置目录，由宿主统一创建。
    fn plugin_config_dir(&self, id: &PluginId) -> PathBuf;

    /// 该插件的持久化数据目录，由宿主统一创建。
    fn plugin_data_dir(&self, id: &PluginId) -> PathBuf;
}