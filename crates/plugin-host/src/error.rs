use std::path::PathBuf;

use dependency_resolver::ResolveError;
use plugin_api::{PluginError, PluginId};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HostError {
    #[error("i/o error at `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to load dynamic library `{path}`: {source}")]
    Library {
        path: PathBuf,
        #[source]
        source: libloading::Error,
    },

    #[error("library `{path}` missing `create_plugin` entry: {source}")]
    MissingEntry {
        path: PathBuf,
        #[source]
        source: libloading::Error,
    },

    #[error("plugin at `{0}` returned a null pointer")]
    NullPluginPointer(PathBuf),

    #[error("duplicate plugin id `{0}`")]
    DuplicatePlugin(PluginId),

    #[error("dependency resolution failed: {0}")]
    Dependency(#[from] ResolveError),

    #[error("plugin `{plugin}` failed to initialize: {error}")]
    PluginInit {
        plugin: PluginId,
        #[source]
        error: PluginError,
    },
}