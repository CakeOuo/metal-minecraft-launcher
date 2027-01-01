use plugin_api::PluginId;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("failed to parse plugin.toml: {0}")]
    Parse(String),

    #[error("missing or empty field `{0}`")]
    MissingField(&'static str),

    #[error("invalid plugin id `{0}`")]
    InvalidId(String),

    #[error("invalid semver version `{version}`: {reason}")]
    InvalidVersion { version: String, reason: String },

    #[error("invalid api_version `{version}`: {reason}")]
    InvalidApiVersion { version: String, reason: String },

    #[error("plugin `{plugin}` requires API {required}, host provides {host}")]
    IncompatibleApi {
        plugin: PluginId,
        required: String,
        host: String,
    },

    #[error("unsafe entry path `{0}`: must be relative and stay inside package root")]
    UnsafeEntry(String),

    #[error("plugin `{id}` declares unsupported capability `{capability}`")]
    UnknownCapability { id: String, capability: String },

    #[error("plugin `{id}` has target `{target}`, current host target is `{host}`")]
    TargetMismatch { id: String, target: String, host: String },

    #[error("invalid dependency version requirement `{req}` for `{dependency}`: {reason}")]
    InvalidDependencyReq {
        dependency: String,
        req: String,
        reason: String,
    },

    #[error("plugin `{0}` cannot depend on itself")]
    SelfDependency(String),
    
    #[error("entry `{entry}` does not match plugin kind `{kind}` (expected `{expected}`)")]
    EntryKindMismatch {
        entry: String,
        kind: String,
        expected: String,
    },

    #[error("duplicate capability `{0}`")]
    DuplicateCapability(String),
}