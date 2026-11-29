//! Pure validation and query contract for the authored spec graph.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::future::Future;
use std::path::{Component, Path};

use monst_proto::spec::{SpecDetail, SpecHandle, SpecId, SpecKind, SpecNode};

/// A graph that failed an authored hierarchy invariant.
#[derive(Debug)]
#[non_exhaustive]
pub struct GraphError(String);

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GraphError {}

fn invalid(node: &SpecNode, reason: impl fmt::Display) -> GraphError {
    GraphError(format!(
        "{} ({}): {reason}",
        node.path.display(),
        node.handle
    ))
}

/// A validated collection of authored nodes, ordered by hierarchical handle.
#[derive(Debug)]
pub struct SpecGraph {
    nodes: BTreeMap<SpecHandle, SpecNode>,
    ids: HashMap<SpecId, SpecHandle>,
}

impl SpecGraph {
    /// Validate identities, kinds, paths, edges, and inherited statuses.
    ///
    /// # Errors
    ///
    /// Returns the source and offending value when a graph invariant is violated.
    pub fn new(nodes: impl IntoIterator<Item = SpecNode>) -> Result<Self, GraphError> {
        let mut graph = Self {
            nodes: BTreeMap::new(),
            ids: HashMap::new(),
        };
        for node in nodes {
            graph.insert(node)?;
        }
        for node in graph.nodes.values() {
            graph.validate_parent(node)?;
        }
        Ok(graph)
    }

    fn insert(&mut self, node: SpecNode) -> Result<(), GraphError> {
        if node.handle.kind() != node.kind {
            return Err(invalid(
                &node,
                format_args!("handle disagrees with kind {}", node.kind),
            ));
        }
        if !relative_path(&node.path) {
            return Err(invalid(&node, "expected a repository-relative file path"));
        }
        if node.title.trim().is_empty() {
            return Err(invalid(&node, "missing title"));
        }
        if let Some(other) = self.get(&node.id) {
            return Err(invalid(
                &node,
                format_args!(
                    "duplicate id {} also used by {} in {}",
                    node.id,
                    other.handle,
                    other.path.display()
                ),
            ));
        }
        if let Some(other) = self.nodes.get(&node.handle) {
            return Err(invalid(
                &node,
                format_args!(
                    "duplicate handle {} also used in {}",
                    node.handle,
                    other.path.display()
                ),
            ));
        }
        self.ids.insert(node.id.clone(), node.handle.clone());
        self.nodes.insert(node.handle.clone(), node);
        Ok(())
    }

    fn validate_parent(&self, node: &SpecNode) -> Result<(), GraphError> {
        let parent_handle = node.handle.parent();
        let Some(id) = &node.parent_id else {
            return if let Some(handle) = parent_handle {
                Err(invalid(node, format_args!("missing parent {handle}")))
            } else {
                Ok(())
            };
        };
        let Some(parent) = self.get(id) else {
            return Err(invalid(node, format_args!("unknown parent_id {id}")));
        };
        if parent_handle.as_ref() != Some(&parent.handle) {
            return Err(invalid(
                node,
                format_args!(
                    "handle hierarchy disagrees with parent {} in {}",
                    parent.handle,
                    parent.path.display()
                ),
            ));
        }
        match node.kind {
            SpecKind::Tech if node.path.parent() != parent.path.parent() => Err(invalid(
                node,
                format_args!(
                    "tech spec must be a sibling of its epic in {}",
                    parent.path.display()
                ),
            )),
            SpecKind::Task | SpecKind::Criterion
                if node.path != parent.path || node.status != parent.status =>
            {
                Err(invalid(
                    node,
                    "task and criterion must share their parent's file and authored status",
                ))
            }
            _ => Ok(()),
        }
    }

    /// Iterate through the graph in deterministic hierarchy order.
    pub fn nodes(&self) -> impl ExactSizeIterator<Item = &SpecNode> {
        self.nodes.values()
    }

    /// Get a node by durable ID.
    #[must_use]
    pub fn get(&self, id: &SpecId) -> Option<&SpecNode> {
        self.ids.get(id).and_then(|handle| self.nodes.get(handle))
    }

    /// Find a node by its typed handle.
    #[must_use]
    pub fn by_handle(&self, handle: &SpecHandle) -> Option<&SpecNode> {
        self.nodes.get(handle)
    }

    /// Find a node from a user-supplied handle or ULID.
    #[must_use]
    pub fn resolve(&self, identity: &str) -> Option<&SpecNode> {
        if let Ok(id) = identity.parse::<SpecId>() {
            self.get(&id)
        } else {
            self.by_handle(&identity.parse().ok()?)
        }
    }
}

fn relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// Persistence port for a validated graph and its searchable projection.
pub trait SpecIndex {
    /// Adapter error type.
    type Error: std::error::Error + Send + Sync;

    /// Commit a full graph refresh. Cancelling before commit must retain the last snapshot.
    fn replace(&self, graph: &SpecGraph) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Read the current graph. Cancelling leaves the graph unchanged.
    fn list(&self) -> impl Future<Output = Result<Vec<SpecNode>, Self::Error>> + Send;

