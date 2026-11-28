//! Layered DAG layout and projection model for Monstrator live work graphs.

use std::collections::{BTreeMap, BTreeSet};

use monst_proto::{
    sessions::{
        Blocker, Claim, CommitId, Route, RunKey, SessionRun, SessionSnapshot, SessionState,
        TaskKey, TaskSummary, Usage,
    },
    spec::SpecId,
};
use serde::{Deserialize, Serialize};

const NODE_WIDTH: u32 = 280;
const NODE_HEIGHT: u32 = 164;
const COL_GAP: u32 = 76;
const ROW_GAP: u32 = 28;
const PAD_X: u32 = 24;
const PAD_Y: u32 = 24;

/// Relationship category connecting two approved tasks in the live graph.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EdgeKind {
    /// Required prior integration dependency.
    Dependency,
    /// Overlapping traced-file reservation between tasks.
    TracedConflict,
}

impl EdgeKind {
    /// Human-readable edge label for legends and accessible lists.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dependency => "Dependency",
            Self::TracedConflict => "Traced-file conflict",
        }
    }
}

/// A positioned node combining an approved task with its latest session run, if staged.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GraphNode {
    pub task: TaskKey,
    pub spec_id: SpecId,
    pub title: String,
    pub revision: CommitId,
    pub run: Option<RunKey>,
    pub state: Option<SessionState>,
    pub blocker: Option<Blocker>,
    pub route: Option<Route>,
    pub claimed_checkpoints: usize,
    pub total_checkpoints: usize,
    pub verified_criteria: Option<u32>,
    pub worktree_commit: Option<CommitId>,
    pub usage: Usage,
    pub layer: usize,
    pub lane: usize,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A routed edge between two positioned task nodes.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GraphEdge {
    pub from: TaskKey,
    pub to: TaskKey,
    pub kind: EdgeKind,
    pub x1: u32,
    pub y1: u32,
    pub x2: u32,
    pub y2: u32,
}

/// Complete layered work graph ready for SSR SVG + accessible HTML rendering.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct WorkGraph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub width: u32,
    pub height: u32,
}

impl WorkGraph {
    /// Build a deterministic layered DAG from an authoritative project snapshot.
    #[must_use]
    pub fn from_snapshot(snapshot: &SessionSnapshot) -> Self {
        if snapshot.tasks.is_empty() {
            return Self::default();
        }
        let latest_runs = latest_runs_by_task(&snapshot.runs);
        let layers = compute_layers(&snapshot.tasks);
        let mut by_layer: BTreeMap<usize, Vec<&TaskSummary>> = BTreeMap::new();
        for task in &snapshot.tasks {
            let layer = layers.get(&task.task).copied().unwrap_or(0);
            by_layer.entry(layer).or_default().push(task);
        }

        let mut positions: BTreeMap<TaskKey, (u32, u32, usize, usize)> = BTreeMap::new();
        let mut max_rows = 1usize;
        let max_layer = by_layer.keys().next_back().copied().unwrap_or(0);
        for (layer, tasks) in &by_layer {
            max_rows = max_rows.max(tasks.len());
            for (lane, task) in tasks.iter().enumerate() {
                let x = PAD_X
                    .saturating_add(u32::try_from(*layer).unwrap_or(0) * (NODE_WIDTH + COL_GAP));
                let y = PAD_Y
                    .saturating_add(u32::try_from(lane).unwrap_or(0) * (NODE_HEIGHT + ROW_GAP));
                positions.insert(task.task.clone(), (x, y, *layer, lane));
            }
        }

        let nodes = snapshot
            .tasks
            .iter()
            .map(|task| {
                let (x, y, layer, lane) =
                    positions.get(&task.task).copied().unwrap_or((0, 0, 0, 0));
                let run = latest_runs.get(&task.task).copied();
                let claimed_checkpoints = run.map_or(0, |r| {
                    r.checkpoints
                        .iter()
                        .filter(|cp| cp.claim == Claim::Complete)
                        .count()
                });
                GraphNode {
                    task: task.task.clone(),
                    spec_id: task.spec_id.clone(),
                    title: task.title.clone(),
                    revision: task.revision.clone(),
                    run: run.map(|r| r.run.clone()),
                    state: run.map(|r| r.state),
                    blocker: run.and_then(|r| r.blocker.clone()),
                    route: run.and_then(|r| r.route.clone()),
                    claimed_checkpoints,
                    total_checkpoints: run.map_or(0, |r| r.checkpoints.len()),
                    verified_criteria: run.and_then(|r| r.verified_criteria),
                    worktree_commit: run.and_then(|r| r.worktree_commit.clone()),
                    usage: run.map_or_default(|r| r.usage),
                    layer,
                    lane,
                    x,
                    y,
                    width: NODE_WIDTH,
                    height: NODE_HEIGHT,
                }
            })
            .collect();

        let edges = build_edges(&snapshot.tasks, &positions);
        let cols = u32::try_from(max_layer.saturating_add(1)).unwrap_or(1);
        let rows = u32::try_from(max_rows).unwrap_or(1);
        let width = PAD_X * 2 + cols * NODE_WIDTH + cols.saturating_sub(1) * COL_GAP;
        let height = PAD_Y * 2 + rows * NODE_HEIGHT + rows.saturating_sub(1) * ROW_GAP;

        Self {
            nodes,
            edges,
            width,
            height,
        }
    }

