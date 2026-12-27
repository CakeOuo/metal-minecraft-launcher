use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Args {
    pub plugins_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            plugins_dir: PathBuf::from("runtime/plugins"),
            cache_dir: PathBuf::from("runtime/cache/plugins"),
            config_dir: PathBuf::from("runtime/configs"),
            data_dir: PathBuf::from("runtime/data"),
        }
    }
}

impl Args {
    pub fn parse() -> Self {
        let mut args = Self::default();
        let mut iter = std::env::args().skip(1);

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--plugins-dir" | "-p" => {
                    if let Some(v) = iter.next() {
                        args.plugins_dir = PathBuf::from(v);
                    }
                }
                "--cache-dir" => {
                    if let Some(v) = iter.next() {
                        args.cache_dir = PathBuf::from(v);
                    }
                }
                "--config-dir" => {
                    if let Some(v) = iter.next() {
                        args.config_dir = PathBuf::from(v);
                    }
                }
                "--data-dir" => {
                    if let Some(v) = iter.next() {
                        args.data_dir = PathBuf::from(v);
                    }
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

    fn print_help() {
        println!(
            "Usage: launcher [--plugins-dir <PATH>] [--cache-dir <PATH>] [--config-dir <PATH>] [--data-dir <PATH>]\n\
             Defaults:\n\
             \t--plugins-dir  runtime/plugins\n\
             \t--cache-dir    runtime/cache/plugins\n\
             \t--config-dir   runtime/configs\n\
             \t--data-dir     runtime/data"
        );
    }
}