use std::rc::Rc;

use dioxus::prelude::*;
use monst_proto::sessions::{
    Claim, Provenance, SessionEvent, SessionEventKind, SessionRun, SessionState, TaskSummary, Usage,
};
use monst_ui_graph::{EdgeKind, GraphNode, WorkGraph};

use super::{
    DecisionEntry, WorkPageData, WorkView, blocker_text, claimed_count, format_spend, short_sha,
    state_badge_class, state_label, verified_label,
};

#[component]
pub(super) fn WorkRail(data: Rc<WorkPageData>, active_run: Option<String>) -> Element {
    let project_id = &data.project_id;
    let runs: Vec<_> = data.snapshot.runs.iter().rev().collect();
    rsx! {
        div { class: "work-rail-section",
            h2 { class: "work-rail-title", "Runs" }
            if runs.is_empty() {
                p { class: "outline-empty", "No staged runs yet." }
            } else {
                ul { class: "work-thread-list",
                    for run in runs {
                        li { key: "{run.run}",
                            {
                                let run_id = run.run.as_str();
                                let href = format!("/projects/{project_id}/runs/{run_id}");
                                let current = active_run.as_deref() == Some(run_id);
                                let badge_class = state_badge_class(run.state, run.blocker.as_ref());
                                let label = state_label(run.state, run.blocker.as_ref());
                                let sub = run.route.as_ref().map_or_else(
                                    || blocker_text(run.blocker.as_ref()).unwrap_or_else(|| run.task.to_string()),
                                    |route| format!("{} · {}", route.account, route.model),
                                );
                                rsx! {
                                    a {
                                        class: "work-thread-link",
                                        href: "{href}",
                                        aria_current: current.then_some("page"),
                                        div { class: "work-thread-top",
                                            span { class: "work-thread-title", "{run.title}" }
                                            span { class: "{badge_class}", "{label}" }
                                        }
                                        span { class: "work-thread-sub mono", "{sub}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        div { class: "work-rail-section",
            h2 { class: "work-rail-title", "Account pool" }
            if data.snapshot.accounts.is_empty() {
                p { class: "outline-empty", "No eligible accounts." }
            } else {
                ul { class: "work-thread-list",
                    for account in &data.snapshot.accounts {
                        li { key: "{account.account}",
                            a {
                                class: "work-thread-link",
                                href: "/projects/{project_id}/settings/accounts",
                                div { class: "work-thread-top",
                                    span { class: "work-thread-title mono", "{account.account}" }
                                    span {
                                        class: if !account.available || account.limited_until_ms.is_some() {
                                            "work-badge is-warning"
                                        } else {
                                            "work-badge is-running"
                                        },
                                        if account.limited_until_ms.is_some() {
                                            "Limited"
                                        } else if account.available {
                                            "{account.active} active"
                                        } else {
                                            "Paused"
                                        }
                                    }
                                }
                                span { class: "work-thread-sub mono", "{format_spend(account.usage)}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn LiveScreen(
    data: Rc<WorkPageData>,
    view: WorkView,
    graph: WorkGraph,
    focus_task: Option<String>,
    inspect_run: Option<String>,
) -> Element {
    let project_id = data.project_id.clone();
    let base = format!("/projects/{project_id}/work");
    let graph_href = format!("{base}?view=graph");
    let list_href = format!("{base}?view=list");

    let active_count = data
        .snapshot
        .runs
        .iter()
        .filter(|run| {
            matches!(
                run.state,
                SessionState::Starting
                    | SessionState::Running
                    | SessionState::PausePending
                    | SessionState::CancelPending
                    | SessionState::Integrating
            )
        })
        .count();
    let blocked_count = data
        .snapshot
        .runs
        .iter()
        .filter(|run| {
            run.blocker.is_some()
                || matches!(
                    run.state,
                    SessionState::RecoveryRequired | SessionState::Parked
                )
        })
        .count();
    let integrated_count = data
        .snapshot
        .runs
        .iter()
        .filter(|run| run.state == SessionState::Integrated)
        .count();
    let total_usage = data
        .snapshot
        .runs
        .iter()
        .fold(Usage::default(), |mut acc, run| {
            acc.cost_microusd = acc.cost_microusd.saturating_add(run.usage.cost_microusd);
            acc
        });

    let is_graph = view == WorkView::Graph;

    rsx! {
        section { class: "work-screen",
            header { class: "work-header",
                div {
                    p { class: "work-eyebrow", "Monstrator" }
                    h1 { "Live work" }
                }
                div { class: "work-header-actions",
                    nav { class: "view-switcher", aria_label: "Work view",
                        a { href: "{list_href}", aria_current: (!is_graph).then_some("page"), "List" }
                        a { href: "{graph_href}", aria_current: is_graph.then_some("page"), "Graph" }
                    }
                    a { class: "work-btn", href: "/projects/{project_id}/sessions", "Stage tasks" }
                }
            }
            StreamBanner { data: data.clone() }
            dl { class: "work-metrics",
                div { dt { "Active workers" } dd { "{active_count}" } }
                div { dt { "Blocked / recovery" } dd { "{blocked_count}" } }
                div { dt { "Integrated" } dd { "{integrated_count}" } }
                div { dt { "Project spend" } dd { class: "mono", "{format_spend(total_usage)}" } }
            }
            if data.snapshot.tasks.is_empty() {
                p { class: "work-empty", "No approved tasks imported for this project." }
            } else if is_graph {
                GraphView { data, graph, focus_task, inspect_run }
            } else {
                ListView { data }
            }
        }
    }
}

#[component]
fn StreamBanner(data: Rc<WorkPageData>) -> Element {
    let seq = data.snapshot.sequence;
    let ts = data.snapshot.timestamp_ms;
    rsx! {
        div {
            class: if data.online { "work-stream-bar" } else { "work-stream-bar is-disconnected" },
            "data-stream-bar": "true",
            role: "status",
            aria_live: "polite",
            span { class: "work-stream-indicator",
                span { class: "work-dot", aria_hidden: "true" }
                span { "data-stream-label": "true",
                    if data.online {
                        "Live daemon stream connected"
                    } else {
                        "Daemon unavailable — frozen at last confirmed state"
                    }
                }
            }
            span { class: "mono",
                span { "data-stream-seq": "true", "seq {seq}" }
                " · "
                span { "data-stream-time": "true", "confirmed ms {ts}" }
            }
        }
    }
}

#[component]
fn GraphView(
    data: Rc<WorkPageData>,
    graph: WorkGraph,
    focus_task: Option<String>,
    inspect_run: Option<String>,
) -> Element {
    let project_id = &data.project_id;
    let width = graph.width;
    let height = graph.height;
    rsx! {
        div { class: "work-legend", aria_label: "Graph edge legend",
            span { class: "work-legend-item",
                span { class: "legend-line", aria_hidden: "true" }
                "{EdgeKind::Dependency.label()}"
            }
            span { class: "work-legend-item",
                span { class: "legend-line is-conflict", aria_hidden: "true" }
                "{EdgeKind::TracedConflict.label()}"
            }
        }
        div { class: "work-graph-stage",
            div {
                class: "work-graph-canvas",
                style: "width:{width}px;height:{height}px;",
                svg {
                    class: "work-graph-edges",
                    width: "{width}",
                    height: "{height}",
                    view_box: "0 0 {width} {height}",
                    "aria-hidden": "true",
                    for edge in &graph.edges {
                        path {
                            class: match edge.kind {
                                EdgeKind::Dependency => "graph-edge is-dependency",
                                EdgeKind::TracedConflict => "graph-edge is-conflict",
                                _ => "graph-edge",
                            },
                            d: "{WorkGraph::edge_path(edge)}",
                        }
                    }
                }
                ol { class: "work-graph-nodes", aria_label: "Approved work graph",
                    for node in &graph.nodes {
                        GraphNodeCard {
                            key: "{node.task}",
                            project_id: project_id.clone(),
                            node: node.clone(),
                            selected: is_node_selected(node, focus_task.as_deref(), inspect_run.as_deref()),
                            seq: data.snapshot.sequence,
                        }
                    }
                }
            }
        }
    }
}

fn is_node_selected(node: &GraphNode, focus_task: Option<&str>, inspect_run: Option<&str>) -> bool {
    if let Some(run_id) = inspect_run
        && node.run.as_ref().is_some_and(|r| r.as_str() == run_id)
    {
        return true;
    }
    focus_task == Some(node.task.as_str())
}

#[component]
fn GraphNodeCard(project_id: String, node: GraphNode, selected: bool, seq: u64) -> Element {
    let run_attr = node
        .run
        .as_ref()
        .map_or_else(String::new, ToString::to_string);
    let badge_class = node.state.map_or("work-badge", |s| {
        state_badge_class(s, node.blocker.as_ref())
    });
    let status = node.state.map_or_else(
        || "Unstarted".to_owned(),
        |s| state_label(s, node.blocker.as_ref()),
    );
    let route_line = node.route.as_ref().map_or_else(
        || {
            blocker_text(node.blocker.as_ref())
                .unwrap_or_else(|| format!("rev {}", short_sha(node.revision.as_str())))
        },
        |route| format!("{} · {}", route.account, route.model),
    );
    let inspect_href = node.run.as_ref().map_or_else(
        || format!("/projects/{project_id}/work?view=graph&task={}", node.task),
        |run| format!("/projects/{project_id}/work?view=graph&inspect={run}"),
    );
    let spec_href = format!("/projects/{project_id}/specs/{}", node.spec_id);
    let snap_sha = node
        .worktree_commit
        .as_ref()
        .map_or("none", |c| short_sha(c.as_str()));

    rsx! {
        li {
            class: if selected { "work-node-card is-selected" } else { "work-node-card" },
            style: "left:{node.x}px;top:{node.y}px;width:{node.width}px;height:{node.height}px;",
            "data-run-id": "{run_attr}",
            div { class: "work-node-head",
                a { class: "work-row-title", href: "{inspect_href}", "{node.title}" }
                span { class: "{badge_class}", "data-run-state": "true", "{status}" }
            }
            div { class: "work-node-meta mono",
                span { "{node.task}" }
                a { href: "{spec_href}", "{node.spec_id}" }
            }
            div { class: "work-node-progress",
                div { "data-run-checkpoints": "true", "{node.claimed_checkpoints} / {node.total_checkpoints} claimed · {verified_label(node.verified_criteria)}" }
                div { class: "work-row-sub mono", "{route_line}" }
            }
            div { class: "work-node-foot mono",
                span { "data-run-spend": "true", "{format_spend(node.usage)} · {snap_sha}" }
                if let Some(run) = &node.run {
                    a { href: "/projects/{project_id}/runs/{run}", "Run →" }
                } else {
                    StartForm {
                        project_id: project_id.clone(),
                        task: node.task.to_string(),
                        request_id: format!("ui-start-{}-{seq}", node.task),
                        compact: true,
                    }
                }
            }
        }
    }
}

#[component]
fn ListView(data: Rc<WorkPageData>) -> Element {
    let project_id = &data.project_id;
    let seq = data.snapshot.sequence;
    rsx! {
        ul { class: "work-list", aria_label: "Live work tasks",
            for task in &data.snapshot.tasks {
                {
                    let run = data
                        .snapshot
                        .runs
                        .iter()
                        .rfind(|r| r.task == task.task);
                    let spec_href = format!("/projects/{project_id}/specs/{}", task.spec_id);
                    let status = run.map_or_else(
                        || "Unstarted".to_owned(),
                        |r| state_label(r.state, r.blocker.as_ref()),
                    );
                    let badge_class = run.map_or("work-badge", |r| {
                        state_badge_class(r.state, r.blocker.as_ref())
                    });
                    let detail_line = run.and_then(|r| {
                        blocker_text(r.blocker.as_ref()).or_else(|| {
                            r.route
                                .as_ref()
                                .map(|rt| format!("{} · {}", rt.account, rt.model))
                        })
                    });
                    let (claimed, total) = run.map_or((0, 0), claimed_count);
                    let verified = verified_label(run.and_then(|r| r.verified_criteria));
                    let spend = format_spend(run.map_or_default(|r| r.usage));
                    let snap_sha = run
                        .and_then(|r| r.worktree_commit.as_ref())
                        .map_or("no snapshot", |c| short_sha(c.as_str()));
                    let run_attr = run.map_or_else(String::new, |r| r.run.to_string());
                    rsx! {
                        li { class: "work-list-row", key: "{task.task}", "data-run-id": "{run_attr}",
                            div { class: "work-row-main",
                                if let Some(r) = run {
                                    a { class: "work-row-title", href: "/projects/{project_id}/runs/{r.run}", "{task.title}" }
                                } else {
                                    span { class: "work-row-title", "{task.title}" }
                                }
                                span { class: "work-row-sub mono",
                                    "{task.task} · "
                                    a { href: "{spec_href}", "{task.spec_id}" }
                                }
                                if let Some(detail) = detail_line {
                                    span { class: "work-row-sub", "{detail}" }
                                }
                            }
                            div {
                                span { class: "{badge_class}", "data-run-state": "true", "{status}" }
                                div { class: "work-row-sub mono", "data-run-checkpoints": "true",
                                    "{claimed} / {total} claimed · {verified}"
                                }
                            }
                            div { class: "work-row-sub mono",
                                span { "data-run-spend": "true", "{spend}" }
                                " · {snap_sha}"
                            }
                            div { class: "work-controls",
                                if let Some(r) = run {
                                    a { class: "work-btn", href: "/projects/{project_id}/work?view=list&inspect={r.run}", "Inspect" }
                                    a { class: "work-btn is-primary", href: "/projects/{project_id}/runs/{r.run}", "Open run" }
                                } else {
                                    StartForm {
                                        project_id: project_id.clone(),
                                        task: task.task.to_string(),
                                        request_id: format!("ui-start-{}-{seq}", task.task),
                                        compact: false,
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn LiveInspector(
    data: Rc<WorkPageData>,
    selected_run: Option<SessionRun>,
    selected_task: Option<TaskSummary>,
) -> Element {
    let project_id = &data.project_id;
    let seq = data.snapshot.sequence;
    if let Some(run) = selected_run {
        let spec_href = format!("/projects/{project_id}/specs/{}", run.spec_id);
        let run_href = format!("/projects/{project_id}/runs/{}", run.run);
        let (claimed, total) = claimed_count(&run);
        let status = state_label(run.state, run.blocker.as_ref());
        let badge_class = state_badge_class(run.state, run.blocker.as_ref());
        rsx! {
            div { class: "inspector-content",
                h2 { "{run.title}" }
                p { span { class: "{badge_class}", "{status}" } }
                dl { class: "work-metadata",
                    div { dt { "Run" } dd { class: "mono", "{run.run}" } }
                    div { dt { "Task" } dd { class: "mono", "{run.task}" } }
                    div { dt { "Canonical spec" } dd { class: "mono", a { href: "{spec_href}", "{run.spec_id}" } } }
                    div { dt { "Source revision" } dd { class: "mono", "{short_sha(run.revision.as_str())}" } }
                    div { dt { "Claimed / Verified" } dd { "{claimed} / {total} claimed · {verified_label(run.verified_criteria)}" } }
                    div {
                        dt { "Route" }
                        dd { class: "mono",
                            {run.route.as_ref().map_or_else(|| "Unassigned".to_owned(), |r| format!("{} · {}", r.account, r.model))}
                        }
                    }
                    div { dt { "Spend" } dd { class: "mono", "{format_spend(run.usage)}" } }
                    if let Some(reason) = blocker_text(run.blocker.as_ref()) {
                        div { dt { "Blocker" } dd { "{reason}" } }
                    }
                }
                RunControls { project_id: project_id.clone(), run: run.clone(), seq }
                div { class: "work-inspector-actions",
                    a { class: "work-btn is-primary", href: "{run_href}", "Open full run detail →" }
                }
            }
        }
    } else if let Some(task) = selected_task {
        let spec_href = format!("/projects/{project_id}/specs/{}", task.spec_id);
        rsx! {
            div { class: "inspector-content",
                h2 { "{task.title}" }
                dl { class: "work-metadata",
                    div { dt { "Task" } dd { class: "mono", "{task.task}" } }
                    div { dt { "Canonical spec" } dd { class: "mono", a { href: "{spec_href}", "{task.spec_id}" } } }
                    div { dt { "Source revision" } dd { class: "mono", "{short_sha(task.revision.as_str())}" } }
                }
                StartForm {
                    project_id: project_id.clone(),
                    task: task.task.to_string(),
                    request_id: format!("ui-start-{}-{seq}", task.task),
                    compact: false,
                }
            }
        }
    } else {
        rsx! {
            div { class: "inspector-content",
                h2 { "Run inspector" }
                p { class: "work-row-sub", "Select a task or run to inspect checkpoints, route, and session controls." }
            }
        }
    }
}

#[component]
pub(super) fn RunDetailScreen(
    data: Rc<WorkPageData>,
    run: SessionRun,
    events: Vec<SessionEvent>,
    decisions: Vec<DecisionEntry>,
) -> Element {
    let project_id = &data.project_id;
    let work_href = format!("/projects/{project_id}/work");
    let spec_href = format!("/projects/{project_id}/specs/{}", run.spec_id);
    let (claimed, total) = claimed_count(&run);
    let status = state_label(run.state, run.blocker.as_ref());
    let badge_class = state_badge_class(run.state, run.blocker.as_ref());
    let seq = data.snapshot.sequence;

    rsx! {
        section { class: "work-screen",
            a { class: "work-btn", href: "{work_href}", "← Live work" }
            header { class: "work-header",
                div {
                    p { class: "work-eyebrow mono", "Run {run.run} · {run.task}" }
                    h1 { "{run.title}" }
                }
                span { class: "{badge_class}", "{status}" }
            }
            StreamBanner { data: data.clone() }
            dl { class: "work-metrics",
                div { dt { "Claimed checkpoints" } dd { "{claimed} / {total}" } }
                div { dt { "Verified criteria" } dd { "{verified_label(run.verified_criteria)}" } }
                div {
                    dt { "Route" }
                    dd { class: "mono",
                        {run.route.as_ref().map_or_else(|| "Unassigned".to_owned(), |r| format!("{} ({})", r.account, r.model))}
                    }
                }
                div {
                    dt { "Spend / Snapshot" }
                    dd { class: "mono",
                        "{format_spend(run.usage)} · {run.worktree_commit.as_ref().map_or(\"none\", |c| short_sha(c.as_str()))}"
                    }
                }
            }
            p { class: "work-row-sub mono",
                "Canonical spec: "
                a { href: "{spec_href}", "{run.spec_id}" }
                " · Source revision: {run.revision}"
            }
            if let Some(reason) = blocker_text(run.blocker.as_ref()) {
                p { class: "work-empty", role: "status", "{reason}" }
            }
            div { class: "work-section",
                h2 { "Session controls" }
                RunControls { project_id: project_id.clone(), run: run.clone(), seq }
            }
            div { class: "work-section",
                h2 { "Checkpoints" }
                if run.checkpoints.is_empty() {
                    p { class: "work-empty", "No durable checkpoints recorded yet." }
                } else {
                    ul { class: "work-cards",
                        for cp in &run.checkpoints {
                            li { class: "work-card", key: "{cp.sequence}",
                                div { class: "work-card-head",
                                    strong { "{cp.step}" }
                                    span { class: "work-badge",
                                        match cp.claim {
                                            Claim::Complete => "Claimed complete",
                                            Claim::Failed => "Claimed failed",
                                            Claim::InProgress => "In progress",
                                            _ => "Claimed",
                                        }
                                    }
                                }
                                div { class: "work-row-sub mono",
                                    "Snapshot {cp.snapshot} · seq #{cp.sequence}"
                                }
                                if cp.criteria.is_empty() {
                                    span { class: "work-badge is-warning", "No linked criterion" }
                                } else {
                                    div { class: "work-row-sub mono",
                                        "Criteria: "
                                        for crit in &cp.criteria {
                                            a { href: "/projects/{project_id}/specs/{crit}", "{crit}" }
                                            " "
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "work-section",
                h2 { "Decisions ledger" }
                if decisions.is_empty() {
                    p { class: "work-empty", "No shared interface or utility decisions recorded." }
                } else {
                    ul { class: "work-cards",
                        for entry in &decisions {
                            li { class: "work-card", key: "{entry.sequence}",
                                div { class: "work-card-head",
                                    strong { "{entry.decision.scope}" }
                                    span { class: "work-badge mono", "{entry.task} · seq #{entry.sequence}" }
                                }
                                p { "{entry.decision.summary}" }
                                if let Some(adr) = &entry.decision.adr {
                                    span { class: "work-row-sub mono", "ADR: {adr.display()}" }
                                }
                            }
                        }
                    }
                }
            }
            div { class: "work-section",
                h2 { "Ordered output and event ledger" }
                if events.is_empty() {
                    p { class: "work-empty", "No session events recorded yet." }
                } else {
                    ol { class: "work-cards",
                        for event in &events {
                            li { class: "work-card", key: "{event.sequence}",
                                div { class: "work-card-head",
                                    span { class: "work-badge mono", "#{event.sequence} · {provenance_label(&event.provenance)}" }
                                    time { class: "work-row-sub mono", "ms {event.timestamp_ms}" }
                                }
                                p { class: "mono", "{event_summary(&event.kind)}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn SessionsScreen(data: Rc<WorkPageData>, focus_task: Option<String>) -> Element {
    let project_id = &data.project_id;
    let seq = data.snapshot.sequence;
    rsx! {
        section { class: "work-screen",
            header { class: "work-header",
                div {
                    p { class: "work-eyebrow", "Monstrator" }
                    h1 { "Sessions" }
                }
                a { class: "work-btn", href: "/projects/{project_id}/work", "← Live work" }
            }
            div { class: "work-section",
                h2 { "Approved tasks" }
                ul { class: "work-list",
                    for task in &data.snapshot.tasks {
                        li {
                            class: "work-list-row",
                            key: "{task.task}",
                            "data-focused": (focus_task.as_deref() == Some(task.task.as_str())).then_some("true"),
                            div { class: "work-row-main",
                                span { class: "work-row-title", "{task.title}" }
                                span { class: "work-row-sub mono",
                                    "{task.task} · "
                                    a { href: "/projects/{project_id}/specs/{task.spec_id}", "{task.spec_id}" }
                                }
                            }
                            span { class: "work-row-sub mono", "rev {short_sha(task.revision.as_str())}" }
                            span { class: "work-row-sub",
                                if task.dependencies.is_empty() {
                                    "No dependencies"
                                } else {
                                    "Deps: {task.dependencies.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(\", \")}"
                                }
                            }
                            StartForm {
                                project_id: project_id.clone(),
                                task: task.task.to_string(),
                                request_id: format!("ui-session-start-{}-{seq}", task.task),
                                compact: false,
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn AccountsScreen(data: Rc<WorkPageData>) -> Element {
    let project_id = &data.project_id;
    rsx! {
        section { class: "work-screen",
            header { class: "work-header",
                div {
                    p { class: "work-eyebrow", "Account pool" }
                    h1 { "Eligible provider accounts" }
                }
                a { class: "work-btn", href: "/projects/{project_id}/work", "← Live work" }
            }
            if data.snapshot.accounts.is_empty() {
                p { class: "work-empty", "No accounts are currently eligible for project {project_id}." }
            } else {
                ul { class: "work-cards",
                    for account in &data.snapshot.accounts {
                        li { class: "work-card", key: "{account.account}",
                            div { class: "work-card-head",
                                strong { class: "mono", "{account.account}" }
                                span {
                                    class: if account.limited_until_ms.is_some() || !account.available {
                                        "work-badge is-warning"
                                    } else {
                                        "work-badge is-running"
                                    },
                                    if let Some(until) = account.limited_until_ms {
                                        "Rate limited until ms {until}"
                                    } else if account.available {
                                        "Available · {account.active} active"
                                    } else {
                                        "Paused by operator"
                                    }
                                }
                            }
                            div { class: "work-row-sub mono",
                                "Usage: {account.usage.input_tokens} in / {account.usage.output_tokens} out · {format_spend(account.usage)}"
                            }
                            form {
                                class: "work-account-form",
                                method: "post",
                                action: "/projects/{project_id}/settings/accounts/{account.account}",
                                input { r#type: "hidden", name: "available", value: if account.available { "false" } else { "true" } }
                                input { r#type: "hidden", name: "project_eligible", value: "true" }
                                button {
                                    class: "work-btn",
                                    r#type: "submit",
                                    "data-requires-daemon": "true",
                                    if account.available { "Pause account" } else { "Enable account" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn StartForm(project_id: String, task: String, request_id: String, compact: bool) -> Element {
    rsx! {
        form { method: "post", action: "/projects/{project_id}/work/commands",
            input { r#type: "hidden", name: "action", value: "start" }
            input { r#type: "hidden", name: "target", value: "{task}" }
            input { r#type: "hidden", name: "request_id", value: "{request_id}" }
            button {
                class: "work-btn is-primary",
                r#type: "submit",
                "data-requires-daemon": "true",
                if compact { "Start" } else { "Start session" }
            }
        }
    }
}

#[component]
fn RunControls(project_id: String, run: SessionRun, seq: u64) -> Element {
    let can_pause = matches!(
        run.state,
        SessionState::Queued | SessionState::Starting | SessionState::Running
    );
    let can_resume = matches!(
        run.state,
        SessionState::Paused | SessionState::RecoveryRequired
    );
    let can_integrate = matches!(run.state, SessionState::MergeQueued | SessionState::Parked);
    let can_cancel = !matches!(
        run.state,
        SessionState::Integrating
            | SessionState::Integrated
            | SessionState::Cancelled
            | SessionState::CancelPending
            | SessionState::Failed
    );
    let run_id = run.run.as_str();
    let action_url = format!("/projects/{project_id}/work/commands");
    rsx! {
        div { class: "work-controls",
            if can_pause {
                form { method: "post", action: "{action_url}",
                    input { r#type: "hidden", name: "action", value: "pause" }
                    input { r#type: "hidden", name: "target", value: "{run_id}" }
                    input { r#type: "hidden", name: "request_id", value: "ui-pause-{run_id}-{seq}" }
                    button { class: "work-btn", r#type: "submit", "data-requires-daemon": "true", "Pause" }
                }
            }
            if can_resume {
                form { method: "post", action: "{action_url}",
                    input { r#type: "hidden", name: "action", value: "resume" }
                    input { r#type: "hidden", name: "target", value: "{run_id}" }
                    input { r#type: "hidden", name: "request_id", value: "ui-resume-{run_id}-{seq}" }
                    button { class: "work-btn is-primary", r#type: "submit", "data-requires-daemon": "true", "Resume" }
                }
            }
            if can_integrate {
                form { method: "post", action: "{action_url}",
                    input { r#type: "hidden", name: "action", value: "integrate" }
                    input { r#type: "hidden", name: "target", value: "{run_id}" }
                    input { r#type: "hidden", name: "request_id", value: "ui-integrate-{run_id}-{seq}" }
                    button { class: "work-btn is-primary", r#type: "submit", "data-requires-daemon": "true", "Integrate" }
                }
            }
            if can_cancel {
                form { method: "post", action: "{action_url}",
                    input { r#type: "hidden", name: "action", value: "cancel" }
                    input { r#type: "hidden", name: "target", value: "{run_id}" }
                    input { r#type: "hidden", name: "request_id", value: "ui-cancel-{run_id}-{seq}" }
                    button { class: "work-btn is-danger", r#type: "submit", "data-requires-daemon": "true", "Cancel" }
                }
            }
        }
    }
}

fn provenance_label(provenance: &Provenance) -> String {
    match provenance {
        Provenance::Scheduler => "Scheduler".to_owned(),
        Provenance::Operator => "Operator".to_owned(),
        Provenance::Worker { route } => format!("Worker ({} · {})", route.account, route.model),
        _ => "System".to_owned(),
    }
}

fn event_summary(kind: &SessionEventKind) -> String {
    match kind {
        SessionEventKind::StateChanged { state, blocker } => {
            let label = state_label(*state, blocker.as_ref());
            blocker_text(blocker.as_ref())
                .map_or(label.clone(), |reason| format!("{label}: {reason}"))
        }
        SessionEventKind::Routed {
            previous,
            route,
            snapshot,
        } => match (previous, snapshot) {
            (Some(prev), Some(snap)) => format!(
                "Failover {} -> {} ({}) at snapshot {}",
                prev.account,
                route.account,
                route.model,
                short_sha(snap.as_str())
            ),
            (Some(prev), None) => format!(
                "Rerouted {} -> {} ({})",
                prev.account, route.account, route.model
            ),
            (None, _) => format!("Routed to {} ({})", route.account, route.model),
        },
        SessionEventKind::Checkpoint { checkpoint } => format!(
            "Checkpoint: {} ({} criteria, snapshot {})",
            checkpoint.step,
            checkpoint.criteria.len(),
            short_sha(checkpoint.snapshot.as_str())
        ),
        SessionEventKind::CheckpointRejected { reason } => {
            format!("Checkpoint rejected: {reason}")
        }
        SessionEventKind::Decision { decision } => {
            format!("Decision [{}]: {}", decision.scope, decision.summary)
        }
        SessionEventKind::Output { text } => text.clone(),
        SessionEventKind::Usage { usage } => format!(
            "Usage: {} in / {} out ({})",
            usage.input_tokens,
            usage.output_tokens,
            format_spend(*usage)
        ),
        SessionEventKind::IntegrationReady { commit } => {
            format!("Integration revalidated at {}", short_sha(commit.as_str()))
        }
        SessionEventKind::RateLimited { reason, until_ms } => {
            format!("Rate limited ({reason}) until ms {until_ms}")
        }
        _ => "Session event".to_owned(),
    }
}
