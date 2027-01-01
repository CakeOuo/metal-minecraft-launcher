use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

use plugin_manifest::{current_target, PluginKind, PluginManifest, ValidatedManifest};
use sha2::{Digest, Sha256};

use crate::error::HostError;

/// 扫描并解析后的统一插件包。
#[derive(Debug, Clone)]
pub struct ResolvedPackage {
    /// 有清单时总是 Some；裸动态库兼容模式为 None。
    pub manifest: Option<ValidatedManifest>,
    pub root_dir: PathBuf,
    pub entry_path: PathBuf,
    pub source: PathBuf,
}
#[derive(Debug)]
pub struct PackageDiscoveryError {
    pub source: PathBuf,
    pub error: HostError,
}

/// 扫描 plugins_dir，支持：
/// - `*.mmlp` / `*.zip`：解压到 cache_dir（带 hash 缓存，防路径穿越）
/// - 目录：开发态，直接读取 plugin.toml
/// - 裸 `.dll/.so/.dylib`：开发兼容模式，无清单
/// - 以 `.disabled` 结尾的文件或目录：忽略
pub fn discover_packages(
    plugins_dir: &Path,
    cache_dir: &Path,
) -> Result<Vec<ResolvedPackage>, HostError> {
    let (packages, errors) = discover_packages_lenient(plugins_dir, cache_dir)?;
    if let Some(first) = errors.into_iter().next() {
        return Err(first.error);
    }
    Ok(packages)
}

/// 宽松发现：单个坏包记录错误并继续扫描其余包。
pub fn discover_packages_lenient(
    plugins_dir: &Path,
    cache_dir: &Path,
) -> Result<(Vec<ResolvedPackage>, Vec<PackageDiscoveryError>), HostError> {
    if !plugins_dir.exists() {
        return Ok((Vec::new(), Vec::new()));
    }

    std::fs::create_dir_all(cache_dir).map_err(|source| HostError::Io {
        path: cache_dir.to_path_buf(),
        source,
    })?;

    let mut packages = Vec::new();
    let mut errors = Vec::new();

    let mut entries: Vec<_> = std::fs::read_dir(plugins_dir)
        .map_err(|source| HostError::Io {
            path: plugins_dir.to_path_buf(),
            source,
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| HostError::Io {
            path: plugins_dir.to_path_buf(),
            source,
        })?;

    entries.sort_by_key(|e| e.file_name());

    let host_target = current_target();

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if name_str.ends_with(".disabled") {
            continue;
        }

        if path.is_dir() {
            match load_dir_package(&path, &host_target) {
                Ok(pkg) => packages.push(pkg),
                Err(error) => errors.push(PackageDiscoveryError {
                    source: path,
                    error,
                }),
            }
            continue;
        }

        if !path.is_file() {
            continue;
        }

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();

        match ext.as_str() {
            "mmlp" | "zip" => {
                match load_archive_package(&path, cache_dir, &host_target) {
                    Ok(pkg) => packages.push(pkg),
                    Err(error) => errors.push(PackageDiscoveryError {
                        source: path,
                        error,
                    }),
                }
            }
            "dll" | "so" | "dylib" => {
                packages.push(ResolvedPackage {
                    manifest: None,
                    root_dir: path.parent().unwrap_or(plugins_dir).to_path_buf(),
                    entry_path: path.clone(),
                    source: path,
                });
            }
            _ => {}
        }
    }

    Ok((packages, errors))
}

fn load_dir_package(dir: &Path, host_target: &str) -> Result<ResolvedPackage, HostError> {
    let manifest_path = dir.join("plugin.toml");
    if !manifest_path.is_file() {
        return Err(HostError::MissingManifest {
            path: dir.to_path_buf(),
        });
    }

    let text = std::fs::read_to_string(&manifest_path).map_err(|source| HostError::Io {
        path: manifest_path.clone(),
        source,
    })?;

    let manifest = PluginManifest::from_toml_str(&text)?.validate(host_target)?;
    let entry_path = dir.join(&manifest.entry);

    if !entry_path.is_file() {
        return Err(HostError::MissingEntryFile {
            path: dir.to_path_buf(),
            entry: manifest.entry.display().to_string(),
        });
    }

    Ok(ResolvedPackage {
        manifest: Some(manifest),
        root_dir: dir.to_path_buf(),
        entry_path,
        source: dir.to_path_buf(),
    })
}

