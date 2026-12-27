use std::collections::{BTreeSet, HashMap, HashSet};

use plugin_api::PluginId;
use semver::{Version, VersionReq};
use thiserror::Error;

use crate::graph::{DependencyGraph, PluginSpec};
#[cfg(test)]
use crate::graph::PluginDep;

#[derive(Debug, Error)]
pub enum ResolveError {
    #[error("duplicate plugin id: {0}")]
    DuplicatePlugin(PluginId),

    #[error("plugin `{0}` depends on itself")]
    SelfDependency(PluginId),

    #[error("plugin `{plugin}` depends on missing plugin `{dependency}`")]
    MissingDependency {
        plugin: PluginId,
        dependency: PluginId,
    },

    #[error("invalid version requirement `{req}` for dependency `{dependency}`: {reason}")]
    InvalidVersionReq {
        dependency: PluginId,
        req: String,
        reason: String,
    },

    #[error(
        "plugin `{plugin}` requires `{dependency}` {required}, but found version {found}"
    )]
    VersionMismatch {
        plugin: PluginId,
        dependency: PluginId,
        required: VersionReq,
        found: Version,
    },

    #[error("dependency cycle detected: {}", format_cycle(.0))]
    CycleDetected(Vec<PluginId>),
}

fn format_cycle(cycle: &[PluginId]) -> String {
    cycle
        .iter()
        .map(|id| id.as_str())
        .chain(cycle.first().map(|id| id.as_str()))
        .collect::<Vec<_>>()
        .join(" -> ")
}

/// 计算插件加载顺序。
///
/// 同层就绪节点按 `PluginId` 字典序输出，保证确定性。
pub fn resolve(specs: Vec<PluginSpec>) -> Result<Vec<PluginId>, ResolveError> {
    let DependencyGraph {
        nodes,
        adj,
        mut in_degree,
    } = DependencyGraph::build(specs)?;

    let mut ready: BTreeSet<PluginId> = in_degree
        .iter()
        .filter(|(_, deg)| **deg == 0)
        .map(|(id, _)| id.clone())
        .collect();

    let mut order = Vec::with_capacity(nodes.len());

    while let Some(current) = ready.iter().next().cloned() {
        ready.remove(&current);
        order.push(current.clone());

        if let Some(dependents) = adj.get(&current) {
            for dependent in dependents {
                let deg = in_degree.get_mut(dependent).expect("node must exist");
                *deg -= 1;
                if *deg == 0 {
                    ready.insert(dependent.clone());
                }
            }
        }
    }

    if order.len() == nodes.len() {
        return Ok(order);
    }

    let resolved: HashSet<&PluginId> = order.iter().collect();
    let remaining: HashSet<PluginId> = nodes
        .iter()
        .filter(|id| !resolved.contains(*id))
        .cloned()
        .collect();

    let cycle = find_cycle(&remaining, &adj);
    Err(ResolveError::CycleDetected(cycle))
}

fn find_cycle(
    remaining: &HashSet<PluginId>,
    adj: &HashMap<PluginId, Vec<PluginId>>,
) -> Vec<PluginId> {
    let mut visiting: HashSet<PluginId> = HashSet::new();
    let mut visited: HashSet<PluginId> = HashSet::new();
    let mut stack: Vec<PluginId> = Vec::new();

    for start in remaining {
        if visited.contains(start) {
            continue;
        }
        if let Some(cycle) = dfs(start, remaining, adj, &mut visiting, &mut visited, &mut stack) {
            return cycle;
        }
    }

    Vec::new()
}

fn dfs(
    node: &PluginId,
    remaining: &HashSet<PluginId>,
    adj: &HashMap<PluginId, Vec<PluginId>>,
    visiting: &mut HashSet<PluginId>,
    visited: &mut HashSet<PluginId>,
    stack: &mut Vec<PluginId>,
) -> Option<Vec<PluginId>> {
    visiting.insert(node.clone());
    stack.push(node.clone());

    if let Some(neighbors) = adj.get(node) {
        for next in neighbors {
            if !remaining.contains(next) {
                continue;
            }
            if visiting.contains(next) {
                let pos = stack.iter().position(|id| id == next).unwrap_or(0);
                return Some(stack[pos..].to_vec());
            }
            if !visited.contains(next) {
                if let Some(cycle) = dfs(next, remaining, adj, visiting, visited, stack) {
                    return Some(cycle);
                }
            }
        }
    }

    visiting.remove(node);
    visited.insert(node.clone());
    stack.pop();
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_linear_chain() {
        let specs = vec![
            PluginSpec::with_dependencies("a", "0.1.0", [PluginDep::parse("b", "^0.1").unwrap()]),
            PluginSpec::with_dependencies("b", "0.1.0", [PluginDep::parse("c", "^1.0").unwrap()]),
            PluginSpec::new("c", "1.2.0"),
        ];
        let order = resolve(specs).unwrap();
        assert_eq!(
            order,
            vec![PluginId::new("c"), PluginId::new("b"), PluginId::new("a")]
        );
    }

    #[test]
    fn detects_version_mismatch() {
        let specs = vec![
            PluginSpec::with_dependencies("a", "0.1.0", [PluginDep::parse("b", "^2.0").unwrap()]),
            PluginSpec::new("b", "1.0.0"),
        ];
        assert!(matches!(
            resolve(specs).unwrap_err(),
            ResolveError::VersionMismatch { .. }
        ));
    }

    #[test]
    fn detects_cycle() {
        let specs = vec![
            PluginSpec::with_dependencies("a", "0.1.0", [PluginDep::any("b")]),
            PluginSpec::with_dependencies("b", "0.1.0", [PluginDep::any("a")]),
        ];
        assert!(matches!(
            resolve(specs).unwrap_err(),
            ResolveError::CycleDetected(_)
        ));
    }
}