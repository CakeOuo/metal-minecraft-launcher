use std::any::Any;
use std::fmt;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServiceKey(pub String);

impl ServiceKey {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ServiceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 擦除后的服务对象，插件取回后自行 downcast。
pub type ErasedService = Arc<dyn Any + Send + Sync>;

/// 服务查找结果，为后续“服务暂未就绪”的异步等待语义留出空间。
#[derive(Debug)]
pub enum ServiceLookup {
    Ready(ErasedService),
    /// 服务已被声明依赖，但提供者尚未就绪。
    Pending,
    NotFound,
}