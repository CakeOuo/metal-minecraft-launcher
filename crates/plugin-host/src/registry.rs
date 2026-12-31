use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use plugin_api::{ErasedService, ServiceKey, ServiceLookup};

#[derive(Default)]
pub struct ServiceRegistry {
    services: RwLock<HashMap<ServiceKey, ErasedService>>,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, key: ServiceKey, service: ErasedService) {
        let mut map = self
            .services
            .write()
            .expect("service registry lock poisoned");
        map.insert(key, service);
    }

    pub fn get(&self, key: &ServiceKey) -> ServiceLookup {
        let map = self
            .services
            .read()
            .expect("service registry lock poisoned");
        match map.get(key) {
            Some(service) => ServiceLookup::Ready(Arc::clone(service)),
            None => ServiceLookup::NotFound,
        }
    }

    pub fn unregister(&self, key: &ServiceKey) -> Option<ErasedService> {
        let mut map = self
            .services
            .write()
            .expect("service registry lock poisoned");
        map.remove(key)
    }
}