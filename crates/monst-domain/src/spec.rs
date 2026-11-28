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
