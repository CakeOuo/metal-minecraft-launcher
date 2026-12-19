use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use dependency_resolver::{PluginSpec, resolve};
use event_bus::TokioEventBus;
use plugin_api::{
    ErasedService, EventBus, HostContext, PluginId, ServiceKey, ServiceLookup,
};

use crate::error::HostError;
use crate::loader::{LoadedNativePlugin, scan_plugin_files};
use crate::registry::ServiceRegistry;

/// 传给插件的 HostContext 实现。
/// 内部全部用 Arc 共享，允许在 init 期间注册服务、发布事件。
#[derive(Clone)]
pub struct HostContextImpl {
    event_bus: Arc<TokioEventBus>,
    registry: Arc<ServiceRegistry>,
}

impl HostContextImpl {
    pub fn new(event_bus: Arc<TokioEventBus>, registry: Arc<ServiceRegistry>) -> Self {
        Self { event_bus, registry }
    }
}

impl HostContext for HostContextImpl {
    fn event_bus(&self) -> &dyn EventBus {
        self.event_bus.as_ref()
    }

    fn register_service(&self, key: ServiceKey, service: ErasedService) {
        self.registry.register(key, service);
    }

    fn get_service(&self, key: &ServiceKey) -> ServiceLookup {
        self.registry.get(key)
    }
}

pub struct PluginHost {
    event_bus: Arc<TokioEventBus>,
    registry: Arc<ServiceRegistry>,
    plugins: Vec<LoadedNativePlugin>,
}

impl PluginHost {
    pub fn new() -> Self {
        Self {
            event_bus: Arc::new(TokioEventBus::new()),
            registry: Arc::new(ServiceRegistry::new()),
            plugins: Vec::new(),
        }
    }

    pub fn event_bus(&self) -> &Arc<TokioEventBus> {
        &self.event_bus
    }

    pub fn registry(&self) -> &Arc<ServiceRegistry> {
        &self.registry
    }

    pub fn plugins(&self) -> &[LoadedNativePlugin] {
        &self.plugins
    }

    /// 扫描目录 → 加载动态库 → 依赖拓扑排序 → 按序 init。
    /// 返回实际初始化顺序。
    pub fn load_all(&mut self, dir: impl AsRef<Path>) -> Result<Vec<PluginId>, HostError> {
        if !self.plugins.is_empty() {
            self.shutdown();
        }

        let dir = dir.as_ref();
        let files = scan_plugin_files(dir)?;

        let mut loaded: Vec<LoadedNativePlugin> = Vec::with_capacity(files.len());
        let mut seen = HashSet::new();

        for file in files {
            let item = LoadedNativePlugin::load(&file)?;
            let id = item.id();
            if !seen.insert(id.clone()) {
                return Err(HostError::DuplicatePlugin(id));
            }
            loaded.push(item);
        }

        let specs: Vec<PluginSpec> = loaded
            .iter()
            .map(|p| PluginSpec {
                id: p.id(),
                dependencies: p.plugin().dependencies().to_vec(),
            })
            .collect();

        let order = resolve(specs)?;

        let mut by_id: HashMap<PluginId, LoadedNativePlugin> =
            loaded.into_iter().map(|p| (p.id(), p)).collect();

        let ordered_plugins: Vec<LoadedNativePlugin> = order
            .iter()
            .map(|id| {
                by_id
                    .remove(id)
                    .expect("plugin id from resolver must exist in loaded map")
            })
            .collect();

        let ctx = HostContextImpl::new(
            Arc::clone(&self.event_bus),
            Arc::clone(&self.registry),
        );

        let initialized: Vec<LoadedNativePlugin> =
            crate::lifecycle::init_all(ordered_plugins, &ctx)?;

        self.plugins = initialized;
        Ok(order)
    }

    pub fn shutdown(&mut self) {
        crate::lifecycle::dispose_all(&mut self.plugins);
    }
}

impl Default for PluginHost {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}