#![allow(unsafe_code)]

use plugin_api::{PluginId, WASM_IMPORT_LOG, WASM_IMPORT_MODULE};
use wasmtime::{Caller, Linker, Memory, StoreLimits};
use wasmtime_wasi::preview1::WasiP1Ctx;

use crate::error::HostError;

pub struct WasmState {
    pub wasi: WasiP1Ctx,
    pub limits: StoreLimits,
    pub plugin_id: PluginId,
}

pub fn add_host_functions(
    linker: &mut Linker<WasmState>,
    plugin_id: &PluginId,
) -> Result<(), HostError> {
    let plugin_for_err = plugin_id.clone();

    linker
        .func_wrap(
            WASM_IMPORT_MODULE,
            WASM_IMPORT_LOG,
            |mut caller: Caller<'_, WasmState>,
             level_ptr: i32,
             level_len: i32,
             msg_ptr: i32,
             msg_len: i32|
             -> i32 {
                let Some(memory) = caller.get_export("memory").and_then(|e| e.into_memory())
                else {
                    return -1;
                };

                let level =
                    read_string(&caller, &memory, level_ptr, level_len).unwrap_or_default();
                let msg = read_string(&caller, &memory, msg_ptr, msg_len).unwrap_or_default();

                let plugin_id = caller.data().plugin_id.clone();

                match level.as_str() {
                    "error" => tracing::error!(plugin = %plugin_id, "{}", msg),
                    "warn" => tracing::warn!(plugin = %plugin_id, "{}", msg),
                    "debug" => tracing::debug!(plugin = %plugin_id, "{}", msg),
                    _ => tracing::info!(plugin = %plugin_id, "{}", msg),
                }

                0
            },
        )
        .map_err(|e| HostError::Wasm {
            plugin: plugin_for_err,
            message: e.to_string(),
        })?;

    Ok(())
}

fn read_string(
    caller: &Caller<'_, WasmState>,
    memory: &Memory,
    ptr: i32,
    len: i32,
) -> Option<String> {
    if ptr < 0 || len < 0 {
        return None;
    }

    let start = ptr as usize;
    let end = start.checked_add(len as usize)?;
    let data = memory.data(caller);
    let slice = data.get(start..end)?;

    std::str::from_utf8(slice).ok().map(|s| s.to_owned())
}