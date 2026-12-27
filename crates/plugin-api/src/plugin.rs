use std::fmt;

use crate::capability::PluginCapability;
use crate::context::HostContext;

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

pub trait Plugin: Send + Sync {
    fn id(&self) -> PluginId;
    fn name(&self) -> &str;
    fn version(&self) -> &str;

    fn dependencies(&self) -> &[PluginId] {
        &[]
    }

    /// 插件自身声明需要的能力；清单校验后可与此做一致性检查。
    fn capabilities(&self) -> &[PluginCapability] {
        &[]
    }

    fn init(&mut self, ctx: &dyn HostContext) -> Result<(), PluginError>;

    fn dispose(&mut self);
}