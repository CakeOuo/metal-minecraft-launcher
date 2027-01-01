use async_trait::async_trait;
use plugin_api::ServiceKey;

use crate::models::{
    AuthAccount, DownloadOptions, DownloadSummary, DownloadTask, DownloadTaskResult,
    JavaInstallation, LaunchHandle, LaunchOptions, VersionDetails, VersionList,
};

pub type ServiceResult<T> = Result<T, String>;

pub const AUTH_SERVICE_KEY: &str = "auth";
pub const VERSION_SERVICE_KEY: &str = "versions";
pub const DOWNLOAD_SERVICE_KEY: &str = "download";
pub const JAVA_SERVICE_KEY: &str = "java";
pub const LAUNCH_SERVICE_KEY: &str = "launch";

pub fn auth_service_key() -> ServiceKey {
    ServiceKey::new(AUTH_SERVICE_KEY)
}

pub fn version_service_key() -> ServiceKey {
    ServiceKey::new(VERSION_SERVICE_KEY)
}

pub fn download_service_key() -> ServiceKey {
    ServiceKey::new(DOWNLOAD_SERVICE_KEY)
}

pub fn java_service_key() -> ServiceKey {
    ServiceKey::new(JAVA_SERVICE_KEY)
}

pub fn launch_service_key() -> ServiceKey {
    ServiceKey::new(LAUNCH_SERVICE_KEY)
}

#[async_trait]
pub trait AuthService: Send + Sync {
    async fn list_accounts(&self) -> ServiceResult<Vec<AuthAccount>>;
    async fn login_offline(&self, username: &str) -> ServiceResult<AuthAccount>;
    async fn refresh(&self, account: &AuthAccount) -> ServiceResult<AuthAccount>;
}

#[async_trait]
pub trait VersionService: Send + Sync {
    async fn list_versions(&self) -> ServiceResult<VersionList>;
    async fn get_version_details(&self, version_id: &str) -> ServiceResult<VersionDetails>;
}

#[async_trait]
pub trait DownloadService: Send + Sync {
    async fn prepare_version(
        &self,
        details: &VersionDetails,
        options: &DownloadOptions,
    ) -> ServiceResult<DownloadSummary>;

    async fn download_file(&self, task: DownloadTask) -> ServiceResult<DownloadTaskResult>;
}

#[async_trait]
pub trait JavaService: Send + Sync {
    async fn list_java(&self) -> ServiceResult<Vec<JavaInstallation>>;
    async fn find_java(&self, required_major: Option<u32>)
                       -> ServiceResult<JavaInstallation>;
}

#[async_trait]
pub trait LaunchService: Send + Sync {
    async fn launch(&self, options: LaunchOptions) -> ServiceResult<LaunchHandle>;
    async fn is_running(&self, handle: &LaunchHandle) -> ServiceResult<bool>;
    async fn stop(&self, handle: &LaunchHandle) -> ServiceResult<()>;
}