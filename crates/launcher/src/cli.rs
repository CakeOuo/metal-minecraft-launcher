use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Args {
    pub plugins_dir: PathBuf,
}

impl Args {
    pub fn parse() -> Self {
        let mut plugins_dir = PathBuf::from("plugins");
        let mut iter = std::env::args().skip(1);

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--plugins-dir" | "-p" => {
                    if let Some(value) = iter.next() {
                        plugins_dir = PathBuf::from(value);
                    }
                }
                "--help" | "-h" => {
                    println!("Usage: launcher [--plugins-dir <PATH>]");
                    std::process::exit(0);
                }
                other => {
                    eprintln!("unknown argument: {other}");
                    eprintln!("Usage: launcher [--plugins-dir <PATH>]");
                    std::process::exit(2);
                }
            }
        }

        Self { plugins_dir }
    }
}