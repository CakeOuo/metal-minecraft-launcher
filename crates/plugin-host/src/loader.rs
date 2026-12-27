use std::path::{Path, PathBuf};

use crate::error::HostError;

/// 仅扫描顶层裸动态库文件（开发兼容辅助）。
/// 正式扫描请使用 `package::discover_packages`。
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
            let name = entry.file_name();
            if !name.to_string_lossy().ends_with(".disabled") {
                files.push(path);
            }
        }
    }

    files.sort();
    Ok(files)
}

pub(crate) fn is_dynamic_library(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    ext.eq_ignore_ascii_case("dll")
        || ext.eq_ignore_ascii_case("so")
        || ext.eq_ignore_ascii_case("dylib")
}