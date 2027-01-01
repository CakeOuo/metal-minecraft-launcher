use std::sync::Arc;

use plugin_api::{Plugin, PluginCapability, PluginId};
use plugin_manifest::ValidatedManifest;
use semver::Version;

use crate::error::HostError;
use crate::host::{HostShared, ScopedHostContext};
use crate::native::LoadedNativePlugin;
#[cfg(feature = "wasm")]
use crate::wasm::LoadedWasmPlugin;

pub enum PluginBackend {
    Native(LoadedNativePlugin),
    #[cfg(feature = "wasm")]
    Wasm(LoadedWasmPlugin),
}

pub struct LoadedPlugin {
    id: PluginId,
    name: String,
    version: Version,
    manifest: Option<ValidatedManifest>,
    backend: PluginBackend,
}

impl LoadedPlugin {
    pub fn from_native(native: LoadedNativePlugin) -> Self {
        let id = native.id().clone();
        let name = native.name().to_string();
        let version = native.version().clone();
        let manifest = native.manifest().cloned();

        Self {
            id,
            name,
            version,
            manifest,
            backend: PluginBackend::Native(native),
        }
    }

    #[cfg(feature = "wasm")]
    pub fn from_wasm(wasm: LoadedWasmPlugin) -> Self {
        let manifest = wasm.manifest().clone();

        Self {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            manifest: Some(manifest),
            backend: PluginBackend::Wasm(wasm),
        }
    }

    pub fn id(&self) -> &PluginId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &Version {
        &self.version
    }

    pub fn manifest(&self) -> Option<&ValidatedManifest> {
        self.manifest.as_ref()
    }

    pub fn capabilities(&self) -> Vec<PluginCapability> {
        if let Some(manifest) = &self.manifest {
            manifest.capabilities.clone()
        } else {
            self.plugin().capabilities().to_vec()
        }
    }

    pub fn plugin(&self) -> &dyn Plugin {
        match &self.backend {
            PluginBackend::Native(native) => native.plugin(),
            #[cfg(feature = "wasm")]
            PluginBackend::Wasm(wasm) => wasm,
        }
    }

    pub fn plugin_mut(&mut self) -> &mut dyn Plugin {
        match &mut self.backend {
            PluginBackend::Native(native) => native.plugin_mut(),
            #[cfg(feature = "wasm")]
            PluginBackend::Wasm(wasm) => wasm,
        }
    }
}

fn make_context(plugin: &LoadedPlugin, shared: &HostShared) -> ScopedHostContext {
    let id = plugin.id().clone();
    let capabilities = plugin.capabilities();

    ScopedHostContext::new(
        id.clone(),
        Arc::clone(&shared.event_bus),
        Arc::clone(&shared.registry),
        shared.config_root.join(id.as_str()),
        shared.data_root.join(id.as_str()),
        capabilities,
    )
}

/// 严格初始化：任一失败则逆序 dispose 已初始化插件并返回错误。
pub fn init_all(
    ordered_plugins: Vec<LoadedPlugin>,
    shared: &HostShared,
) -> Result<Vec<LoadedPlugin>, HostError> {
    let mut initialized: Vec<LoadedPlugin> = Vec::with_capacity(ordered_plugins.len());

    for mut plugin in ordered_plugins {
        let id = plugin.id().clone();
        let ctx = make_context(&plugin, shared);

        if let Err(error) = plugin.plugin_mut().init(&ctx) {
            for mut done in initialized.into_iter().rev() {
                done.plugin_mut().dispose();
            }
            return Err(HostError::PluginInit { plugin: id, error });
        }

        initialized.push(plugin);
    }

    Ok(initialized)
}

/// 宽松初始化：单插件失败记录错误并继续尝试后续插件。
pub fn init_all_partial(
    ordered_plugins: Vec<LoadedPlugin>,
    shared: &HostShared,
) -> (Vec<LoadedPlugin>, Vec<(PluginId, HostError)>) {
    let mut initialized: Vec<LoadedPlugin> = Vec::with_capacity(ordered_plugins.len());
    let mut errors = Vec::new();

    for mut plugin in ordered_plugins {
        let id = plugin.id().clone();
        let ctx = make_context(&plugin, shared);

        if let Err(error) = plugin.plugin_mut().init(&ctx) {
            plugin.plugin_mut().dispose();
            errors.push((id.clone(), HostError::PluginInit { plugin: id, error }));
            continue;
        }

        initialized.push(plugin);
    }

    (initialized, errors)
}

pub fn dispose_all(plugins: &mut Vec<LoadedPlugin>) {
    for plugin in plugins.iter_mut().rev() {
        plugin.plugin_mut().dispose();
    }
    plugins.clear();
}