    /// Resolve a node and its relationships. Cancelling leaves the graph unchanged.
    fn show(&self, identity: &str) -> impl Future<Output = Result<SpecDetail, Self::Error>> + Send;

    /// Find nodes matching the text query. Cancelling leaves the graph unchanged.
    fn search(
        &self,
        query: &str,
    ) -> impl Future<Output = Result<Vec<SpecNode>, Self::Error>> + Send;
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use monst_proto::spec::{SpecHandle, SpecId, SpecKind, SpecNode, SpecStatus};

    use super::SpecGraph;

    fn node(handle: &str, serial: u8, path: &str, parent: Option<u8>) -> SpecNode {
        let handle: SpecHandle = handle.parse().unwrap();
        SpecNode {
            id: id(serial),
            kind: handle.kind(),
            handle,
            status: SpecStatus::draft(),
            title: "Source title".into(),
            body: "X".into(),
            path: PathBuf::from(path),
            parent_id: parent.map(id),
        }
    }

    fn id(serial: u8) -> SpecId {
        format!("000000000000000000000000{serial:02}")
            .parse()
            .unwrap()
    }

    #[test]
    fn resolves_complete_hierarchy_by_handle_and_id_in_natural_order() {
        let epic_path = "specs/E12-demo/spec.md";
        let tech_path = "specs/E12-demo/TS1-example.md";
        let epic = node("E12", 1, epic_path, None);
        let tech = node("E12.TS1", 2, tech_path, Some(1));
        let task = node("E12.TS1.T1", 3, tech_path, Some(2));
        let criterion = node("E12.TS1.T1.AC1", 4, tech_path, Some(3));
        let graph =
            SpecGraph::new([task.clone(), tech.clone(), criterion.clone(), epic.clone()]).unwrap();

        assert_eq!(
            graph.nodes().collect::<Vec<_>>(),
            [&epic, &tech, &task, &criterion]
        );
        for expected in [&epic, &tech, &task, &criterion] {
            assert_eq!(graph.resolve(expected.handle.as_str()), Some(expected));
            assert_eq!(graph.resolve(expected.id.as_str()), Some(expected));
        }
        assert!(graph.resolve("no such node").is_none());
    }

    #[test]
    fn identifies_conflicting_paths() {
        let origin = node("E1", 1, "specs/E1-one/spec.md", None);
        let id_conflict = node("E3", 1, "specs/E3-two/spec.md", None);
        let handle_conflict = node("E1", 2, "specs/E1-two/spec.md", None);
        for (conflict, reason) in [
            (id_conflict, "duplicate id"),
            (handle_conflict, "duplicate handle"),
        ] {
            let message = SpecGraph::new([origin.clone(), conflict.clone()])
                .unwrap_err()
                .to_string();
            assert!(message.contains(reason), "{message}");
            assert!(message.contains(origin.path.to_str().unwrap()), "{message}");
            assert!(
                message.contains(conflict.path.to_str().unwrap()),
                "{message}"
            );
        }
    }

    #[test]
    fn diagnoses_missing_wrong_and_misplaced_parents() {
        let epic = node("E1", 1, "specs/E1-one/spec.md", None);
        let tech_path = "specs/E1-one/TS1-example.md";
        for (child, reason) in [
            (node("E1.TS1", 2, tech_path, None), "missing parent"),
            (node("E1.TS1", 2, tech_path, Some(3)), "unknown parent_id"),
            (node("E2.TS1", 2, tech_path, Some(1)), "disagrees"),
            (
                node("E1.TS1", 2, "specs/E2-two/TS1-example.md", Some(1)),
                "must be a sibling",
            ),
        ] {
            let message = SpecGraph::new([epic.clone(), child.clone()])
                .unwrap_err()
                .to_string();
            assert!(message.contains(reason), "{message}");
            assert!(message.contains(child.handle.as_str()), "{message}");
        }
    }

    #[test]
    fn rejects_invalid_node_metadata_and_inheritance() {
        let epic = node("E1", 1, "specs/E1-one/spec.md", None);
        let tech_path = "specs/E1-one/TS1-example.md";
        let tech = node("E1.TS1", 2, tech_path, Some(1));
        let mut wrong_status = node("E1.TS1.T1", 3, tech_path, Some(2));
        wrong_status.status = "accepted".parse().unwrap();
        for (invalid, reason) in [
            (
                SpecNode {
                    kind: SpecKind::Task,
                    ..tech.clone()
                },
                "disagrees with kind",
            ),
            (
                SpecNode {
                    path: "../outside.md".into(),
                    ..tech.clone()
                },
                "repository-relative",
            ),
            (
                SpecNode {
                    title: String::new(),
                    ..tech.clone()
                },
                "missing title",
            ),
            (wrong_status, "authored status"),
        ] {
            let message =
                if invalid.kind == SpecKind::Task && invalid.handle.kind() == SpecKind::Task {
                    SpecGraph::new([epic.clone(), tech.clone(), invalid])
                } else {
                    SpecGraph::new([epic.clone(), invalid])
                }
                .unwrap_err()
                .to_string();
            assert!(message.contains(reason), "{message}");
        }
    }
}
