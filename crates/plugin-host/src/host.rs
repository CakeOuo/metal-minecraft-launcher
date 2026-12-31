use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use dependency_resolver::{PluginDep, PluginSpec};
use event_bus::TokioEventBus;
use plugin_api::{
    ErasedService, EventBus, PluginCapability, PluginContext, PluginId, ServiceKey, ServiceLookup,
};
use plugin_manifest::PluginKind;
use semver::VersionReq;

use crate::error::HostError;
use crate::lifecycle::{dispose_all, init_all, LoadedPlugin};
use crate::native::LoadedNativePlugin;
use crate::package::discover_packages;
use crate::registry::ServiceRegistry;
#[cfg(feature = "wasm")]
use crate::wasm::LoadedWasmPlugin;

#[derive(Debug, Clone)]
pub struct HostPaths {
    pub plugins_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl HostPaths {
    pub fn new(
        plugins_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
        config_dir: impl Into<PathBuf>,
        data_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            plugins_dir: plugins_dir.into(),
            cache_dir: cache_dir.into(),
            config_dir: config_dir.into(),
            data_dir: data_dir.into(),
        }
    }

    pub fn ensure_dirs(&self) -> Result<(), HostError> {
        for dir in [
            &self.plugins_dir,
            &self.cache_dir,
            &self.config_dir,
            &self.data_dir,
        ] {
            std::fs::create_dir_all(dir).map_err(|source| HostError::Io {
                path: dir.clone(),
                source,
            })?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct HostShared {
    pub event_bus: Arc<TokioEventBus>,
    pub registry: Arc<ServiceRegistry>,
    pub config_root: PathBuf,
    pub data_root: PathBuf,
}

/// 绑定到某个插件的宿主上下文。
pub struct ScopedHostContext {
    id: PluginId,
    event_bus: Arc<TokioEventBus>,
    registry: Arc<ServiceRegistry>,
    config_dir: PathBuf,
    data_dir: PathBuf,
    capabilities: Vec<PluginCapability>,
}

impl ScopedHostContext {
    pub fn new(
        id: PluginId,
        event_bus: Arc<TokioEventBus>,
        registry: Arc<ServiceRegistry>,
        config_dir: PathBuf,
        data_dir: PathBuf,
        capabilities: Vec<PluginCapability>,
    ) -> Self {
        let _ = std::fs::create_dir_all(&config_dir);
        let _ = std::fs::create_dir_all(&data_dir);
        Self {
            id,
            event_bus,
            registry,
            config_dir,
            data_dir,
            capabilities,
        }
    }
}

impl PluginContext for ScopedHostContext {
    fn id(&self) -> &PluginId {
        &self.id
    }

    fn config_dir(&self) -> PathBuf {
        self.config_dir.clone()
    }

    fn data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }

    fn event_bus(&self) -> &dyn EventBus {
        self.event_bus.as_ref()
    }

    fn register_service(&self, key: ServiceKey, service: ErasedService) {
        self.registry.register(key, service);
    }

    fn get_service(&self, key: &ServiceKey) -> ServiceLookup {
        self.registry.get(key)
    }

    fn has_capability(&self, capability: PluginCapability) -> bool {
        self.capabilities.contains(&capability)
    }
}

pub struct PluginHost {
    event_bus: Arc<TokioEventBus>,
    registry: Arc<ServiceRegistry>,
    plugins: Vec<LoadedPlugin>,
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

    pub fn plugins(&self) -> &[LoadedPlugin] {
        &self.plugins
    }

    /// 扫描目录/包 → 清单校验 → 解压缓存 → 拓扑排序 → 初始化。
    pub fn load_all(&mut self, paths: &HostPaths) -> Result<Vec<PluginId>, HostError> {
        if !self.plugins.is_empty() {
            self.shutdown();
        }

        paths.ensure_dirs()?;

        let packages = discover_packages(&paths.plugins_dir, &paths.cache_dir)?;

        let mut loaded: Vec<LoadedPlugin> = Vec::with_capacity(packages.len());
        let mut seen = HashSet::new();
        let mut specs: Vec<PluginSpec> = Vec::with_capacity(packages.len());

        for package in packages {
            let loaded_plugin = match &package.manifest {
                Some(manifest) => match manifest.kind {
                    PluginKind::Native => {
                        let native = LoadedNativePlugin::load(&package)?;
                        LoadedPlugin::from_native(native)
                    }
                    PluginKind::Wasm => {
                        #[cfg(feature = "wasm")]
                        {
                            let wasm = LoadedWasmPlugin::load(&package)?;
                            LoadedPlugin::from_wasm(wasm)
                        }
                        #[cfg(not(feature = "wasm"))]
                        {
                            return Err(HostError::WasmDisabled(manifest.id.clone()));
                        }
                    }
                },
                None => {
                    let native = LoadedNativePlugin::load_raw(&package.entry_path)?;
                    LoadedPlugin::from_native(native)
                }
            };

            let id = loaded_plugin.id().clone();
            if !seen.insert(id.clone()) {
                return Err(HostError::DuplicatePlugin(id));
            }

            let spec = if let Some(manifest) = loaded_plugin.manifest() {
                let deps = manifest
                    .dependencies
                    .iter()
                    .map(|(dep_id, req)| PluginDep {
                        id: dep_id.clone(),
                        req: req.clone(),
                    })
                    .collect();
                PluginSpec {
                    id: manifest.id.clone(),
                    version: manifest.version.clone(),
                    dependencies: deps,
                }
            } else {
                let deps = loaded_plugin
                    .plugin()
                    .dependencies()
                    .iter()
                    .map(|dep_id| PluginDep {
                        id: dep_id.clone(),
                        req: VersionReq::STAR,
                    })
                    .collect();
                PluginSpec {
                    id: loaded_plugin.id().clone(),
                    version: loaded_plugin.version().clone(),
                    dependencies: deps,
                }
            };

            specs.push(spec);
            loaded.push(loaded_plugin);
        }

        let order = dependency_resolver::resolve(specs)?;

        let mut by_id: HashMap<PluginId, LoadedPlugin> =
            loaded.into_iter().map(|p| (p.id().clone(), p)).collect();

        let ordered_plugins: Vec<LoadedPlugin> = order
            .iter()
            .map(|id| {
                by_id.remove(id).ok_or_else(|| {
                    HostError::Other(format!(
                        "plugin `{id}` missing after dependency resolution"
                    ))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let shared = HostShared {
            event_bus: Arc::clone(&self.event_bus),
            registry: Arc::clone(&self.registry),
            config_root: paths.config_dir.clone(),
            data_root: paths.data_dir.clone(),
        };

        let initialized = init_all(ordered_plugins, &shared)?;
        self.plugins = initialized;

        Ok(order)
    }

    pub fn shutdown(&mut self) {
        dispose_all(&mut self.plugins);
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