#![allow(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};

use libloading::{Library, Symbol};
use plugin_api::{Plugin, PluginId};
use plugin_manifest::ValidatedManifest;
use semver::Version;

use crate::error::HostError;
use crate::package::ResolvedPackage;

type CreatePluginFn = unsafe extern "Rust" fn() -> *mut dyn Plugin;

pub struct LoadedNativePlugin {
    // 必须先于 lib drop
    plugin: Box<dyn Plugin>,
    lib: Library,
    source: PathBuf,
    manifest: Option<ValidatedManifest>,
    id: PluginId,
    name: String,
    version: Version,
}

impl LoadedNativePlugin {
    pub fn load(package: &ResolvedPackage) -> Result<Self, HostError> {
        let (plugin, lib) = load_plugin_library(&package.entry_path)?;

        match package.manifest.clone() {
            Some(manifest) => {
                let reported = plugin.id();
                if !reported.as_str().is_empty() && reported != manifest.id {
                    tracing::warn!(
                        plugin = %manifest.id,
                        reported = %reported,
                        "plugin reported id differs from manifest; using manifest id"
                    );
                }

                Ok(Self {
                    plugin,
                    lib,
                    source: package.source.clone(),
                    manifest: Some(manifest.clone()),
                    id: manifest.id,
                    name: manifest.name,
                    version: manifest.version,
                })
            }
            None => {
                let id = plugin.id();
                if id.as_str().is_empty() {
                    return Err(HostError::MissingPluginId(package.entry_path.clone()));
                }

                let name = plugin.name().to_string();
                let version =
                    Version::parse(plugin.version()).unwrap_or_else(|_| Version::new(0, 0, 0));

                Ok(Self {
                    plugin,
                    lib,
                    source: package.source.clone(),
                    manifest: None,
                    id,
                    name,
                    version,
                })
            }
        }
    }

    pub fn load_raw(path: &Path) -> Result<Self, HostError> {
        let package = ResolvedPackage {
            manifest: None,
            root_dir: path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf(),
            entry_path: path.to_path_buf(),
            source: path.to_path_buf(),
        };
        Self::load(&package)
    }

    pub fn plugin(&self) -> &dyn Plugin {
        self.plugin.as_ref()
    }

    pub fn plugin_mut(&mut self) -> &mut dyn Plugin {
        self.plugin.as_mut()
    }

    pub fn id(&self) -> &PluginId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &Version {
        &self.version
    }

    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn lib(&self) -> &Library {
        &self.lib
    }

    pub fn manifest(&self) -> Option<&ValidatedManifest> {
        self.manifest.as_ref()
    }
}

impl fmt::Debug for LoadedNativePlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedNativePlugin")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("version", &self.version)
            .field("source", &self.source)
            .finish()
    }
}

fn load_plugin_library(lib_path: &Path) -> Result<(Box<dyn Plugin>, Library), HostError> {
    let lib = unsafe { Library::new(lib_path) }.map_err(|source| HostError::Library {
        path: lib_path.to_path_buf(),
        source,
    })?;

    let plugin = unsafe {
        let create: Symbol<CreatePluginFn> =
            lib.get(b"create_plugin\0")
                .map_err(|source| HostError::MissingEntry {
                    path: lib_path.to_path_buf(),
                    source,
                })?;

        let ptr = create();
        if ptr.is_null() {
            return Err(HostError::NullPluginPointer(lib_path.to_path_buf()));
        }
        Box::from_raw(ptr)
    };

    Ok((plugin, lib))
}