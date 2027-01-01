use serde::{Deserialize, Serialize};

use crate::models::{
    AuthAccount, DownloadProgress, GameExitStatus, GameLogLine, LaunchOptions, VersionSummary,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionListUpdatedEvent {
    pub versions: Vec<VersionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionSelectedEvent {
    pub version_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthAccountChangedEvent {
    pub account: Option<AuthAccount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchRequestedEvent {
    pub options: LaunchOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgressEvent {
    pub progress: DownloadProgress,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameLogEvent {
    pub log: GameLogLine,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameExitedEvent {
    pub status: GameExitStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShutdownRequestedEvent {
    #[serde(default)]
    pub reason: Option<String>,
}