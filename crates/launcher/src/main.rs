mod cli;
mod config;

use std::path::PathBuf;
use std::sync::Arc;

use cli::CliOverrides;
use config::RuntimeConfig;
use launcher_contract::ShutdownRequestedEvent;
use plugin_api::EventBusExt;
use plugin_host::{HostPaths, PluginHost};
use tracing_subscriber::EnvFilter;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new("info,plugin_host=debug,event_bus=debug,launcher=debug")
    });

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .init();
}

#[tokio::main]
async fn main() {
    init_tracing();

    let overrides = CliOverrides::parse();
    let default_cfg_path = PathBuf::from("runtime/config.toml");
    let cfg_path = overrides
        .config_path
        .clone()
        .unwrap_or(default_cfg_path);

    let base_cfg = match RuntimeConfig::load_optional(&cfg_path) {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::error!(error = %err, "failed to load runtime config");
            std::process::exit(1);
        }
    };

    let cfg = overrides.apply_to(base_cfg);

    let paths = HostPaths::new(
        &cfg.plugins_dir,
        &cfg.cache_dir,
        &cfg.config_dir,
        &cfg.data_dir,
    );

    tracing::info!(
        plugins_dir = %paths.plugins_dir.display(),
        cache_dir = %paths.cache_dir.display(),
        config_dir = %paths.config_dir.display(),
        data_dir = %paths.data_dir.display(),
        strict_plugins = cfg.strict_plugins,
        "MetalMinecraftLauncher starting"
    );

    let mut host = PluginHost::new();

    // 订阅 ShutdownRequestedEvent，让 UI 插件可以请求优雅退出
    let shutdown_notify = Arc::new(tokio::sync::Notify::new());
    let notify_for_event = Arc::clone(&shutdown_notify);

    host.event_bus()
        .subscribe::<ShutdownRequestedEvent, _>(move |event| {
            tracing::info!(reason = ?event.reason, "shutdown requested via event bus");
            notify_for_event.notify_one();
        });

    let report = match host.load_all_with_report(&paths, cfg.strict_plugins) {
        Ok(report) => report,
        Err(err) => {
            tracing::error!(error = %err, "failed to load plugins");
            std::process::exit(1);
        }
    };

    for diag in &report.diagnostics {
        tracing::warn!(
            source = %diag.source.display(),
            plugin_id = ?diag.id.as_ref().map(|id| id.as_str()),
            status = ?diag.status,
            "plugin diagnostic"
        );
    }

    let active_names: Vec<&str> = report.active.iter().map(|id| id.as_str()).collect();
    tracing::info!(
        active = ?active_names,
        order = ?report.order.iter().map(|id| id.as_str()).collect::<Vec<_>>(),
        rejected = report.diagnostics.len(),
        "plugins initialized"
    );

    // 空白外壳：等待 Ctrl+C 或 ShutdownRequestedEvent
    tokio::select! {
        res = tokio::signal::ctrl_c() => {
            match res {
                Ok(()) => tracing::info!("shutdown signal received (ctrl-c)"),
                Err(err) => tracing::error!(error = %err, "failed to listen for ctrl-c"),
            }
        }
        _ = shutdown_notify.notified() => {
            tracing::info!("shutdown signal received (event)");
        }
    }

    host.shutdown();
    tracing::info!("MetalMinecraftLauncher stopped");
}