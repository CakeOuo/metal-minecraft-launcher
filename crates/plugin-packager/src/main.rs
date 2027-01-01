use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command as ProcessCommand;

use clap::{Parser, Subcommand};
use plugin_manifest::{current_target, PluginKind, PluginManifest, ValidatedManifest};
use semver::Version;
use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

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

    #[error(
        "missing build artifact for entry `{entry}` in `{dir}` (tried target dir `{target_dir}`)"
    )]
    MissingArtifact {
        dir: PathBuf,
        entry: String,
        target_dir: PathBuf,
    },

    #[error("failed to parse Cargo.toml in `{0}`: {1}")]
    CargoManifest(PathBuf, String),

    #[error("archive missing plugin.toml")]
    MissingPackagedManifest,

    #[error("cargo build failed: {0}")]
    BuildFailed(String),

    #[error("target already exists: `{0}` (use --force to overwrite)")]
    AlreadyExists(PathBuf),

    #[error("invalid install path `{0}`")]
    InvalidInstallPath(PathBuf),

    #[error("plugin `{plugin}` depends on missing plugin `{dependency}`")]
    MissingDependency { plugin: String, dependency: String },

    #[error("plugin `{plugin}` requires `{dependency}` {required}, but found `{found}`")]
    DependencyVersionMismatch {
        plugin: String,
        dependency: String,
        required: String,
        found: String,
    },
}

#[derive(Parser)]
#[command(
    name = "plugin-packager",
    about = "Package and inspect .mmlp Minecraft launcher plugins"
)]
struct Cli {
    #[command(subcommand)]
    command: PackCommand,
}

#[derive(Subcommand)]
enum PackCommand {
    /// Validate plugin.toml and entry metadata
    Validate {
        /// Plugin source directory containing plugin.toml
        dir: PathBuf,
        /// Override target triple for validation (defaults to current host)
        #[arg(long)]
        target: Option<String>,
        /// Optional plugins source dir to verify declared dependencies
        #[arg(long)]
        plugins_dir: Option<PathBuf>,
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
        /// Explicit Cargo target directory
        #[arg(long)]
        target_dir: Option<PathBuf>,
        /// Override validation target
        #[arg(long)]
        target: Option<String>,
        /// Run `cargo build` before packaging
        #[arg(long)]
        build: bool,
    },
    /// Inspect a .mmlp/.zip archive
    Inspect { archive: PathBuf },
    /// Install a .mmlp/.zip or plugin directory into runtime/plugins
    Install {
        path: PathBuf,
        #[arg(long, default_value = "runtime/plugins")]
        plugins_dir: PathBuf,
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = "release")]
        profile: String,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        build: bool,
    },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        PackCommand::Validate {
            dir,
            target,
            plugins_dir,
        } => cmd_validate(&dir, target.as_deref(), plugins_dir.as_deref()).map(|_| ()),
        PackCommand::Pack {
            dir,
            output,
            profile,
            target_dir,
            target,
            build,
        } => cmd_pack(&dir, output, &profile, target_dir, target.as_deref(), build).map(|_| ()),
        PackCommand::Inspect { archive } => cmd_inspect(&archive),
        PackCommand::Install {
            path,
            plugins_dir,
            force,
            profile,
            target,
            build,
        } => cmd_install(
            &path,
            &plugins_dir,
            force,
            &profile,
            target.as_deref(),
            build,
        ),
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
        .map(str::to_string)
        .unwrap_or_else(current_target);

    manifest.validate(&target).map_err(PackError::from)
}

fn read_manifest_from_archive(
    archive: &mut ZipArchive<File>,
    archive_path: &Path,
) -> Result<(String, ValidatedManifest), PackError> {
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
    let validated = parsed.validate(&current_target())?;

    Ok((manifest_text, validated))
}

fn cmd_validate(
    dir: &Path,
    target: Option<&str>,
    plugins_dir: Option<&Path>,
) -> Result<ValidatedManifest, PackError> {
    let manifest = read_manifest(dir, target)?;

    if let Some(pdir) = plugins_dir {
        validate_dependencies_in_dir(&manifest, pdir)?;
    }

    println!(
        "OK: id={} version={} kind={:?} entry={} deps={}",
        manifest.id,
        manifest.version,
        manifest.kind,
        manifest.entry.display(),
        manifest.dependencies.len()
    );

    Ok(manifest)
}