    /// Render a smooth cubic SVG path for an edge.
    #[must_use]
    pub fn edge_path(edge: &GraphEdge) -> String {
        match edge.kind {
            EdgeKind::Dependency => {
                let mid_x = edge.x1.saturating_add(edge.x2) / 2;
                format!(
                    "M {} {} C {} {}, {} {}, {} {}",
                    edge.x1, edge.y1, mid_x, edge.y1, mid_x, edge.y2, edge.x2, edge.y2
                )
            }
            EdgeKind::TracedConflict => {
                let ctrl_y = edge.y1.min(edge.y2).saturating_sub(24);
                let mid_x = edge.x1.saturating_add(edge.x2) / 2;
                format!(
                    "M {} {} Q {} {}, {} {}",
                    edge.x1, edge.y1, mid_x, ctrl_y, edge.x2, edge.y2
                )
            }
        }
    }
}

fn latest_runs_by_task(runs: &[SessionRun]) -> BTreeMap<TaskKey, &SessionRun> {
    let mut map = BTreeMap::new();
    for run in runs {
        // Snapshot orders runs by staging order, so later entries override earlier failed/cancelled attempts.
        map.insert(run.task.clone(), run);
    }
    map
}

fn compute_layers(tasks: &[TaskSummary]) -> BTreeMap<TaskKey, usize> {
    let task_map: BTreeMap<&TaskKey, &TaskSummary> =
        tasks.iter().map(|task| (&task.task, task)).collect();
    let mut memo = BTreeMap::new();
    for task in tasks {
        let mut visiting = BTreeSet::new();
        layer_of(&task.task, &task_map, &mut memo, &mut visiting);
    }
    memo
}

fn layer_of(
    key: &TaskKey,
    tasks: &BTreeMap<&TaskKey, &TaskSummary>,
    memo: &mut BTreeMap<TaskKey, usize>,
    visiting: &mut BTreeSet<TaskKey>,
) -> usize {
    if let Some(&cached) = memo.get(key) {
        return cached;
    }
    if !visiting.insert(key.clone()) {
        return 0;
    }
    let layer = tasks.get(key).map_or(0, |task| {
        task.dependencies
            .iter()
            .map(|dep| layer_of(dep, tasks, memo, visiting).saturating_add(1))
            .max()
            .unwrap_or(0)
    });
    visiting.remove(key);
    memo.insert(key.clone(), layer);
    layer
}

