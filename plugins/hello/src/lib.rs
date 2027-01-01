#![allow(unsafe_code)]

use plugin_api::{Plugin, PluginContext, PluginError};
use plugin_macros::plugin;

#[plugin(id = "hello", name = "Hello Plugin", version = "0.1.0")]
#[derive(Default)]
struct HelloPlugin;

impl Plugin for HelloPlugin {
    fn init(&mut self, ctx: &dyn PluginContext) -> Result<(), PluginError> {
        println!(
            "[hello-plugin] initialized id={} config={}",
            ctx.id(),
            ctx.config_dir().display()
        );
        Ok(())
    }

    fn dispose(&mut self) {
        println!("[hello-plugin] disposed");
    }
}