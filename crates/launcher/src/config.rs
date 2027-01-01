use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RuntimeConfig {
    pub strict_plugins: bool,
    pub plugins_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            strict_plugins: false,
            plugins_dir: PathBuf::from("runtime/plugins"),
            cache_dir: PathBuf::from("runtime/cache/plugins"),
            config_dir: PathBuf::from("runtime/configs"),
            data_dir: PathBuf::from("runtime/data"),
        }
    }
}

impl RuntimeConfig {
    pub fn load_optional(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Ok(Self::default());
        }

        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;

        toml::from_str(&text)
            .map_err(|e| format!("failed to parse `{}`: {e}", path.display()))
    }
}