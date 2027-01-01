use std::path::PathBuf;

use crate::config::RuntimeConfig;

#[derive(Debug, Clone, Default)]
pub struct CliOverrides {
    pub config_path: Option<PathBuf>,
    pub plugins_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub strict_plugins: Option<bool>,
}

impl CliOverrides {
    pub fn parse() -> Self {
        let mut args = Self::default();
        let mut iter = std::env::args().skip(1);

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--config" | "-c" => {
                    if let Some(v) = iter.next() {
                        args.config_path = Some(PathBuf::from(v));
                    }
                }
                "--plugins-dir" | "-p" => {
                    if let Some(v) = iter.next() {
                        args.plugins_dir = Some(PathBuf::from(v));
                    }
                }
                "--cache-dir" => {
                    if let Some(v) = iter.next() {
                        args.cache_dir = Some(PathBuf::from(v));
                    }
                }
                "--config-dir" => {
                    if let Some(v) = iter.next() {
                        args.config_dir = Some(PathBuf::from(v));
                    }
                }
                "--data-dir" => {
                    if let Some(v) = iter.next() {
                        args.data_dir = Some(PathBuf::from(v));
                    }
                }
                "--strict-plugins" => {
                    args.strict_plugins = Some(true);
                }
                "--lenient-plugins" | "--allow-partial" => {
                    args.strict_plugins = Some(false);
                }
                "--help" | "-h" => {
                    Self::print_help();
                    std::process::exit(0);
                }
                other => {
                    eprintln!("unknown argument: {other}");
                    Self::print_help();
                    std::process::exit(2);
                }
            }
        }

        args
    }

    pub fn apply_to(self, mut cfg: RuntimeConfig) -> RuntimeConfig {
        if let Some(v) = self.plugins_dir {
            cfg.plugins_dir = v;
        }
        if let Some(v) = self.cache_dir {
            cfg.cache_dir = v;
        }
        if let Some(v) = self.config_dir {
            cfg.config_dir = v;
        }
        if let Some(v) = self.data_dir {
            cfg.data_dir = v;
        }
        if let Some(v) = self.strict_plugins {
            cfg.strict_plugins = v;
        }
        cfg
    }

    fn print_help() {
        println!(
            "Usage: launcher [OPTIONS]\n\
             Options:\n\
             \t-c, --config <PATH>         Runtime config TOML (default: runtime/config.toml)\n\
             \t-p, --plugins-dir <PATH>    Plugin directory (default: runtime/plugins)\n\
             \t--cache-dir <PATH>          Plugin cache directory (default: runtime/cache/plugins)\n\
             \t--config-dir <PATH>         Plugin config root (default: runtime/configs)\n\
             \t--data-dir <PATH>           Plugin data root (default: runtime/data)\n\
             \t--strict-plugins            Fail fast on any plugin error\n\
             \t--lenient-plugins           Skip bad plugins and continue (default)\n\
             \t-h, --help                  Show help"
        );
    }
}