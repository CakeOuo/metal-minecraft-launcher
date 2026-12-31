#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginCapability {
    GameDirRead,
    GameDirWrite,
    NetworkAccess,
    ProcessSpawn,
    ArbitraryFs,
}

impl PluginCapability {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GameDirRead => "GameDirRead",
            Self::GameDirWrite => "GameDirWrite",
            Self::NetworkAccess => "NetworkAccess",
            Self::ProcessSpawn => "ProcessSpawn",
            Self::ArbitraryFs => "ArbitraryFs",
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        match input {
            "GameDirRead" | "game_dir_read" => Some(Self::GameDirRead),
            "GameDirWrite" | "game_dir_write" => Some(Self::GameDirWrite),
            "NetworkAccess" | "network_access" => Some(Self::NetworkAccess),
            "ProcessSpawn" | "process_spawn" => Some(Self::ProcessSpawn),
            "ArbitraryFs" | "arbitrary_fs" => Some(Self::ArbitraryFs),
            _ => None,
        }
    }
}