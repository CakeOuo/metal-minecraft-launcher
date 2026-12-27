use std::path::PathBuf;

use dependency_resolver::ResolveError;
use plugin_api::{PluginError, PluginId};
use plugin_manifest::ManifestError;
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

    #[error("manifest error: {0}")]
    Manifest(#[from] ManifestError),

    #[error("package `{path}` is missing plugin.toml")]
    MissingManifest { path: PathBuf },

    #[error("unsafe archive entry `{entry}` in `{archive}`")]
    UnsafeArchiveEntry { archive: PathBuf, entry: String },

    #[error("archive error at `{path}`: {source}")]
    Archive {
        path: PathBuf,
        #[source]
        source: zip::result::ZipError,
    },

    #[error("package `{path}` entry `{entry}` does not exist")]
    MissingEntryFile { path: PathBuf, entry: String },

    #[error("dependency resolution failed: {0}")]
    Dependency(#[from] ResolveError),

    #[error("plugin `{plugin}` failed to initialize: {error}")]
    PluginInit {
        plugin: PluginId,
        #[source]
        error: PluginError,
    },

    #[error("plugin `{plugin}` metadata does not match manifest id `{manifest_id}`")]
    MetadataMismatch {
        plugin: PluginId,
        manifest_id: PluginId,
    },

    #[error("plugin `{0}` is a WASM plugin, but host was built without `wasm` feature")]
    WasmDisabled(PluginId),

    #[error("wasm error for plugin `{plugin}`: {message}")]
    Wasm { plugin: PluginId, message: String },
}