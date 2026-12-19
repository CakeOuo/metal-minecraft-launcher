use std::path::Path;

use plugin_api::PluginId;

use crate::error::HostError;

pub struct WasmPluginPlaceholder {
    pub id: PluginId,
}

pub fn load_wasm_plugin(_path: &Path) -> Result<WasmPluginPlaceholder, HostError> {
    todo!("integrate wasmtime + wasmtime-wasi sandbox here")
}