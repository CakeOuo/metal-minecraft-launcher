#![allow(unsafe_code)]

use plugin_api::{HostContext, Plugin, PluginError, PluginId};

struct HelloPlugin;

impl Plugin for HelloPlugin {
    fn id(&self) -> PluginId {
        PluginId::new("hello-plugin")
    }

    fn name(&self) -> &str {
        "Hello Plugin"
    }

    fn version(&self) -> &str {
        "0.1.0"
    }

    fn init(&mut self, _ctx: &dyn HostContext) -> Result<(), PluginError> {
        println!("[hello-plugin] plugin initialized");
        Ok(())
    }

    fn dispose(&mut self) {
        println!("[hello-plugin] plugin disposed");
    }
}

#[unsafe(no_mangle)]
pub extern "Rust" fn create_plugin() -> *mut dyn Plugin {
    Box::into_raw(Box::new(HelloPlugin))
}