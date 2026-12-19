#![allow(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};

use libloading::{Library, Symbol};
use plugin_api::{Plugin, PluginId};

use crate::error::HostError;

type CreatePluginFn = unsafe extern "Rust" fn() -> *mut dyn Plugin;

pub struct LoadedNativePlugin {
    // 必须先于 lib drop
    plugin: Box<dyn Plugin>,
    lib: Library,
    source: PathBuf,
}

impl LoadedNativePlugin {
    pub fn load(path: &Path) -> Result<Self, HostError> {
        let lib = unsafe { Library::new(path) }.map_err(|source| HostError::Library {
            path: path.to_path_buf(),
            source,
        })?;

        let plugin = unsafe {
            let create: Symbol<CreatePluginFn> =
                lib.get(b"create_plugin\0")
                    .map_err(|source| HostError::MissingEntry {
                        path: path.to_path_buf(),
                        source,
                    })?;

            let ptr = create();
            if ptr.is_null() {
                return Err(HostError::NullPluginPointer(path.to_path_buf()));
            }
            Box::from_raw(ptr)
        };

        Ok(Self {
            plugin,
            lib,
            source: path.to_path_buf(),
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

pub fn scan_plugin_files(dir: &Path) -> Result<Vec<PathBuf>, HostError> {
    let mut files = Vec::new();
    let entries = std::fs::read_dir(dir).map_err(|source| HostError::Io {
        path: dir.to_path_buf(),
        source,
    })?;

    for entry in entries {
        let entry = entry.map_err(|source| HostError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.is_file() && is_dynamic_library(&path) {
            files.push(path);
        }
    }

    files.sort();
    Ok(files)
}

fn is_dynamic_library(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    ext.eq_ignore_ascii_case("dll")
        || ext.eq_ignore_ascii_case("so")
        || ext.eq_ignore_ascii_case("dylib")
}