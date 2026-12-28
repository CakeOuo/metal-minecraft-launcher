use plugin_api::HostContext;

use crate::error::HostError;
#[cfg(feature = "wasm")]
use crate::wasm::LoadedWasmPlugin;
use crate::native::LoadedNativePlugin;

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginState {
    Loaded,
    Active,
    Disposed,
}

/// 统一包装原生与 WASM 插件。
pub enum LoadedPlugin {
    Native(LoadedNativePlugin),
    #[cfg(feature = "wasm")]
    Wasm(LoadedWasmPlugin),
}

impl LoadedPlugin {
    pub fn plugin(&self) -> &dyn plugin_api::Plugin {
        match self {
            Self::Native(p) => p.plugin(),
            #[cfg(feature = "wasm")]
            Self::Wasm(p) => p,
        }
    }

    pub fn plugin_mut(&mut self) -> &mut dyn plugin_api::Plugin {
        match self {
            Self::Native(p) => p.plugin_mut(),
            #[cfg(feature = "wasm")]
            Self::Wasm(p) => p,
        }
    }

    pub fn id(&self) -> plugin_api::PluginId {
        self.plugin().id()
    }

    pub fn manifest(&self) -> Option<&plugin_manifest::ValidatedManifest> {
        match self {
            Self::Native(p) => p.manifest(),
            #[cfg(feature = "wasm")]
            Self::Wasm(p) => Some(p.manifest()),
        }
    }
}

/// 按拓扑顺序初始化；中途失败则逆序 dispose 已初始化插件。
pub fn init_all(
    ordered_plugins: Vec<LoadedPlugin>,
    ctx: &dyn HostContext,
) -> Result<Vec<LoadedPlugin>, HostError> {
    let mut initialized: Vec<LoadedPlugin> = Vec::with_capacity(ordered_plugins.len());

    for mut plugin in ordered_plugins {
        let id = plugin.id();

        if let Some(manifest) = plugin.manifest() {
            if manifest.id != id {
                for mut done in initialized.into_iter().rev() {
                    done.plugin_mut().dispose();
                }
                return Err(HostError::MetadataMismatch {
                    plugin: id,
                    manifest_id: manifest.id.clone(),
                });
            }
        }

        if let Err(error) = plugin.plugin_mut().init(ctx) {
            for mut done in initialized.into_iter().rev() {
                done.plugin_mut().dispose();
            }
            return Err(HostError::PluginInit {
                plugin: id,
                error,
            });
        }

        initialized.push(plugin);
    }

    Ok(initialized)
}

/// 按初始化顺序的逆序 dispose。
pub fn dispose_all(plugins: &mut Vec<LoadedPlugin>) {
    for plugin in plugins.iter_mut().rev() {
        plugin.plugin_mut().dispose();
    }
    plugins.clear();
}