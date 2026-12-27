#![allow(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};

use libloading::{Library, Symbol};
use plugin_api::{Plugin, PluginId};
use plugin_manifest::ValidatedManifest;

use crate::error::HostError;
use crate::package::ResolvedPackage;

type CreatePluginFn = unsafe extern "Rust" fn() -> *mut dyn Plugin;

pub struct LoadedNativePlugin {
    // 字段顺序保证 drop 时先销毁插件实例，再卸载动态库
    plugin: Box<dyn Plugin>,
    lib: Library,
    source: PathBuf,
    manifest: Option<ValidatedManifest>,
}

impl LoadedNativePlugin {
    pub fn load(package: &ResolvedPackage) -> Result<Self, HostError> {
        Self::load_from_path(
            &package.entry_path,
            &package.source,
            package.manifest.clone(),
        )
    }

    pub fn load_raw(path: &Path) -> Result<Self, HostError> {
        Self::load_from_path(path, path, None)
    }

    fn load_from_path(
        lib_path: &Path,
        source: &Path,
        manifest: Option<ValidatedManifest>,
    ) -> Result<Self, HostError> {
        let lib = unsafe { Library::new(lib_path) }.map_err(|err| HostError::Library {
            path: lib_path.to_path_buf(),
            source: err,
        })?;

        let plugin = unsafe {
            let create: Symbol<CreatePluginFn> =
                lib.get(b"create_plugin\0")
                    .map_err(|err| HostError::MissingEntry {
                        path: lib_path.to_path_buf(),
                        source: err,
                    })?;

            let ptr = create();
            if ptr.is_null() {
                return Err(HostError::NullPluginPointer(lib_path.to_path_buf()));
            }
            Box::from_raw(ptr)
        };

        Ok(Self {
            plugin,
            lib,
            source: source.to_path_buf(),
            manifest,
        })
    }

    pub fn plugin(&self) -> &dyn Plugin {
        self.plugin.as_ref()
    }

    pub fn plugin_mut(&mut self) -> &mut dyn Plugin {
        self.plugin.as_mut()
    }

    pub fn id(&self) -> PluginId {
        self.plugin.id()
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
            .field("id", &self.plugin.id())
            .field("name", &self.plugin.name())
            .field("version", &self.plugin.version())
            .field("source", &self.source)
            .finish()
    }
}