fn build_edges(
    tasks: &[TaskSummary],
    positions: &BTreeMap<TaskKey, (u32, u32, usize, usize)>,
) -> Vec<GraphEdge> {
    let mut edges = Vec::new();
    let mut conflict_pairs = BTreeSet::new();

    for task in tasks {
        let Some(&(tx, ty, _, _)) = positions.get(&task.task) else {
            continue;
        };
        for dep in &task.dependencies {
            if let Some(&(fx, fy, _, _)) = positions.get(dep) {
                edges.push(GraphEdge {
                    from: dep.clone(),
                    to: task.task.clone(),
                    kind: EdgeKind::Dependency,
                    x1: fx + NODE_WIDTH,
                    y1: fy + NODE_HEIGHT / 2,
                    x2: tx,
                    y2: ty + NODE_HEIGHT / 2,
                });
            }
        }
        for other in &task.conflicts {
            let pair = if task.task <= *other {
                (task.task.clone(), other.clone())
            } else {
                (other.clone(), task.task.clone())
            };
            if !conflict_pairs.insert(pair.clone()) {
                continue;
            }
            if let (Some(&(ax, ay, _, _)), Some(&(bx, by, _, _))) =
                (positions.get(&pair.0), positions.get(&pair.1))
            {
                edges.push(GraphEdge {
                    from: pair.0,
                    to: pair.1,
                    kind: EdgeKind::TracedConflict,
                    x1: ax + NODE_WIDTH / 2,
                    y1: ay + 8,
                    x2: bx + NODE_WIDTH / 2,
                    y2: by + 8,
                });
            }
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use monst_proto::sessions::{TaskSummary, Usage};

    use super::*;

    #[test]
    fn builds_layered_dependency_and_conflict_edges() -> Result<(), Box<dyn std::error::Error>> {
        let rev: CommitId = "0123456789abcdef0123456789abcdef01234567".parse()?;
        let s1: SpecId = "01M8HJAB278ACJV6XMX2ZMZZXC".parse()?;
        let s2: SpecId = "01M8HJAB27W7EJZSHEGWP4F2KH".parse()?;
        let s3: SpecId = "01M8HJAB27B0J2TMZXA138CM4H".parse()?;
        let t1: TaskKey = "t1".parse()?;
        let t2: TaskKey = "t2".parse()?;
        let t3: TaskKey = "t3".parse()?;

        let snapshot = SessionSnapshot {
            project: "local".parse()?,
            sequence: 1,
            timestamp_ms: 1000,
            tasks: vec![
                TaskSummary {
                    task: t1.clone(),
                    spec_id: s1,
                    title: "Root task".to_owned(),
                    revision: rev.clone(),
                    dependencies: vec![],
                    conflicts: vec![t2.clone()],
                },
                TaskSummary {
                    task: t2.clone(),
                    spec_id: s2,
                    title: "Conflicting task".to_owned(),
                    revision: rev.clone(),
                    dependencies: vec![],
                    conflicts: vec![t1.clone()],
                },
                TaskSummary {
                    task: t3.clone(),
                    spec_id: s3,
                    title: "Dependent task".to_owned(),
                    revision: rev,
                    dependencies: vec![t1.clone()],
                    conflicts: vec![],
                },
            ],
            runs: vec![],
            accounts: vec![],
        };

        let graph = WorkGraph::from_snapshot(&snapshot);
        assert_eq!(graph.nodes.len(), 3);
        let n1 = graph.nodes.iter().find(|n| n.task == t1).ok_or("n1")?;
        let n2 = graph.nodes.iter().find(|n| n.task == t2).ok_or("n2")?;
        let n3 = graph.nodes.iter().find(|n| n.task == t3).ok_or("n3")?;
        assert_eq!(n1.layer, 0);
        assert_eq!(n2.layer, 0);
        assert_eq!(n3.layer, 1);
        assert_eq!(n1.usage, Usage::default());
        assert_eq!(
            graph
                .edges
                .iter()
                .filter(|e| e.kind == EdgeKind::Dependency)
                .count(),
            1
        );
        assert_eq!(
            graph
                .edges
                .iter()
                .filter(|e| e.kind == EdgeKind::TracedConflict)
                .count(),
            1
        );
        Ok(())
    }
}
