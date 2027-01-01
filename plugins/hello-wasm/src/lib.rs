#![allow(unsafe_code)]

#[cfg(target_arch = "wasm32")]
mod wasm_plugin {
    use plugin_api::{WASM_IMPORT_LOG, WASM_IMPORT_MODULE};

    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        #[link_name = "host_log"]
        fn host_log(level_ptr: i32, level_len: i32, msg_ptr: i32, msg_len: i32) -> i32;
    }

    fn log(level: &str, msg: &str) {
        let level_ptr = level.as_ptr() as i32;
        let level_len = level.len() as i32;
        let msg_ptr = msg.as_ptr() as i32;
        let msg_len = msg.len() as i32;

        let _ = unsafe { host_log(level_ptr, level_len, msg_ptr, msg_len) };
    }

    /// 宿主调用入口：初始化
    #[unsafe(no_mangle)]
    pub extern "C" fn plugin_init() {
        let _ = (WASM_IMPORT_MODULE, WASM_IMPORT_LOG);
        log("info", "hello-wasm plugin initialized");
    }

    /// 宿主调用入口：卸载
    #[unsafe(no_mangle)]
    pub extern "C" fn plugin_dispose() {
        log("info", "hello-wasm plugin disposed");
    }

    /// 提供空的 `_start`，避免 wasm32-wasip1 cdylib 链接时缺少入口符号。
    /// 宿主不会自动调用 `_start`，只显式调用 `plugin_init` / `plugin_dispose`。
    #[unsafe(no_mangle)]
    pub extern "C" fn _start() {}
}

#[cfg(not(target_arch = "wasm32"))]
mod host_stub {
    // 非 wasm 目标下留空，保证 `cargo check --workspace` 在宿主平台通过。
}