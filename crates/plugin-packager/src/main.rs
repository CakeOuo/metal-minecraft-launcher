use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use plugin_manifest::{current_target, PluginKind, PluginManifest, ValidatedManifest};
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[allow(dead_code)]
#[derive(Debug, Error)]
enum PackError {
    #[error("i/o error at `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("manifest error: {0}")]
    Manifest(#[from] plugin_manifest::ManifestError),

    #[error("archive error at `{path}`: {source}")]
    Archive {
        path: PathBuf,
        #[source]
        source: zip::result::ZipError,
    },

    #[error("missing build artifact for entry `{entry}` in `{dir}` (tried target dir `{target_dir}`)")]
    MissingArtifact {
        dir: PathBuf,
        entry: String,
        target_dir: PathBuf,
    },

    #[error("failed to parse Cargo.toml in `{0}`: {1}")]
    CargoManifest(PathBuf, String),

    #[error("archive missing plugin.toml")]
    MissingPackagedManifest,

    #[error("{0}")]
    Other(String),
}

#[derive(Parser)]
#[command(name = "plugin-packager", about = "Package and inspect .mmlp Minecraft launcher plugins")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Validate plugin.toml and entry metadata
    Validate {
        /// Plugin source directory containing plugin.toml
        dir: PathBuf,
        /// Override target triple for validation (defaults to current host)
        #[arg(long)]
        target: Option<String>,
    },
    /// Pack a plugin directory into a .mmlp archive
    Pack {
        /// Plugin source directory
        dir: PathBuf,
        /// Output archive path (default: dist/<id>-<version>.mmlp)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Cargo profile dir to search for build artifacts
        #[arg(long, default_value = "release")]
        profile: String,
        /// Explicit Cargo target directory (default: <dir>/target or workspace target)
        #[arg(long)]
        target_dir: Option<PathBuf>,
        /// Override validation target
        #[arg(long)]
        target: Option<String>,
    },
    /// Inspect a .mmlp/.zip archive
    Inspect {
        archive: PathBuf,
    },
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Validate { dir, target } => cmd_validate(&dir, target.as_deref()),
        Command::Pack {
            dir,
            output,
            profile,
            target_dir,
            target,
        } => cmd_pack(&dir, output, &profile, target_dir, target.as_deref()),
        Command::Inspect { archive } => cmd_inspect(&archive),
    };

    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn read_manifest(dir: &Path, target_override: Option<&str>) -> Result<ValidatedManifest, PackError> {
    let manifest_path = dir.join("plugin.toml");
    let text = fs::read_to_string(&manifest_path).map_err(|source| PackError::Io {
        path: manifest_path.clone(),
        source,
    })?;

    let manifest = PluginManifest::from_toml_str(&text)?;
    let target = target_override
        .map(|s| s.to_string())
        .unwrap_or_else(current_target);

    manifest.validate(&target).map_err(PackError::from)
}

fn cmd_validate(dir: &Path, target: Option<&str>) -> Result<(), PackError> {
    let manifest = read_manifest(dir, target)?;
    println!(
        "OK: id={} version={} kind={:?} entry={} deps={}",
        manifest.id,
        manifest.version,
        manifest.kind,
        manifest.entry.display(),
        manifest.dependencies.len()
    );
    Ok(())
}

fn cmd_inspect(archive_path: &Path) -> Result<(), PackError> {
    let file = File::open(archive_path).map_err(|source| PackError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    let mut archive = ZipArchive::new(file).map_err(|source| PackError::Archive {
        path: archive_path.to_path_buf(),
        source,
    })?;

    let manifest_text = {
        let mut entry = archive
            .by_name("plugin.toml")
            .map_err(|_| PackError::MissingPackagedManifest)?;
        let mut s = String::new();
        entry.read_to_string(&mut s).map_err(|source| PackError::Io {
            path: archive_path.to_path_buf(),
            source,
        })?;
        s
    };

    let parsed = PluginManifest::from_toml_str(&manifest_text)?;
    println!("plugin.toml:\n{manifest_text}");

    println!("entries:");
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|source| PackError::Archive {
            path: archive_path.to_path_buf(),
            source,
        })?;
        println!("  {} ({} bytes)", entry.name(), entry.size());
    }

    let _ = parsed;
    Ok(())
}

