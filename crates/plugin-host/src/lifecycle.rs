use plugin_api::HostContext;

use crate::error::HostError;
use crate::loader::LoadedNativePlugin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginState {
    Loaded,
    Active,
    Disposed,
}

/// 按拓扑顺序初始化；如果中途失败，逆序 dispose 已初始化的插件后返回错误。
pub fn init_all(
    ordered_plugins: Vec<LoadedNativePlugin>,
    ctx: &dyn HostContext,
) -> Result<Vec<LoadedNativePlugin>, HostError> {
    let mut initialized: Vec<LoadedNativePlugin> =
        Vec::with_capacity(ordered_plugins.len());

    for mut plugin in ordered_plugins {
        let id = plugin.id();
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

/// 按初始化顺序的逆序调用 dispose。
pub fn dispose_all(plugins: &mut Vec<LoadedNativePlugin>) {
    for plugin in plugins.iter_mut().rev() {
        plugin.plugin_mut().dispose();
    }
    plugins.clear();
}