use std::fmt;

use crate::capability::PluginCapability;
use crate::context::PluginContext;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PluginId(pub String);

impl PluginId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug)]
pub enum PluginError {
    InitFailed(String),
    DependencyMissing(PluginId),
    Other(String),
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InitFailed(msg) => write!(f, "plugin init failed: {msg}"),
            Self::DependencyMissing(id) => write!(f, "missing dependency: {id}"),
            Self::Other(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for PluginError {}

/// 插件实现契约。
///
/// 有 `plugin.toml` 时，宿主以清单为权威元数据；
/// 这里的 `id/name/version/dependencies/capabilities` 只作为无清单裸动态库的兼容回退。
pub trait Plugin: Send + Sync {
    fn id(&self) -> PluginId {
        PluginId::new("")
    }

    fn name(&self) -> &str {
        ""
    }

    fn version(&self) -> &str {
        "0.0.0"
    }

    fn dependencies(&self) -> &[PluginId] {
        &[]
    }

    fn capabilities(&self) -> &[PluginCapability] {
        &[]
    }

    fn init(&mut self, ctx: &dyn PluginContext) -> Result<(), PluginError>;

    fn dispose(&mut self);
}