fn validate_dependencies_in_dir(
    manifest: &ValidatedManifest,
    plugins_dir: &Path,
) -> Result<(), PackError> {
    let mut available: BTreeMap<String, Version> = BTreeMap::new();

    if plugins_dir.is_dir() {
        let entries = fs::read_dir(plugins_dir).map_err(|source| PackError::Io {
            path: plugins_dir.to_path_buf(),
            source,
        })?;

        for entry in entries {
            let entry = entry.map_err(|source| PackError::Io {
                path: plugins_dir.to_path_buf(),
                source,
            })?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }

            let manifest_path = path.join("plugin.toml");
            if !manifest_path.is_file() {
                continue;
            }

            let text = fs::read_to_string(&manifest_path).map_err(|source| PackError::Io {
                path: manifest_path.clone(),
                source,
            })?;
            let parsed = PluginManifest::from_toml_str(&text)?;
            let version = Version::parse(&parsed.plugin.version).map_err(|e| {
                PackError::CargoManifest(
                    manifest_path.clone(),
                    format!("invalid version `{}`: {e}", parsed.plugin.version),
                )
            })?;
            available.insert(parsed.plugin.id, version);
        }
    }

    for (dep_id, req) in &manifest.dependencies {
        match available.get(dep_id.as_str()) {
            Some(found) => {
                if !req.matches(found) {
                    return Err(PackError::DependencyVersionMismatch {
                        plugin: manifest.id.to_string(),
                        dependency: dep_id.to_string(),
                        required: req.to_string(),
                        found: found.to_string(),
                    });
                }
            }
            None => {
                return Err(PackError::MissingDependency {
                    plugin: manifest.id.to_string(),
                    dependency: dep_id.to_string(),
                });
            }
        }
    }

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

    let (manifest_text, _validated) = read_manifest_from_archive(&mut archive, archive_path)?;

    println!("plugin.toml:\n{manifest_text}");
    println!("entries:");

    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|source| PackError::Archive {
            path: archive_path.to_path_buf(),
            source,
        })?;
        println!("  {} ({} bytes)", entry.name(), entry.size());
    }

    Ok(())
}

fn cmd_pack(
    dir: &Path,
    output: Option<PathBuf>,
    profile: &str,
    target_dir: Option<PathBuf>,
    target_override: Option<&str>,
    build: bool,
) -> Result<PathBuf, PackError> {
    let manifest = read_manifest(dir, target_override)?;

    if build {
        run_cargo_build(dir, &manifest, profile)?;
    }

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

    let manifest_raw = fs::read_to_string(dir.join("plugin.toml")).map_err(|source| {
        PackError::Io {
            path: dir.join("plugin.toml"),
            source,
        }
    })?;

    let tmp_path = output_path.with_extension("mmlp.tmp");
    write_archive(
        &tmp_path,
        manifest_raw.as_bytes(),
        &normalize_zip_path(&manifest.entry),
        &entry_bytes,
        &dir.join("assets"),
    )?;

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

    Ok(output_path)
}

fn write_archive(
    tmp_path: &Path,
    manifest_raw: &[u8],
    entry_zip_path: &str,
    entry_bytes: &[u8],
    assets_dir: &Path,
) -> Result<(), PackError> {
    let file = File::create(tmp_path).map_err(|source| PackError::Io {
        path: tmp_path.to_path_buf(),
        source,
    })?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    write_bytes_to_zip(&mut zip, "plugin.toml", manifest_raw, options, tmp_path)?;
    write_bytes_to_zip(&mut zip, entry_zip_path, entry_bytes, options, tmp_path)?;

    if assets_dir.is_dir() {
        add_dir_recursive(&mut zip, assets_dir, "assets", options, tmp_path)?;
    }

    zip.finish().map_err(|source| PackError::Archive {
        path: tmp_path.to_path_buf(),
        source,
    })?;

    Ok(())
}

fn write_bytes_to_zip(
    zip: &mut ZipWriter<File>,
    name: &str,
    bytes: &[u8],
    options: SimpleFileOptions,
    tmp_path: &Path,
) -> Result<(), PackError> {
    zip.start_file(name, options)
        .map_err(|source| PackError::Archive {
            path: tmp_path.to_path_buf(),
            source,
        })?;

    zip.write_all(bytes).map_err(|source| PackError::Io {
        path: tmp_path.to_path_buf(),
        source,
    })?;

    Ok(())
}

