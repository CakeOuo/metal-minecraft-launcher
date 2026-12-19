use std::collections::{HashMap, HashSet};

use plugin_api::PluginId;

use crate::topo::ResolveError;

/// 解析器输入：一个插件的元数据。
/// 只包含拓扑排序所需的最少信息，不持有插件实例。
#[derive(Debug, Clone)]
pub struct PluginSpec {
    pub id: PluginId,
    pub dependencies: Vec<PluginId>,
}

impl PluginSpec {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: PluginId::new(id),
            dependencies: Vec::new(),
        }
    }

    pub fn with_dependencies(
        id: impl Into<String>,
        dependencies: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            id: PluginId::new(id),
            dependencies: dependencies.into_iter().map(PluginId::new).collect(),
        }
    }
}

/// 有向图：边方向为 `被依赖者 -> 依赖者`，
/// 这样 Kahn 拓扑排序的输出顺序就是合法的加载顺序。
pub(crate) struct DependencyGraph {
    pub(crate) nodes: HashSet<PluginId>,
    pub(crate) adj: HashMap<PluginId, Vec<PluginId>>,
    pub(crate) in_degree: HashMap<PluginId, usize>,
}

impl DependencyGraph {
    pub(crate) fn build(specs: Vec<PluginSpec>) -> Result<Self, ResolveError> {
        let mut nodes = HashSet::new();
        let mut specs_by_id: HashMap<PluginId, PluginSpec> = HashMap::new();

        for spec in specs {
            if !nodes.insert(spec.id.clone()) {
                return Err(ResolveError::DuplicatePlugin(spec.id));
            }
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
                if dep == id {
                    return Err(ResolveError::SelfDependency(id.clone()));
                }
                if !nodes.contains(dep) {
                    return Err(ResolveError::MissingDependency {
                        plugin: id.clone(),
                        dependency: dep.clone(),
                    });
                }

                // 边：dep -> id（被依赖者指向依赖者）
                adj.entry(dep.clone()).or_default().push(id.clone());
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