#![allow(unsafe_code)]

use plugin_api::{Plugin, PluginContext, PluginError};

#[derive(Default)]
struct HelloPlugin;

impl Plugin for HelloPlugin {
    fn init(&mut self, ctx: &dyn PluginContext) -> Result<(), PluginError> {
        println!(
            "[hello-plugin] plugin initialized (id={}, config={})",
            ctx.id(),
            ctx.config_dir().display()
        );
        Ok(())
    }

    fn dispose(&mut self) {
        println!("[hello-plugin] plugin disposed");
    }
}

plugin_api::export_plugin!(HelloPlugin);