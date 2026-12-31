#![allow(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use plugin_api::{Plugin, PluginContext, PluginError, PluginId};
use plugin_manifest::ValidatedManifest;
use semver::Version;
use wasmtime::{Config, Engine, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::preview1::{self, WasiP1Ctx};
use wasmtime_wasi::WasiCtxBuilder;

use crate::error::HostError;
use crate::package::ResolvedPackage;

struct WasmState {
    wasi: WasiP1Ctx,
    limits: StoreLimits,
}

struct WasmInner {
    store: Store<WasmState>,
    instance: Instance,
}

pub struct LoadedWasmPlugin {
    id: PluginId,
    name: String,
    version_string: String,
    version: Version,
    manifest: ValidatedManifest,
    inner: Mutex<WasmInner>,
}

impl LoadedWasmPlugin {
    pub fn load(package: &ResolvedPackage) -> Result<Self, HostError> {
        let manifest = package
            .manifest
            .clone()
            .ok_or_else(|| HostError::MissingManifest {
                path: package.source.clone(),
            })?;

        let id = manifest.id.clone();

        let mut config = Config::new();
        config.consume_fuel(true);

        let engine = Engine::new(&config).map_err(|e| HostError::Wasm {
            plugin: id.clone(),
            message: e.to_string(),
        })?;

        let module = load_or_compile_module(&engine, &package.entry_path, &id)?;

        let wasi = WasiCtxBuilder::new().build_p1();
        let limits = StoreLimitsBuilder::new()
            .memory_size(64 * 1024 * 1024)
            .build();

        let mut store = Store::new(&engine, WasmState { wasi, limits });
        store.limiter(|s| &mut s.limits);
        store.set_fuel(10_000_000).map_err(|e| HostError::Wasm {
            plugin: id.clone(),
            message: e.to_string(),
        })?;

        let mut linker: Linker<WasmState> = Linker::new(&engine);
        preview1::add_to_linker_sync(&mut linker, |s| &mut s.wasi).map_err(|e| {
            HostError::Wasm {
                plugin: id.clone(),
                message: e.to_string(),
            }
        })?;

        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| HostError::Wasm {
                plugin: id.clone(),
                message: e.to_string(),
            })?;

        let version_string = manifest.version.to_string();
        let version = manifest.version.clone();

        Ok(Self {
            id,
            name: manifest.name.clone(),
            version_string,
            version,
            manifest,
            inner: Mutex::new(WasmInner { store, instance }),
        })
    }

    pub fn manifest(&self) -> &ValidatedManifest {
        &self.manifest
    }

    pub fn version_semver(&self) -> &Version {
        &self.version
    }

    pub fn source(&self) -> &Path {
        Path::new(&self.manifest.entry)
    }
}

fn load_or_compile_module(
    engine: &Engine,
    entry: &Path,
    plugin_id: &PluginId,
) -> Result<Module, HostError> {
    let cwasm_path: PathBuf = entry.with_extension("cwasm");

    if cwasm_path.is_file() {
        let module = unsafe { Module::deserialize_file(engine, &cwasm_path) }.map_err(|e| {
            HostError::Wasm {
                plugin: plugin_id.clone(),
                message: e.to_string(),
            }
        })?;
        return Ok(module);
    }

    let module = Module::from_file(engine, entry).map_err(|e| HostError::Wasm {
        plugin: plugin_id.clone(),
        message: e.to_string(),
    })?;

    if let Ok(bytes) = module.serialize() {
        let _ = std::fs::write(&cwasm_path, bytes);
    }

    Ok(module)
}

impl Plugin for LoadedWasmPlugin {
    fn id(&self) -> PluginId {
        self.id.clone()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn version(&self) -> &str {
        &self.version_string
    }

    fn init(&mut self, _ctx: &dyn PluginContext) -> Result<(), PluginError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| PluginError::InitFailed("wasm mutex poisoned".to_string()))?;

        let WasmInner { store, instance } = &mut *inner;

        if let Ok(init_fn) = instance.get_typed_func::<(), ()>(&mut *store, "plugin_init") {
            init_fn
                .call(&mut *store, ())
                .map_err(|e| PluginError::InitFailed(format!("wasm plugin_init trap: {e}")))?;
        }
        Ok(())
    }

    fn dispose(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            let WasmInner { store, instance } = &mut *inner;

            if let Ok(dispose_fn) =
                instance.get_typed_func::<(), ()>(&mut *store, "plugin_dispose")
            {
                let _ = dispose_fn.call(&mut *store, ());
            }
        }
    }
}