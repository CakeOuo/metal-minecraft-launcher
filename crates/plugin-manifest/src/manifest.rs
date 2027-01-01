use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use plugin_api::{ApiVersion, PluginCapability, PluginId, ABI_VERSION};
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

use crate::error::ManifestError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginKind {
    Native,
    Wasm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: String,
    pub kind: PluginKind,
    pub entry: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub plugin: PluginMeta,
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ValidatedManifest {
    pub id: PluginId,
    pub name: String,
    pub version: Version,
    pub api_version: ApiVersion,
    pub kind: PluginKind,
    pub entry: PathBuf,
    pub target: Option<String>,
    pub description: String,
    pub capabilities: Vec<PluginCapability>,
    pub dependencies: BTreeMap<PluginId, VersionReq>,
}

impl PluginManifest {
    pub fn from_toml_str(input: &str) -> Result<Self, ManifestError> {
        toml::from_str(input).map_err(|e| ManifestError::Parse(e.to_string()))
    }

    pub fn validate(self, host_target: &str) -> Result<ValidatedManifest, ManifestError> {
        let meta = self.plugin;

        if meta.id.trim().is_empty() {
            return Err(ManifestError::MissingField("plugin.id"));
        }
        if meta.name.trim().is_empty() {
            return Err(ManifestError::MissingField("plugin.name"));
        }
        if meta.version.trim().is_empty() {
            return Err(ManifestError::MissingField("plugin.version"));
        }
        if meta.api_version.trim().is_empty() {
            return Err(ManifestError::MissingField("plugin.api_version"));
        }
        if meta.entry.trim().is_empty() {
            return Err(ManifestError::MissingField("plugin.entry"));
        }

        validate_id(&meta.id)?;

        let version = Version::parse(&meta.version).map_err(|e| ManifestError::InvalidVersion {
            version: meta.version.clone(),
            reason: e.to_string(),
        })?;

        let api_version = ApiVersion::parse(&meta.api_version).ok_or_else(|| {
            ManifestError::InvalidApiVersion {
                version: meta.api_version.clone(),
                reason: "expected `major.minor` or `major.minor.patch`".to_string(),
            }
        })?;

        let id = PluginId::new(&meta.id);
        if !api_version.is_compatible_with_host() {
            return Err(ManifestError::IncompatibleApi {
                plugin: id,
                required: meta.api_version,
                host: ABI_VERSION.to_string(),
            });
        }

        let entry = validate_entry_path(&meta.entry)?;

        match meta.kind {
            PluginKind::Native => {
                if !has_extension(&entry, &["dll", "so", "dylib"]) {
                    return Err(ManifestError::EntryKindMismatch {
                        entry: meta.entry.clone(),
                        kind: "native".to_string(),
                        expected: "dll/so/dylib".to_string(),
                    });
                }

                if let Some(target) = &meta.target {
                    if target.as_str() != host_target
                        && target.as_str() != host_arch_os_target().as_str()
                    {
                        return Err(ManifestError::TargetMismatch {
                            id: meta.id.clone(),
                            target: target.clone(),
                            host: host_target.to_string(),
                        });
                    }
                }
            }
            PluginKind::Wasm => {
                if !has_extension(&entry, &["wasm"]) {
                    return Err(ManifestError::EntryKindMismatch {
                        entry: meta.entry.clone(),
                        kind: "wasm".to_string(),
                        expected: "wasm".to_string(),
                    });
                }

                if let Some(target) = &meta.target {
                    if !target.starts_with("wasm") {
                        return Err(ManifestError::TargetMismatch {
                            id: meta.id.clone(),
                            target: target.clone(),
                            host: "wasm32".to_string(),
                        });
                    }
                }
            }
        }

        let mut capabilities = Vec::with_capacity(meta.capabilities.len());
        let mut seen_caps = std::collections::HashSet::new();

        for raw in &meta.capabilities {
            let cap = PluginCapability::parse(raw).ok_or_else(|| {
                ManifestError::UnknownCapability {
                    id: meta.id.clone(),
                    capability: raw.clone(),
                }
            })?;

            if !seen_caps.insert(cap.clone()) {
                return Err(ManifestError::DuplicateCapability(raw.clone()));
            }

            capabilities.push(cap);
        }

        let mut dependencies = BTreeMap::new();
        for (dep_id, req_str) in self.dependencies {
            if dep_id.trim().is_empty() {
                return Err(ManifestError::MissingField("dependencies.<id>"));
            }
            if dep_id == meta.id {
                return Err(ManifestError::SelfDependency(dep_id));
            }
            let req = VersionReq::parse(&req_str).map_err(|e| {
                ManifestError::InvalidDependencyReq {
                    dependency: dep_id.clone(),
                    req: req_str.clone(),
                    reason: e.to_string(),
                }
            })?;
            dependencies.insert(PluginId::new(dep_id), req);
        }

        Ok(ValidatedManifest {
            id: PluginId::new(meta.id),
            name: meta.name,
            version,
            api_version,
            kind: meta.kind,
            entry,
            target: meta.target,
            description: meta.description,
            capabilities,
            dependencies,
        })
    }

    pub fn from_path(path: &Path) -> Result<Self, ManifestError> {
        let text = std::fs::read_to_string(path).map_err(|e| ManifestError::Parse(e.to_string()))?;
        Self::from_toml_str(&text)
    }
}

fn validate_id(id: &str) -> Result<(), ManifestError> {
    let ok = !id.is_empty()
        && id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if ok {
        Ok(())
    } else {
        Err(ManifestError::InvalidId(id.to_string()))
    }
}

fn validate_entry_path(entry: &str) -> Result<PathBuf, ManifestError> {
    let path = Path::new(entry);
    if path.is_absolute() {
        return Err(ManifestError::UnsafeEntry(entry.to_string()));
    }
    for component in path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ManifestError::UnsafeEntry(entry.to_string()));
            }
        }
    }
    Ok(path.to_path_buf())
}

fn has_extension(path: &Path, expected: &[&str]) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|ext| expected.iter().any(|e| ext.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

pub fn current_target() -> String {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc".to_string()
    }

    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "aarch64-pc-windows-msvc".to_string()
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu".to_string()
    }

    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "aarch64-unknown-linux-gnu".to_string()
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin".to_string()
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin".to_string()
    }

    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
    )))]
    {
        host_arch_os_target()
    }
}

pub fn host_arch_os_target() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}