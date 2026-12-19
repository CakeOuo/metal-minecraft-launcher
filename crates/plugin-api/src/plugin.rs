use std::fmt;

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

/// 所有插件必须实现的入口契约。
///
/// 注意：当前原型阶段直接通过 Rust trait 跨动态库传递，
/// 要求宿主与插件使用完全相同的 rustc 版本和配置。
/// 后续需要稳定 ABI 时，再引入 abi_stable 或 C ABI 封装。
pub trait Plugin: Send + Sync {
    fn id(&self) -> PluginId;
    fn name(&self) -> &str;
    fn version(&self) -> &str;

    /// 声明依赖的其他插件 ID；宿主据此做拓扑排序。
    fn dependencies(&self) -> &[PluginId] {
        &[]
    }

    /// 插件被加载后调用，通过 HostContext 接入事件总线和服务注册表。
    fn init(&mut self, ctx: &dyn HostContext) -> Result<(), PluginError>;

    /// 卸载前调用，用于释放资源、取消订阅、注销服务。
    fn dispose(&mut self);
}