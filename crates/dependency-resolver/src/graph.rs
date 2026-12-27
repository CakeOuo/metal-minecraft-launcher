use std::collections::{HashMap, HashSet};

use plugin_api::PluginId;
use semver::{Version, VersionReq};

use crate::topo::ResolveError;

#[derive(Debug, Clone)]
pub struct PluginDep {
    pub id: PluginId,
    pub req: VersionReq,
}

impl PluginDep {
    pub fn any(id: impl Into<String>) -> Self {
        Self {
            id: PluginId::new(id),
            req: VersionReq::STAR,
        }
    }

    pub fn parse(id: impl Into<String>, req: &str) -> Result<Self, ResolveError> {
        let id = PluginId::new(id);
        let req = VersionReq::parse(req).map_err(|e| ResolveError::InvalidVersionReq {
            dependency: id.clone(),
            req: req.to_string(),
            reason: e.to_string(),
        })?;
        Ok(Self { id, req })
    }
}

#[derive(Debug, Clone)]
pub struct PluginSpec {
    pub id: PluginId,
    pub version: Version,
    pub dependencies: Vec<PluginDep>,
}

impl PluginSpec {
    pub fn new(id: impl Into<String>, version: impl Into<String>) -> Self {
        let id = PluginId::new(id);
        let version_str = version.into();
        let version = Version::parse(&version_str).unwrap_or_else(|_| Version::new(0, 0, 0));
        Self {
            id,
            version,
            dependencies: Vec::new(),
        }
    }

    pub fn with_dependencies(
        id: impl Into<String>,
        version: impl Into<String>,
        dependencies: impl IntoIterator<Item = PluginDep>,
    ) -> Self {
        let mut spec = Self::new(id, version);
        spec.dependencies = dependencies.into_iter().collect();
        spec
    }
}

pub(crate) struct DependencyGraph {
    pub(crate) nodes: HashSet<PluginId>,
    pub(crate) adj: HashMap<PluginId, Vec<PluginId>>,
    pub(crate) in_degree: HashMap<PluginId, usize>,
}

impl DependencyGraph {
    pub(crate) fn build(specs: Vec<PluginSpec>) -> Result<Self, ResolveError> {
        let mut nodes = HashSet::new();
        let mut versions: HashMap<PluginId, Version> = HashMap::new();
        let mut specs_by_id: HashMap<PluginId, PluginSpec> = HashMap::new();

        for spec in specs {
            if !nodes.insert(spec.id.clone()) {
                return Err(ResolveError::DuplicatePlugin(spec.id));
            }
            versions.insert(spec.id.clone(), spec.version.clone());
            specs_by_id.insert(spec.id.clone(), spec);
        }

        let mut adj: HashMap<PluginId, Vec<PluginId>> = nodes
            .iter()
            .map(|id| (id.clone(), Vec::new()))
            .collect();
        let mut in_degree: HashMap<PluginId, usize> =
            nodes.iter().map(|id| (id.clone(), 0)).collect();

        for (id, spec) in &specs_by_id {
            for dep in &spec.dependencies {
                if &dep.id == id {
                    return Err(ResolveError::SelfDependency(id.clone()));
                }

                let Some(dep_version) = versions.get(&dep.id) else {
                    return Err(ResolveError::MissingDependency {
                        plugin: id.clone(),
                        dependency: dep.id.clone(),
                    });
                };

                if !dep.req.matches(dep_version) {
                    return Err(ResolveError::VersionMismatch {
                        plugin: id.clone(),
                        dependency: dep.id.clone(),
                        required: dep.req.clone(),
                        found: dep_version.clone(),
                    });
                }

                adj.entry(dep.id.clone()).or_default().push(id.clone());
                *in_degree.entry(id.clone()).or_insert(0) += 1;
            }
        }

        Ok(Self {
            nodes,
            adj,
            in_degree,
        })
    }
}