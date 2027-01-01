/// 当前宿主提供的插件 API 版本。
/// 清单中的 `api_version` 会与此做兼容性检查。
pub const WASM_IMPORT_MODULE: &str = "env";
pub const WASM_IMPORT_LOG: &str = "host_log";

pub const WASM_EXPORT_INIT: &str = "plugin_init";
pub const WASM_EXPORT_DISPOSE: &str = "plugin_dispose";
pub const WASM_EXPORT_HANDLE_EVENT: &str = "plugin_handle_event";
pub const ABI_VERSION: &str = "0.1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiVersion {
    pub major: u32,
    pub minor: u32,
}

impl ApiVersion {
    /// 解析 `major.minor` 或 `major.minor.patch`，patch 会被忽略。
    pub fn parse(input: &str) -> Option<Self> {
        let mut parts = input.split('.');
        let major = parts.next()?.trim().parse().ok()?;
        let minor = parts.next()?.trim().parse().ok()?;

        if let Some(patch) = parts.next() {
            let _: u32 = patch.trim().parse().ok()?;
        }

        if parts.next().is_some() {
            return None;
        }

        Some(Self { major, minor })
    }

    pub fn host() -> Self {
        Self::parse(ABI_VERSION).expect("ABI_VERSION must be valid")
    }

    /// 兼容规则：major 必须相同，且插件要求的 minor 不能高于宿主。
    pub fn is_compatible_with_host(&self) -> bool {
        let host = Self::host();
        self.major == host.major && self.minor <= host.minor
    }
}

/// WASM 插件 -> 宿主 的调用请求。
/// 仅使用标准库类型，序列化由宿主/WASM 边界实现负责。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCall {
    Log {
        level: String,
        message: String,
    },
    PublishEvent {
        event_type: String,
        payload: Vec<u8>,
    },
    GetService {
        key: String,
    },
    RegisterService {
        key: String,
        payload: Vec<u8>,
    },
    PluginConfigDir,
    PluginDataDir,
    CapabilityCheck {
        capability: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostReply {
    Ok,
    Error(String),
    Service(Option<Vec<u8>>),
    Path(String),
}

/// 宿主 -> WASM 插件的调用。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginCall {
    Init {
        config_dir: String,
        data_dir: String,
    },
    Dispose,
    HandleEvent {
        event_type: String,
        payload: Vec<u8>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginReply {
    Ok,
    Error(String),
    EventOut {
        event_type: String,
        payload: Vec<u8>,
    },
}