fn cmd_pack(
    dir: &Path,
    output: Option<PathBuf>,
    profile: &str,
    target_dir: Option<PathBuf>,
    target_override: Option<&str>,
) -> Result<(), PackError> {
    let manifest = read_manifest(dir, target_override)?;

    let output_path = output.unwrap_or_else(|| {
        PathBuf::from("dist").join(format!(
            "{}-{}.mmlp",
            manifest.id.as_str(),
            manifest.version
        ))
    });

    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent).map_err(|source| PackError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    // 解析实际要放进归档的 entry 字节
    let source_entry = dir.join(&manifest.entry);
    let entry_bytes = if source_entry.is_file() {
        fs::read(&source_entry).map_err(|source| PackError::Io {
            path: source_entry.clone(),
            source,
        })?
    } else {
        let artifact = find_build_artifact(dir, &manifest, profile, target_dir.as_deref())?;
        fs::read(&artifact).map_err(|source| PackError::Io {
            path: artifact,
            source,
        })?
    };

    let tmp_path = output_path.with_extension("mmlp.tmp");
    {
        let file = File::create(&tmp_path).map_err(|source| PackError::Io {
            path: tmp_path.clone(),
            source,
        })?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated);

        // 1. plugin.toml
        let manifest_raw = fs::read_to_string(dir.join("plugin.toml")).map_err(|source| {
            PackError::Io {
                path: dir.join("plugin.toml"),
                source,
            }
        })?;
        zip.start_file("plugin.toml", options)
            .map_err(|source| PackError::Archive {
                path: tmp_path.clone(),
                source,
            })?;
        zip.write_all(manifest_raw.as_bytes())
            .map_err(|source| PackError::Io {
                path: tmp_path.clone(),
                source,
            })?;

        // 2. entry
        let entry_zip_path = normalize_zip_path(&manifest.entry);
        zip.start_file(&entry_zip_path, options)
            .map_err(|source| PackError::Archive {
                path: tmp_path.clone(),
                source,
            })?;
        zip.write_all(&entry_bytes)
            .map_err(|source| PackError::Io {
                path: tmp_path.clone(),
                source,
            })?;

        // 3. assets/（可选）
        let assets_dir = dir.join("assets");
        if assets_dir.is_dir() {
            add_dir_recursive(&mut zip, &assets_dir, "assets", options, &tmp_path)?;
        }

        zip.finish().map_err(|source| PackError::Archive {
            path: tmp_path.clone(),
            source,
        })?;
    }

    if output_path.exists() {
        fs::remove_file(&output_path).map_err(|source| PackError::Io {
            path: output_path.clone(),
            source,
        })?;
    }
    fs::rename(&tmp_path, &output_path).map_err(|source| PackError::Io {
        path: output_path.clone(),
        source,
    })?;

    println!(
        "packed {} -> {} ({} bytes)",
        manifest.id,
        output_path.display(),
        fs::metadata(&output_path)
            .map(|m| m.len())
            .unwrap_or_default()
    );
    Ok(())
}

fn normalize_zip_path(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn add_dir_recursive(
    zip: &mut ZipWriter<File>,
    dir: &Path,
    zip_prefix: &str,
    options: SimpleFileOptions,
    tmp_path: &Path,
) -> Result<(), PackError> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|source| PackError::Io {
            path: dir.to_path_buf(),
            source,
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| PackError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let zip_path = format!("{zip_prefix}/{name_str}");

        if path.is_dir() {
            add_dir_recursive(zip, &path, &zip_path, options, tmp_path)?;
        } else if path.is_file() {
            zip.start_file(&zip_path, options)
                .map_err(|source| PackError::Archive {
                    path: tmp_path.to_path_buf(),
                    source,
                })?;
            let bytes = fs::read(&path).map_err(|source| PackError::Io {
                path: path.clone(),
                source,
            })?;
            zip.write_all(&bytes).map_err(|source| PackError::Io {
                path: tmp_path.to_path_buf(),
                source,
            })?;
        }
    }
    Ok(())
}

