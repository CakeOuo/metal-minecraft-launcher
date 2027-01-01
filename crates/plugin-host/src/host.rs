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
use crate::lifecycle::{dispose_all, init_all, init_all_partial, LoadedPlugin};
use crate::manager::{LoadReport, PluginDiagnostic, PluginStatus};
use crate::native::LoadedNativePlugin;
use crate::package::{discover_packages_lenient, ResolvedPackage};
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

    /// 严格模式：任一插件失败即返回错误。
    pub fn load_all(&mut self, paths: &HostPaths) -> Result<Vec<PluginId>, HostError> {
        self.load_all_with_report(paths, true).map(|r| r.order)
    }

    /// `strict = false` 时尽量加载可用插件，其余进入 `LoadReport.diagnostics`。
    pub fn load_all_with_report(
        &mut self,
        paths: &HostPaths,
        strict: bool,
    ) -> Result<LoadReport, HostError> {
        if !self.plugins.is_empty() {
            self.shutdown();
        }

        paths.ensure_dirs()?;

        let (packages, discovery_errors) =
            discover_packages_lenient(&paths.plugins_dir, &paths.cache_dir)?;

        let mut diagnostics: Vec<PluginDiagnostic> = Vec::new();

        for err in discovery_errors {
            diagnostics.push(PluginDiagnostic {
                source: err.source,
                id: None,
                status: PluginStatus::Rejected(err.error.to_string()),
            });
        }

        // 同 ID 多版本：选择 semver 最高版本；严格模式直接报 DuplicatePlugin
        let mut raw_packages = Vec::new();
        let mut manifest_groups: HashMap<PluginId, Vec<ResolvedPackage>> = HashMap::new();

        for pkg in packages {
            if let Some(manifest) = &pkg.manifest {
                manifest_groups
                    .entry(manifest.id.clone())
                    .or_default()
                    .push(pkg);
            } else {
                raw_packages.push(pkg);
            }
        }

        let mut selected_packages = raw_packages;

        for (id, mut group) in manifest_groups {
            group.sort_by(|a, b| {
                let va = &a.manifest.as_ref().expect("manifest exists").version;
                let vb = &b.manifest.as_ref().expect("manifest exists").version;
                vb.cmp(va)
            });

            let chosen = group.remove(0);

            for other in group {
                if strict {
                    return Err(HostError::DuplicatePlugin(id));
                }
                diagnostics.push(PluginDiagnostic {
                    source: other.source.clone(),
                    id: Some(id.clone()),
                    status: PluginStatus::Superseded {
                        by: chosen.source.display().to_string(),
                    },
                });
            }

            selected_packages.push(chosen);
        }

        let mut loaded: Vec<LoadedPlugin> = Vec::with_capacity(selected_packages.len());
        let mut seen: HashSet<PluginId> = HashSet::new();
        let mut specs: Vec<PluginSpec> = Vec::with_capacity(selected_packages.len());

        for package in selected_packages {
            let result: Result<LoadedPlugin, HostError> = match &package.manifest {
                Some(manifest) => match manifest.kind {
                    PluginKind::Native => {
                        LoadedNativePlugin::load(&package).map(LoadedPlugin::from_native)
                    }
                    PluginKind::Wasm => {
                        #[cfg(feature = "wasm")]
                        {
                            LoadedWasmPlugin::load(&package).map(LoadedPlugin::from_wasm)
                        }
                        #[cfg(not(feature = "wasm"))]
                        {
                            Err(HostError::WasmDisabled(manifest.id.clone()))
                        }
                    }
                },
                None => LoadedNativePlugin::load_raw(&package.entry_path)
                    .map(LoadedPlugin::from_native),
            };

            let loaded_plugin = match result {
                Ok(p) => p,
                Err(err) => {
                    if strict {
                        return Err(err);
                    }
                    diagnostics.push(PluginDiagnostic {
                        source: package.source.clone(),
                        id: package.manifest.as_ref().map(|m| m.id.clone()),
                        status: PluginStatus::Rejected(err.to_string()),
                    });
                    continue;
                }
            };

            let id = loaded_plugin.id().clone();
            if !seen.insert(id.clone()) {
                if strict {
                    return Err(HostError::DuplicatePlugin(id));
                }
                diagnostics.push(PluginDiagnostic {
                    source: package.source.clone(),
                    id: Some(id),
                    status: PluginStatus::Rejected("duplicate plugin id".to_string()),
                });
                continue;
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

        let initialized = if strict {
            init_all(ordered_plugins, &shared)?
        } else {
            let (active, init_errors) = init_all_partial(ordered_plugins, &shared);
            for (id, err) in init_errors {
                diagnostics.push(PluginDiagnostic {
                    source: PathBuf::new(),
                    id: Some(id),
                    status: PluginStatus::Rejected(err.to_string()),
                });
            }
            active
        };

        self.plugins = initialized;

        let active_ids = self.plugins.iter().map(|p| p.id().clone()).collect();

        Ok(LoadReport {
            order,
            active: active_ids,
            diagnostics,
        })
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