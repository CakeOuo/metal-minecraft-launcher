use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use dependency_resolver::{PluginDep, PluginSpec};
use event_bus::TokioEventBus;
use plugin_api::{
    ErasedService, EventBus, HostContext, PluginId, ServiceKey, ServiceLookup,
};
use plugin_manifest::{current_target, PluginKind};
use semver::{Version, VersionReq};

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
pub struct HostContextImpl {
    event_bus: Arc<TokioEventBus>,
    registry: Arc<ServiceRegistry>,
    config_dir: PathBuf,
    data_dir: PathBuf,
}

impl HostContextImpl {
    pub fn new(
        event_bus: Arc<TokioEventBus>,
        registry: Arc<ServiceRegistry>,
        config_dir: PathBuf,
        data_dir: PathBuf,
    ) -> Self {
        Self {
            event_bus,
            registry,
            config_dir,
            data_dir,
        }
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

    fn plugin_config_dir(&self, id: &PluginId) -> PathBuf {
        let dir = self.config_dir.join(id.as_str());
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn plugin_data_dir(&self, id: &PluginId) -> PathBuf {
        let dir = self.data_dir.join(id.as_str());
        let _ = std::fs::create_dir_all(&dir);
        dir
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
                        LoadedPlugin::Native(native)
                    }
                    PluginKind::Wasm => {
                        #[cfg(feature = "wasm")]
                        {
                            let wasm = LoadedWasmPlugin::load(&package)?;
                            LoadedPlugin::Wasm(wasm)
                        }
                        #[cfg(not(feature = "wasm"))]
                        {
                            return Err(HostError::WasmDisabled(manifest.id.clone()));
                        }
                    }
                },
                None => {
                    let native = LoadedNativePlugin::load_raw(&package.entry_path)?;
                    LoadedPlugin::Native(native)
                }
            };

            let id = loaded_plugin.id();

            // 清单里的 id 是依赖解析使用的键；它必须与插件运行时声明的 id 一致，
            // 否则后面的拓扑排序结果会找不到对应的已加载插件。
            if let Some(manifest) = loaded_plugin.manifest() {
                if manifest.id != id {
                    return Err(HostError::MetadataMismatch {
                        plugin: id,
                        manifest_id: manifest.id.clone(),
                    });
                }
            }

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
                let version = Version::parse(loaded_plugin.plugin().version())
                    .unwrap_or_else(|_| Version::new(0, 0, 0));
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
                    id,
                    version,
                    dependencies: deps,
                }
            };

            specs.push(spec);
            loaded.push(loaded_plugin);
        }

        let order = dependency_resolver::resolve(specs)?;

        let mut by_id: HashMap<PluginId, LoadedPlugin> =
            loaded.into_iter().map(|p| (p.id(), p)).collect();

        let ordered_plugins: Vec<LoadedPlugin> = order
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
            paths.config_dir.clone(),
            paths.data_dir.clone(),
        );

        let initialized = init_all(ordered_plugins, &ctx)?;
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

#[allow(dead_code)]
fn _keep_current_target_used() -> String {
    current_target()
}