/// 当 `<dir>/bin/<entry>` 不存在时，从 Cargo 构建输出里找对应的 cdylib/wasm。
fn find_build_artifact(
    dir: &Path,
    manifest: &ValidatedManifest,
    profile: &str,
    explicit_target_dir: Option<&Path>,
) -> Result<PathBuf, PackError> {
    let crate_name = read_cargo_package_name(dir)?;
    let lib_stem = crate_name.replace('-', "_");

    let candidate_target_dirs: Vec<PathBuf> = if let Some(td) = explicit_target_dir {
        vec![td.to_path_buf()]
    } else {
        vec![
            dir.join("target"),
            // 常见：在 workspace 根运行 pack，target 在 workspace 根
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("target"),
            dir.parent()
                .and_then(|p| p.parent())
                .map(|p| p.join("target"))
                .unwrap_or_else(|| PathBuf::from("target")),
        ]
    };

    let file_candidates: Vec<String> = match manifest.kind {
        PluginKind::Native => {
            let mut v = Vec::new();
            for dir_name in [&lib_stem, &crate_name] {
                if cfg!(target_os = "windows") {
                    v.push(format!("{dir_name}.dll"));
                } else if cfg!(target_os = "macos") {
                    v.push(format!("lib{dir_name}.dylib"));
                } else {
                    v.push(format!("lib{dir_name}.so"));
                }
            }
            v
        }
        PluginKind::Wasm => vec![format!("{lib_stem}.wasm"), format!("{crate_name}.wasm")],
    };

    for base in &candidate_target_dirs {
        let profile_dir = base.join(profile);
        for file_name in &file_candidates {
            let p = profile_dir.join(file_name);
            if p.is_file() {
                return Ok(p);
            }
        }
        // wasm32-wasip1 target 常见路径
        if matches!(manifest.kind, PluginKind::Wasm) {
            let wasm_dir = base.join("wasm32-wasip1").join(profile);
            for file_name in &file_candidates {
                let p = wasm_dir.join(file_name);
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }

    Err(PackError::MissingArtifact {
        dir: dir.to_path_buf(),
        entry: manifest.entry.display().to_string(),
        target_dir: candidate_target_dirs
            .first()
            .cloned()
            .unwrap_or_else(|| dir.join("target")),
    })
}

fn read_cargo_package_name(dir: &Path) -> Result<String, PackError> {
    let cargo_toml = dir.join("Cargo.toml");
    let text = fs::read_to_string(&cargo_toml).map_err(|source| PackError::Io {
        path: cargo_toml.clone(),
        source,
    })?;

    let value: toml::Value =
        toml::from_str(&text).map_err(|e| PackError::CargoManifest(cargo_toml.clone(), e.to_string()))?;

    // 兼容 [package] name 或 [lib] name
    let mut parsed: BTreeMap<String, toml::Value> = BTreeMap::new();
    if let Some(pkg) = value.get("package").and_then(|v| v.as_table()) {
        if let Some(name) = pkg.get("name").and_then(|v| v.as_str()) {
            parsed.insert("name".to_string(), toml::Value::String(name.to_string()));
        }
    }
    if let Some(lib) = value.get("lib").and_then(|v| v.as_table()) {
        if let Some(name) = lib.get("name").and_then(|v| v.as_str()) {
            return Ok(name.to_string());
        }
    }
    if let Some(toml::Value::String(name)) = parsed.get("name") {
        return Ok(name.clone());
    }

    Err(PackError::CargoManifest(
        cargo_toml,
        "missing [package].name or [lib].name".to_string(),
    ))
}