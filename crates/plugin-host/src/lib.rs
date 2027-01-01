mod error;
mod host;
mod lifecycle;
mod loader;
mod manager;
mod native;
mod package;
mod registry;

#[cfg(feature = "wasm")]
mod wasm;

#[cfg(feature = "wasm")]
mod wasm_abi;

pub use error::HostError;
pub use host::{HostPaths, HostShared, PluginHost, ScopedHostContext};
pub use lifecycle::{dispose_all, init_all, init_all_partial, LoadedPlugin, PluginBackend};
pub use loader::scan_plugin_files;
pub use manager::{LoadReport, PluginDiagnostic, PluginStatus};
pub use native::LoadedNativePlugin;
pub use package::{
    discover_packages, discover_packages_lenient, PackageDiscoveryError, ResolvedPackage,
};
pub use registry::ServiceRegistry;

#[cfg(feature = "wasm")]
pub use wasm::LoadedWasmPlugin;