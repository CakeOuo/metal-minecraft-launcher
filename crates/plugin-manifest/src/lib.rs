mod error;
mod manifest;

pub use error::ManifestError;
pub use manifest::{
    current_target, host_arch_os_target, PluginKind, PluginManifest, PluginMeta, ValidatedManifest,
};