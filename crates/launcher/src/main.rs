mod cli;

use cli::Args;
use plugin_host::{HostPaths, PluginHost};
use tracing_subscriber::EnvFilter;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,plugin_host=debug,event_bus=debug"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .init();
}

#[tokio::main]
async fn main() {
    init_tracing();

    let args = Args::parse();
    let paths = HostPaths::new(
        &args.plugins_dir,
        &args.cache_dir,
        &args.config_dir,
        &args.data_dir,
    );

    tracing::info!(
        plugins_dir = %paths.plugins_dir.display(),
        cache_dir = %paths.cache_dir.display(),
        config_dir = %paths.config_dir.display(),
        data_dir = %paths.data_dir.display(),
        "MetalMinecraftLauncher starting"
    );

    let mut host = PluginHost::new();

    let order = match host.load_all(&paths) {
        Ok(order) => order,
        Err(err) => {
            tracing::error!(error = %err, "failed to load plugins");
            std::process::exit(1);
        }
    };

    let names: Vec<&str> = order.iter().map(|id| id.as_str()).collect();
    tracing::info!(?names, "plugins initialized");

    // 空白外壳：等待退出信号。
    // 后续接入 UI 插件后，可由 UI 插件通过事件通知宿主退出。
    match tokio::signal::ctrl_c().await {
        Ok(()) => tracing::info!("shutdown signal received"),
        Err(err) => tracing::error!(error = %err, "failed to listen for ctrl-c"),
    }

    host.shutdown();
    tracing::info!("MetalMinecraftLauncher stopped");
}