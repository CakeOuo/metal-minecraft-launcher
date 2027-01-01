use std::path::PathBuf;

use plugin_api::PluginId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStatus {
    Active,
    Rejected(String),
    Superseded { by: String },
}

#[derive(Debug, Clone)]
pub struct PluginDiagnostic {
    pub source: PathBuf,
    pub id: Option<PluginId>,
    pub status: PluginStatus,
}

#[derive(Debug, Clone, Default)]
pub struct LoadReport {
    /// 依赖解析后的尝试加载顺序
    pub order: Vec<PluginId>,
    /// 实际成功初始化的插件
    pub active: Vec<PluginId>,
    /// 被拒绝、被新版本替代或初始化失败的插件诊断
    pub diagnostics: Vec<PluginDiagnostic>,
}