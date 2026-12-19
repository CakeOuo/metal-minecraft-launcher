mod error;
mod host;
mod lifecycle;
mod loader;
mod registry;

#[cfg(feature = "wasm")]
mod wasm;

pub use error::HostError;
pub use host::{HostContextImpl, PluginHost};
pub use lifecycle::{init_all, dispose_all, PluginState};
pub use loader::LoadedNativePlugin;
pub use registry::ServiceRegistry;