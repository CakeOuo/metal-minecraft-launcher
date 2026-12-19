/// 插件能力声明，宿主在加载时校验，是后续权限模型的基础。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PluginCapability {
    GameDirRead,
    GameDirWrite,
    NetworkAccess,
    ProcessSpawn,
    ArbitraryFs,
}