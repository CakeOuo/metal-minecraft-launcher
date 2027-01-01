pub mod abi;
pub mod capability;
pub mod context;
pub mod event;
pub mod plugin;
pub mod service;

pub use abi::{
    ApiVersion, HostCall, HostReply, PluginCall, PluginReply, ABI_VERSION,
    WASM_EXPORT_DISPOSE, WASM_EXPORT_HANDLE_EVENT, WASM_EXPORT_INIT,
    WASM_IMPORT_LOG, WASM_IMPORT_MODULE,
};
pub use capability::PluginCapability;
pub use context::PluginContext;
pub use context::PluginContext as HostContext;
pub use event::{
    DispatchMode, ErasedEvent, Event, EventBus, EventBusExt, EventHandler, SubscriptionToken,
};
pub use plugin::{Plugin, PluginError, PluginId};
pub use service::{ErasedService, ServiceKey, ServiceLookup};

/// 导出动态库插件入口。
#[macro_export]
macro_rules! export_plugin {
    ($ty:ty) => {
        #[unsafe(no_mangle)]
        pub extern "Rust" fn create_plugin() -> *mut dyn $crate::Plugin {
            Box::into_raw(Box::new(<$ty as Default>::default()))
        }
    };
    ($ty:ty, $value:expr) => {
        #[unsafe(no_mangle)]
        pub extern "Rust" fn create_plugin() -> *mut dyn $crate::Plugin {
            Box::into_raw(Box::new($value))
        }
    };
}