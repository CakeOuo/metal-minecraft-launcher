pub mod abi;
pub mod capability;
pub mod context;
pub mod event;
pub mod plugin;
pub mod service;

pub use abi::{ApiVersion, HostCall, HostReply, PluginCall, PluginReply, ABI_VERSION};
pub use capability::PluginCapability;
pub use context::PluginContext;
pub use context::PluginContext as HostContext;
pub use event::{
    DispatchMode, ErasedEvent, Event, EventBus, EventBusExt, EventHandler, SubscriptionToken,
};
pub use plugin::{Plugin, PluginError, PluginId};
pub use service::{ErasedService, ServiceKey, ServiceLookup};

/// 导出动态库插件入口。
///
/// 用法：
/// - `plugin_api::export_plugin!(HelloPlugin);` 要求实现 `Default`
/// - `plugin_api::export_plugin!(HelloPlugin, HelloPlugin::new());` 使用显式构造表达式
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