fn load_archive_package(
    archive_path: &Path,
    cache_dir: &Path,
    host_target: &str,
) -> Result<ResolvedPackage, HostError> {
    let hash8 = file_sha256_prefix8(archive_path)?;

    // 先读取包内 plugin.toml，确定 id/version 后再定位缓存目录
    let file = File::open(archive_path).map_err(|source| HostError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut archive = zip::ZipArchive::new(file).map_err(|source| HostError::Archive {
        path: archive_path.to_path_buf(),
        source,
    })?;

    let manifest_text = {
        let mut manifest_file = archive
            .by_name("plugin.toml")
            .map_err(|_| HostError::MissingManifest {
                path: archive_path.to_path_buf(),
            })?;
        let mut text = String::new();
        manifest_file
            .read_to_string(&mut text)
            .map_err(|source| HostError::Io {
                path: archive_path.to_path_buf(),
                source,
            })?;
        text
    };

    let manifest = PluginManifest::from_toml_str(&manifest_text)?.validate(host_target)?;

    let cache_name = format!("{}-{}-{}", manifest.id, manifest.version, hash8);
    let target_cache_dir = cache_dir.join(&cache_name);
    let ready_marker = target_cache_dir.join(".mmlp-ready");

    if ready_marker.is_file() {
        let entry_path = target_cache_dir.join(&manifest.entry);
        if entry_path.is_file() {
            return Ok(ResolvedPackage {
                manifest: Some(manifest),
                root_dir: target_cache_dir,
                entry_path,
                source: archive_path.to_path_buf(),
            });
        }
    }

    let tempdir = tempfile::Builder::new()
        .prefix(".extract-")
        .tempdir_in(cache_dir)
        .map_err(|source| HostError::Io {
            path: cache_dir.to_path_buf(),
            source,
        })?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|source| HostError::Archive {
            path: archive_path.to_path_buf(),
            source,
        })?;

        let Some(enclosed) = entry.enclosed_name() else {
            return Err(HostError::UnsafeArchiveEntry {
                archive: archive_path.to_path_buf(),
                entry: entry.name().to_string(),
            });
        };

        if enclosed
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        {
            return Err(HostError::UnsafeArchiveEntry {
                archive: archive_path.to_path_buf(),
                entry: entry.name().to_string(),
            });
        }

        let out_path = tempdir.path().join(&enclosed);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|source| HostError::Io {
                path: out_path,
                source,
            })?;
            continue;
        }

        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| HostError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut out_file = File::create(&out_path).map_err(|source| HostError::Io {
            path: out_path.clone(),
            source,
        })?;
        std::io::copy(&mut entry, &mut out_file).map_err(|source| HostError::Io {
            path: out_path,
            source,
        })?;
    }

    let extracted_entry = tempdir.path().join(&manifest.entry);
    if !extracted_entry.is_file() {
        return Err(HostError::MissingEntryFile {
            path: archive_path.to_path_buf(),
            entry: manifest.entry.display().to_string(),
        });
    }

    std::fs::write(tempdir.path().join(".mmlp-ready"), &hash8).map_err(|source| {
        HostError::Io {
            path: tempdir.path().join(".mmlp-ready"),
            source,
        }
    })?;

    let persisted = tempdir.keep();

    if target_cache_dir.exists() {
        let _ = std::fs::remove_dir_all(&persisted);
    } else if let Err(source) = std::fs::rename(&persisted, &target_cache_dir) {
        let _ = std::fs::remove_dir_all(&persisted);
        return Err(HostError::Io {
            path: target_cache_dir,
            source,
        });
    }

    let entry_path = target_cache_dir.join(&manifest.entry);
    if !entry_path.is_file() {
        return Err(HostError::MissingEntryFile {
            path: archive_path.to_path_buf(),
            entry: manifest.entry.display().to_string(),
        });
    }

    Ok(ResolvedPackage {
        manifest: Some(manifest),
        root_dir: target_cache_dir,
        entry_path,
        source: archive_path.to_path_buf(),
    })
}

fn file_sha256_prefix8(path: &Path) -> Result<String, HostError> {
    let file = File::open(path).map_err(|source| HostError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];

    loop {
        let n = reader.read(&mut buf).map_err(|source| HostError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    Ok(hex[..8].to_string())
}

#[allow(dead_code)]
fn _assert_kind_used(_k: PluginKind) {}