fn run_cargo_build(
    dir: &Path,
    manifest: &ValidatedManifest,
    profile: &str,
) -> Result<(), PackError> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let mut cmd = ProcessCommand::new(cargo);
    cmd.arg("build");
    cmd.arg("--manifest-path").arg(dir.join("Cargo.toml"));

    let cargo_profile = match profile {
        "debug" | "dev" => "dev",
        other => other,
    };

    if cargo_profile != "dev" {
        cmd.arg("--profile").arg(cargo_profile);
    }

    if matches!(manifest.kind, PluginKind::Wasm) {
        cmd.arg("--target").arg("wasm32-wasip1");
    }

    let status = cmd.status().map_err(|source| PackError::Io {
        path: dir.join("Cargo.toml"),
        source,
    })?;

    if !status.success() {
        return Err(PackError::BuildFailed(format!(
            "cargo build failed for `{}`",
            dir.display()
        )));
    }

    Ok(())
}

fn cmd_install(
    path: &Path,
    plugins_dir: &Path,
    force: bool,
    profile: &str,
    target_override: Option<&str>,
    build: bool,
) -> Result<(), PackError> {
    fs::create_dir_all(plugins_dir).map_err(|source| PackError::Io {
        path: plugins_dir.to_path_buf(),
        source,
    })?;

    if path.is_dir() {
        let manifest = read_manifest(path, target_override)?;
        let output = plugins_dir.join(format!(
            "{}-{}.mmlp",
            manifest.id.as_str(),
            manifest.version
        ));

        if output.exists() && !force {
            return Err(PackError::AlreadyExists(output));
        }

        cmd_pack(path, Some(output), profile, None, target_override, build)?;
        return Ok(());
    }

    if !path.is_file() {
        return Err(PackError::InvalidInstallPath(path.to_path_buf()));
    }

    let file = File::open(path).map_err(|source| PackError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut archive = ZipArchive::new(file).map_err(|source| PackError::Archive {
        path: path.to_path_buf(),
        source,
    })?;

    let (_manifest_text, validated) = read_manifest_from_archive(&mut archive, path)?;

    let file_name = path
        .file_name()
        .ok_or_else(|| PackError::InvalidInstallPath(path.to_path_buf()))?;
    let dest = plugins_dir.join(file_name);

    if dest.exists() && !force {
        return Err(PackError::AlreadyExists(dest));
    }

    let tmp_name = format!("{}.tmp", dest.file_name().unwrap().to_string_lossy());
    let tmp = plugins_dir.join(tmp_name);

    fs::copy(path, &tmp).map_err(|source| PackError::Io {
        path: tmp.clone(),
        source,
    })?;

    if dest.exists() {
        fs::remove_file(&dest).map_err(|source| PackError::Io {
            path: dest.clone(),
            source,
        })?;
    }

    fs::rename(&tmp, &dest).map_err(|source| PackError::Io {
        path: dest.clone(),
        source,
    })?;

    println!(
        "installed {} {} -> {}",
        validated.id,
        validated.version,
        dest.display()
    );

    Ok(())
}

fn normalize_zip_path(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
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
            let bytes = fs::read(&path).map_err(|source| PackError::Io {
                path: path.clone(),
                source,
            })?;
            write_bytes_to_zip(zip, &zip_path, &bytes, options, tmp_path)?;
        }
    }

    Ok(())
}

fn profile_dir_name(profile: &str) -> &str {
    match profile {
        "dev" | "debug" => "debug",
        other => other,
    }
}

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
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("target"),
            dir.parent()
                .and_then(|p| p.parent())
                .map(|p| p.join("target"))
                .unwrap_or_else(|| PathBuf::from("target")),
        ]
    };

    let profile_dir = profile_dir_name(profile);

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
        PluginKind::Wasm => vec![
            format!("{lib_stem}.wasm"),
            format!("{crate_name}.wasm"),
        ],
    };

    for base in &candidate_target_dirs {
        let direct_dir = base.join(profile_dir);
        for file_name in &file_candidates {
            let p = direct_dir.join(file_name);
            if p.is_file() {
                return Ok(p);
            }
        }

        if matches!(manifest.kind, PluginKind::Wasm) {
            let wasm_dir = base.join("wasm32-wasip1").join(profile_dir);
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

    let value: toml::Value = toml::from_str(&text)
        .map_err(|e| PackError::CargoManifest(cargo_toml.clone(), e.to_string()))?;

    if let Some(name) = value
        .get("lib")
        .and_then(|v| v.get("name"))
        .and_then(|v| v.as_str())
    {
        return Ok(name.to_string());
    }

    if let Some(name) = value
        .get("package")
        .and_then(|v| v.get("name"))
        .and_then(|v| v.as_str())
    {
        return Ok(name.to_string());
    }

    Err(PackError::CargoManifest(
        cargo_toml,
        "missing [package].name or [lib].name".to_string(),
    ))
}