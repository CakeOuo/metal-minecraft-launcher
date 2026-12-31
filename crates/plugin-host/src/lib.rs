mod error;
mod host;
mod lifecycle;
mod loader;
mod native;
mod package;
mod registry;

#[cfg(feature = "wasm")]
mod wasm;

pub use error::HostError;
pub use host::{HostPaths, HostShared, PluginHost, ScopedHostContext};
pub use lifecycle::{dispose_all, init_all, LoadedPlugin, PluginBackend};
pub use loader::scan_plugin_files;
pub use native::LoadedNativePlugin;
pub use package::{discover_packages, ResolvedPackage};
pub use registry::ServiceRegistry;

#[cfg(feature = "wasm")]
pub use wasm::LoadedWasmPlugin;