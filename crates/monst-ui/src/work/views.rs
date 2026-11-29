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

#[derive(Clone, PartialEq)]
struct ComposerCommand {
    slash: String,
    action: String,
    target: String,
    label: String,
    detail: String,
    request_id: String,
}

#[component]
pub(super) fn WorkRail(
    data: Rc<WorkPageData>,
    active_run: Option<String>,
    active_task: Option<String>,
    live_view: Option<WorkView>,
) -> Element {
    let project_id = &data.project_id;
    let unstarted_tasks: Vec<_> = data
        .snapshot
        .tasks
        .iter()
        .filter(|task| !data.snapshot.runs.iter().any(|run| run.task == task.task))
        .collect();

    rsx! {
        div { class: "work-rail-section",
            h2 { class: "work-rail-title", "Fleet sessions" }
            {run_list(project_id, &data.snapshot.runs, active_run.as_deref(), live_view)}
        }
        if !unstarted_tasks.is_empty() {
            div { class: "work-rail-section",
                h2 { class: "work-rail-title", "Approved tasks" }
                ul { class: "work-thread-list",
                    for task in unstarted_tasks {
                        WorkRailTaskRow {
                            key: "{task.task}",
                            project_id: project_id.clone(),
                            task: (*task).clone(),
                            active: active_run.is_none()
                                && active_task.as_deref() == Some(task.task.as_str()),
                            live_view,
                        }
                    }
                }
            }
        }
        WorkRailAccounts { data: data.clone() }
    }
}

pub(crate) fn project_sessions(
    project_name: &str,
    project_id: &str,
    runs: &[SessionRun],
    active_run: Option<&str>,
    live_view: Option<WorkView>,
) -> Element {
    rsx! {
        section {
            h2 { "Sessions" }
            details { class: "project-session-group", aria_label: "{project_name}", open: true,
                summary { "{project_name}" }
                {run_list(project_id, runs, active_run, live_view)}
            }
        }
    }
}

fn run_list(
    project_id: &str,
    runs: &[SessionRun],
    active_run: Option<&str>,
    live_view: Option<WorkView>,
) -> Element {
    if runs.is_empty() {
        return rsx! { p { class: "outline-empty", "No staged runs yet." } };
    }
    rsx! {
        ul { class: "work-thread-list",
            for run in runs.iter().rev() {
                WorkRailRunRow {
                    key: "{run.run}",
                    project_id: project_id.to_owned(),
                    run: run.clone(),
                    active: active_run == Some(run.run.as_str()),
                    live_view,
                }
            }
        }
    }
}

#[component]
fn WorkRailRunRow(
    project_id: String,
    run: SessionRun,
    active: bool,
    live_view: Option<WorkView>,
) -> Element {
    let run_id = run.run.as_str();
    let href = match live_view {
        Some(WorkView::Graph) => format!("/projects/{project_id}/work?view=graph&inspect={run_id}"),
        Some(WorkView::List) => format!("/projects/{project_id}/work?view=list&inspect={run_id}"),
        Some(WorkView::Session) => format!("/projects/{project_id}/work?inspect={run_id}"),
        None => format!("/projects/{project_id}/runs/{run_id}"),
    };
    let badge_class = state_badge_class(run.state, run.blocker.as_ref());
    let dot_class = state_dot_class(run.state, run.blocker.is_some());
    let label = state_label(run.state, run.blocker.as_ref());
    let (claimed, total) = claimed_count(&run);
    let sub = run.route.as_ref().map_or_else(
        || blocker_text(run.blocker.as_ref()).unwrap_or_else(|| run.task.to_string()),
        |route| format!("{} · {}", route.account, route.model),
    );
    rsx! {
        li {
            a {
                class: "work-thread-link",
                href: "{href}",
                "data-run-id": "{run_id}",
                aria_current: active.then_some("page"),
                div { class: "work-thread-top",
                    span { class: "work-thread-name",
                        span { class: "{dot_class}", aria_hidden: "true" }
                        span { class: "work-thread-title", "{run.title}" }
                    }
                    span { class: "{badge_class}", "data-run-state": "true", "{label}" }
                }
                div { class: "work-thread-meta mono",
                    span { class: "work-thread-sub", "{sub}" }
                    span { "data-run-checkpoints": "true", "{claimed}/{total}" }
                }
            }
        }
    }
}

#[component]
fn WorkRailTaskRow(
    project_id: String,
    task: TaskSummary,
    active: bool,
    live_view: Option<WorkView>,
) -> Element {
    let href = match live_view {
        Some(WorkView::Graph) => {
            format!("/projects/{project_id}/work?view=graph&task={}", task.task)
        }
        Some(WorkView::List) => format!("/projects/{project_id}/work?view=list&task={}", task.task),
        Some(WorkView::Session) | None => format!("/projects/{project_id}/work?task={}", task.task),
    };
    rsx! {
        li {
            a {
                class: "work-thread-link",
                href: "{href}",
                aria_current: active.then_some("page"),
                div { class: "work-thread-top",
                    span { class: "work-thread-name",
                        span { class: "work-status-dot", aria_hidden: "true" }
                        span { class: "work-thread-title", "{task.title}" }
                    }
                    span { class: "work-badge", "Ready" }
                }
                span { class: "work-thread-sub mono", "{task.task}" }
            }
        }
    }
}

#[component]
fn WorkRailAccounts(data: Rc<WorkPageData>) -> Element {
    let project_id = &data.project_id;
    rsx! {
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
    selected_run: Option<SessionRun>,
    selected_task: Option<TaskSummary>,
    focus_task: Option<String>,
    inspect_run: Option<String>,
) -> Element {
    let project_id = data.project_id.clone();
    let suffix = selection_query_suffix(selected_run.as_ref(), focus_task.as_deref());
    let session_href = format!("/projects/{project_id}/work{suffix}");
    let list_href = with_view_query(&project_id, "list", &suffix);
    let graph_href = with_view_query(&project_id, "graph", &suffix);

    let (active_count, blocked_count, integrated_count, total_usage) = fleet_totals(&data);
    let heading = selected_run.as_ref().map_or_else(
        || {
            selected_task
                .as_ref()
                .map_or_else(|| "Live work".to_owned(), |task| task.title.clone())
        },
        |run| run.title.clone(),
    );

    let subtitle_handle = selected_run
        .as_ref()
        .map(|run| run.task.as_str().to_owned())
        .or_else(|| selected_task.as_ref().map(|task| task.task.to_string()));

    rsx! {
        section { class: "work-workbench",
            header { class: "work-workbench-head",
                div { class: "work-workbench-title",
                    div { class: "work-title-row",
                        h1 { "{heading}" }
                        if let Some(run) = &selected_run {
                            span {
                                class: "{state_badge_class(run.state, run.blocker.as_ref())}",
                                "data-active-run-state": "true",
                                "{state_label(run.state, run.blocker.as_ref())}"
                            }
                        }
                    }
                    if let Some(handle) = subtitle_handle {
                        p { class: "work-row-sub mono",
                            "{handle}"
                            if let Some(run) = &selected_run {
                                " · "
                                a { href: "/projects/{project_id}/runs/{run.run}", "Full ledger →" }
                            }
                        }
                    }
                }
                div { class: "work-header-actions",
                    nav { class: "view-switcher", aria_label: "Work view",
                        a { href: "{session_href}", aria_current: (view == WorkView::Session).then_some("page"), "Session" }
                        a { href: "{list_href}", aria_current: (view == WorkView::List).then_some("page"), "List" }
                        a { href: "{graph_href}", aria_current: (view == WorkView::Graph).then_some("page"), "Graph" }
                    }
                    a { class: "work-btn", href: "/projects/{project_id}/sessions", "Stage tasks" }
                    button {
                        class: "work-btn work-context-toggle",
                        r#type: "button",
                        "data-inspector-toggle": "true",
                        aria_controls: "context-inspector-panel",
                        aria_expanded: "true",
                        aria_label: "Hide run context",
                        "Run context"
                    }
                }
            }
            div { class: "work-status-strip",
                StreamBanner { data: data.clone() }
                dl { class: "work-metrics-inline", aria_label: "Fleet summary",
                    div { dt { "Active" } dd { "{active_count}" } }
                    div { dt { "Blocked" } dd { "{blocked_count}" } }
                    div { dt { "Integrated" } dd { "{integrated_count}" } }
                    div { dt { "Spend" } dd { class: "mono", "{format_spend(total_usage)}" } }
                }
            }
            div { class: "work-stage",
                if data.snapshot.tasks.is_empty() {
                    div { class: "work-conversation-scroll",
                        p { class: "work-empty", "No approved tasks imported for this project." }
                    }
                } else {
                    match view {
                        WorkView::Session => rsx! {
                            ConversationView {
                                data: data.clone(),
                                selected_run: selected_run.clone(),
                                selected_task: selected_task.clone(),
                            }
                        },
                        WorkView::Graph => rsx! {
                            div { class: "work-view-scroll",
                                GraphView { data: data.clone(), graph, focus_task, inspect_run }
                            }
                        },
                        WorkView::List => rsx! {
                            div { class: "work-view-scroll",
                                ListView { data: data.clone() }
                            }
                        },
                    }
                }
            }
            WorkComposer {
                data,
                view,
                selected_run,
                selected_task,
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
            span { class: "mono work-stream-meta",
                span { "data-stream-seq": "true", "seq {seq}" }
                " · "
                span { "data-stream-time": "true", "confirmed ms {ts}" }
            }
        }
    }
}

#[component]
fn ConversationView(
    data: Rc<WorkPageData>,
    selected_run: Option<SessionRun>,
    selected_task: Option<TaskSummary>,
) -> Element {
    let project_id = &data.project_id;
    rsx! {
        div { class: "work-conversation-scroll", "data-conversation-scroll": "true",
            if let Some(run) = selected_run {
                ConversationRunStream {
                    project_id: project_id.clone(),
                    run,
                    task_summary: selected_task,
                    online: data.online,
                }
            } else if let Some(task) = selected_task {
                ConversationTaskBrief {
                    project_id: project_id.clone(),
                    task,
                }
            } else {
                p { class: "work-empty", "Select a fleet session or approved task to inspect activity." }
            }
            button {
                class: "work-jump-bottom",
                r#type: "button",
                "data-jump-bottom": "true",
                hidden: true,
                "New activity ↓"
            }
        }
    }
}

#[component]
fn ConversationRunStream(
    project_id: String,
    run: SessionRun,
    task_summary: Option<TaskSummary>,
    online: bool,
) -> Element {
    let spec_href = format!("/projects/{project_id}/specs/{}", run.spec_id);
    let run_href = format!("/projects/{project_id}/runs/{}", run.run);
    let (claimed, total) = claimed_count(&run);
    rsx! {
        div { class: "chat-thread", "data-conversation-stream": "true",
            article { class: "chat-turn is-operator",
                header { class: "chat-turn-head",
                    span { class: "chat-role-badge", "Approved task" }
                    span { class: "mono", "{run.task}" }
                    a { class: "mono", href: "{spec_href}", "{run.spec_id}" }
                    span { class: "mono", "rev {short_sha(run.revision.as_str())}" }
                }
                p { class: "chat-turn-title", "{run.title}" }
                if let Some(summary) = &task_summary {
                    if !summary.dependencies.is_empty() || !summary.conflicts.is_empty() {
                        div { class: "chat-turn-tags mono",
                            if !summary.dependencies.is_empty() {
                                span { "Deps: {summary.dependencies.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(\", \")}" }
                            }
                            if !summary.conflicts.is_empty() {
                                span { "Conflicts: {summary.conflicts.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(\", \")}" }
                            }
                        }
                    }
                }
                p { class: "chat-turn-foot",
                    "{claimed} / {total} checkpoints claimed · {verified_label(run.verified_criteria)}"
                }
            }
            if run.events.is_empty() {
                div { class: "chat-empty-stream",
                    p {
                        if let Some(reason) = blocker_text(run.blocker.as_ref()) {
                            "{reason}"
                        } else {
                            "Session is {state_label(run.state, run.blocker.as_ref()).to_lowercase()}. Activity and worker output will stream here as events persist."
                        }
                    }
                }
            } else {
                ol { class: "chat-stream", aria_label: "Session activity stream", "data-event-list": "true",
                    for event in &run.events {
                        ConversationEventItem {
                            key: "{event.sequence}",
                            project_id: project_id.clone(),
                            event: event.clone(),
                        }
                    }
                }
            }
            footer { class: "chat-stream-foot",
                span { class: "work-row-sub",
                    if online {
                        "Showing ordered session activity tail."
                    } else {
                        "Stream paused offline at last confirmed state."
                    }
                }
                a { href: "{run_href}", "Open full run ledger & decisions →" }
            }
        }
    }
}

#[component]
fn ConversationTaskBrief(project_id: String, task: TaskSummary) -> Element {
    let spec_href = format!("/projects/{project_id}/specs/{}", task.spec_id);
    rsx! {
        div { class: "chat-thread", "data-conversation-stream": "true",
            article { class: "chat-turn is-operator",
                header { class: "chat-turn-head",
                    span { class: "chat-role-badge", "Approved task" }
                    span { class: "mono", "{task.task}" }
                    a { class: "mono", href: "{spec_href}", "{task.spec_id}" }
                    span { class: "mono", "rev {short_sha(task.revision.as_str())}" }
                }
                p { class: "chat-turn-title", "{task.title}" }
                if !task.dependencies.is_empty() || !task.conflicts.is_empty() {
                    div { class: "chat-turn-tags mono",
                        if !task.dependencies.is_empty() {
                            span { "Deps: {task.dependencies.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(\", \")}" }
                        }
                        if !task.conflicts.is_empty() {
                            span { "Conflicts: {task.conflicts.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(\", \")}" }
                        }
                    }
                }
                p { class: "chat-turn-foot",
                    "Not started yet. Review the spec or start this approved task from the composer below."
                }
            }
        }
    }
}

#[component]
fn ConversationEventItem(project_id: String, event: SessionEvent) -> Element {
    let actor = provenance_label(&event.provenance);
    let seq = event.sequence;
    let ts = event.timestamp_ms;
    match &event.kind {
        SessionEventKind::Output { text } => rsx! {
            li { class: "chat-turn is-worker", "data-event-seq": "{seq}",
                header { class: "chat-turn-head",
                    span { class: "chat-role-badge is-worker", "{actor}" }
                    span { class: "mono", "#{seq}" }
                    time { class: "mono", "data-event-time": "{ts}", "ms {ts}" }
                }
                p { class: "chat-message-body", "{text}" }
            }
        },
        SessionEventKind::Checkpoint { checkpoint } => rsx! {
            li { class: "chat-event is-checkpoint", "data-event-seq": "{seq}",
                header { class: "chat-event-head",
                    strong { "Checkpoint: {checkpoint.step}" }
                    span { class: "work-badge",
                        match checkpoint.claim {
                            Claim::Complete => "Claimed complete",
                            Claim::Failed => "Claimed failed",
                            Claim::InProgress => "In progress",
                            _ => "Claimed",
                        }
                    }
                }
                div { class: "work-row-sub mono",
                    "Snapshot {short_sha(checkpoint.snapshot.as_str())} · #{seq} · "
                    if checkpoint.criteria.is_empty() {
                        span { class: "work-badge is-warning", "No linked criterion" }
                    } else {
                        for crit in &checkpoint.criteria {
                            a { href: "/projects/{project_id}/specs/{crit}", "{crit}" }
                            " "
                        }
                    }
                }
            }
        },
        SessionEventKind::Decision { decision } => rsx! {
            li { class: "chat-event is-decision", "data-event-seq": "{seq}",
                header { class: "chat-event-head",
                    strong { "Decision · {decision.scope}" }
                    span { class: "mono work-row-sub", "#{seq} · {actor}" }
                }
                p { "{decision.summary}" }
                if let Some(adr) = &decision.adr {
                    span { class: "work-row-sub mono", "ADR: {adr.display()}" }
                }
            }
        },
        SessionEventKind::RateLimited { reason, until_ms } => rsx! {
            li { class: "chat-event is-warning", "data-event-seq": "{seq}",
                header { class: "chat-event-head",
                    strong { "Rate limited" }
                    span { class: "mono work-row-sub", "#{seq} · {actor}" }
                }
                p { "{reason} (resets at ms {until_ms})" }
            }
        },
        SessionEventKind::CheckpointRejected { reason } => rsx! {
            li { class: "chat-event is-warning", "data-event-seq": "{seq}",
                header { class: "chat-event-head",
                    strong { "Checkpoint rejected" }
                    span { class: "mono work-row-sub", "#{seq}" }
                }
                p { "{reason}" }
            }
        },
        _ => rsx! {
            li { class: "chat-event is-system", "data-event-seq": "{seq}",
                span { class: "mono work-row-sub", "#{seq} · {actor}" }
                span { class: "chat-event-summary", "{event_summary(&event.kind)}" }
            }
        },
    }
}

#[component]
fn WorkComposer(
    data: Rc<WorkPageData>,
    view: WorkView,
    selected_run: Option<SessionRun>,
    selected_task: Option<TaskSummary>,
) -> Element {
    let project_id = &data.project_id;
    let commands = build_composer_commands(&data, selected_run.as_ref(), selected_task.as_ref());
    let primary = commands.first().cloned();
    let has_commands = !commands.is_empty();
    let return_to = match view {
        WorkView::Session => "work",
        WorkView::List => "work-list",
        WorkView::Graph => "work-graph",
    };

    let target_label = selected_run.as_ref().map_or_else(
        || {
            selected_task.as_ref().map_or_else(
                || "Project".to_owned(),
                |task| format!("Task {}", task.task),
            )
        },
        |run| {
            format!(
                "Run {} · {}",
                run.task,
                state_label(run.state, run.blocker.as_ref())
            )
        },
    );
    let available_accounts = data
        .snapshot
        .accounts
        .iter()
        .filter(|account| account.available && account.limited_until_ms.is_none())
        .count();
    let total_accounts = data.snapshot.accounts.len();

    let default_action = primary
        .as_ref()
        .map_or_else(String::new, |cmd| cmd.action.clone());
    let default_target = primary
        .as_ref()
        .map_or_else(String::new, |cmd| cmd.target.clone());
    let default_request_id = primary
        .as_ref()
        .map_or_else(String::new, |cmd| cmd.request_id.clone());
    let default_label = primary
        .as_ref()
        .map_or("No action available", |cmd| cmd.label.as_str());

    let spec_link = selected_run
        .as_ref()
        .map(|run| {
            (
                run.spec_id.to_string(),
                short_sha(run.revision.as_str()).to_owned(),
            )
        })
        .or_else(|| {
            selected_task.as_ref().map(|task| {
                (
                    task.spec_id.to_string(),
                    short_sha(task.revision.as_str()).to_owned(),
                )
            })
        });

    rsx! {
        div { class: "work-composer-dock",
            form {
                class: "work-composer",
                method: "post",
                action: "/projects/{project_id}/work/commands",
                "data-work-composer": "true",
                input { r#type: "hidden", name: "action", value: "{default_action}", "data-composer-action": "true" }
                input { r#type: "hidden", name: "target", value: "{default_target}", "data-composer-target": "true" }
                input { r#type: "hidden", name: "request_id", value: "{default_request_id}", "data-composer-request-id": "true" }
                input { r#type: "hidden", name: "return_to", value: "{return_to}" }

                div { class: "composer-context-bar",
                    span { class: "composer-chip mono", "{target_label}" }
                    span {
                        class: "composer-chip",
                        title: "E5 runs pre-approved spec tasks via typed daemon commands; freeform worker chat is not exposed in E5.",
                        "Approved commands only"
                    }
                    if !data.online {
                        span { class: "composer-chip is-warning", "data-composer-offline": "true", "Daemon offline — commands paused" }
                    } else {
                        span { class: "composer-chip is-warning", "data-composer-offline": "true", hidden: true, "Daemon offline — commands paused" }
                    }
                }

                div { class: "composer-input-wrap",
                    ul {
                        id: "composer-command-menu",
                        class: "composer-slash-menu",
                        role: "listbox",
                        aria_label: "Approved session commands",
                        "data-composer-menu": "true",
                        hidden: true,
                        for (index, cmd) in commands.iter().enumerate() {
                            li {
                                key: "{cmd.slash}-{cmd.target}",
                                role: "option",
                                class: if index == 0 { "composer-slash-item is-active" } else { "composer-slash-item" },
                                tabindex: "-1",
                                "data-cmd-slash": "{cmd.slash}",
                                "data-cmd-action": "{cmd.action}",
                                "data-cmd-target": "{cmd.target}",
                                "data-cmd-label": "{cmd.label}",
                                "data-cmd-request-id": "{cmd.request_id}",
                                span { class: "mono composer-slash-code", "{cmd.slash}" }
                                span { class: "composer-slash-title", "{cmd.label}" }
                                span { class: "composer-slash-detail", "{cmd.detail}" }
                            }
                        }
                    }
                    input {
                        class: "composer-command-input",
                        r#type: "text",
                        role: "combobox",
                        aria_autocomplete: "list",
                        autocomplete: "off",
                        placeholder: if has_commands {
                            "Type / for approved commands (/start, /pause, /resume, /integrate, /cancel)…"
                        } else {
                            "No approved session commands available in this state"
                        },
                        aria_label: "Approved session command",
                        aria_controls: "composer-command-menu",
                        aria_expanded: "false",
                        "data-composer-input": "true",
                        disabled: !has_commands,
                    }
                }

                p {
                    class: "composer-feedback",
                    role: "status",
                    aria_live: "polite",
                    "data-composer-feedback": "true",
                    hidden: true,
                }

                div { class: "composer-footer",
                    div { class: "composer-controls",
                        select {
                            class: "composer-select",
                            aria_label: "Select approved command",
                            "data-composer-select": "true",
                            disabled: !has_commands,
                            if commands.is_empty() {
                                option { value: "", "No available command" }
                            } else {
                                for cmd in &commands {
                                    option {
                                        value: "{cmd.action}:{cmd.target}",
                                        "data-cmd-label": "{cmd.label}",
                                        "data-cmd-request-id": "{cmd.request_id}",
                                        "{cmd.slash} — {cmd.label}"
                                    }
                                }
                            }
                        }
                        a { class: "composer-meta-link mono", href: "/projects/{project_id}/settings/accounts",
                            "{available_accounts}/{total_accounts} accounts"
                        }
                        if let Some((spec_id, rev)) = spec_link {
                            a { class: "composer-meta-link mono", href: "/projects/{project_id}/specs/{spec_id}",
                                "rev {rev}"
                            }
                        }
                    }
                    div { class: "composer-actions",
                        button {
                            class: "work-btn is-primary composer-submit",
                            r#type: "submit",
                            "data-requires-daemon": "true",
                            "data-composer-submit": "true",
                            "data-no-command": (!has_commands).then_some("true"),
                            disabled: !data.online || !has_commands,
                            "{default_label}"
                        }
                    }
                }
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
                        return_to: Some("work-graph".to_owned()),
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
                ListTaskRow {
                    key: "{task.task}",
                    project_id: project_id.clone(),
                    task: task.clone(),
                    run: data.snapshot.runs.iter().rfind(|r| r.task == task.task).cloned(),
                    seq,
                }
            }
        }
    }
}

#[component]
fn ListTaskRow(
    project_id: String,
    task: TaskSummary,
    run: Option<SessionRun>,
    seq: u64,
) -> Element {
    let spec_href = format!("/projects/{project_id}/specs/{}", task.spec_id);
    let status = run.as_ref().map_or_else(
        || "Unstarted".to_owned(),
        |r| state_label(r.state, r.blocker.as_ref()),
    );
    let badge_class = run.as_ref().map_or("work-badge", |r| {
        state_badge_class(r.state, r.blocker.as_ref())
    });
    let detail_line = run.as_ref().and_then(|r| {
        blocker_text(r.blocker.as_ref()).or_else(|| {
            r.route
                .as_ref()
                .map(|rt| format!("{} · {}", rt.account, rt.model))
        })
    });
    let (claimed, total) = run.as_ref().map_or((0, 0), claimed_count);
    let verified = verified_label(run.as_ref().and_then(|r| r.verified_criteria));
    let spend = format_spend(run.as_ref().map_or_default(|r| r.usage));
    let snap_sha = run
        .as_ref()
        .and_then(|r| r.worktree_commit.as_ref())
        .map_or("no snapshot", |c| short_sha(c.as_str()));
    let run_attr = run.as_ref().map_or_else(String::new, |r| r.run.to_string());

    rsx! {
        li { class: "work-list-row", "data-run-id": "{run_attr}",
            div { class: "work-row-main",
                if let Some(r) = &run {
                    a { class: "work-row-title", href: "/projects/{project_id}/work?inspect={r.run}", "{task.title}" }
                } else {
                    a { class: "work-row-title", href: "/projects/{project_id}/work?task={task.task}", "{task.title}" }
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
                if let Some(r) = &run {
                    a { class: "work-btn", href: "/projects/{project_id}/work?view=list&inspect={r.run}", "Inspect" }
                    a { class: "work-btn is-primary", href: "/projects/{project_id}/runs/{r.run}", "Open run" }
                } else {
                    StartForm {
                        project_id: project_id.clone(),
                        task: task.task.to_string(),
                        request_id: format!("ui-start-{}-{seq}", task.task),
                        compact: false,
                        return_to: Some("work-list".to_owned()),
                    }
                }
            }
        }
    }
}

#[component]
pub(super) fn LiveInspector(
    data: Rc<WorkPageData>,
    view: WorkView,
    selected_run: Option<SessionRun>,
    selected_task: Option<TaskSummary>,
) -> Element {
    let project_id = &data.project_id;
    let seq = data.snapshot.sequence;
    let return_to = match view {
        WorkView::Session => "work",
        WorkView::List => "work-list",
        WorkView::Graph => "work-graph",
    };

    if let Some(run) = selected_run {
        let spec_href = format!("/projects/{project_id}/specs/{}", run.spec_id);
        let run_href = format!("/projects/{project_id}/runs/{}", run.run);
        let (claimed, total) = claimed_count(&run);
        let status = state_label(run.state, run.blocker.as_ref());
        let badge_class = state_badge_class(run.state, run.blocker.as_ref());
        let snap_sha = run
            .worktree_commit
            .as_ref()
            .map_or("none", |c| short_sha(c.as_str()));

        rsx! {
            div { class: "inspector-content",
                div { class: "inspector-head",
                    h2 { "{run.title}" }
                    button {
                        class: "work-btn work-btn-sm inspector-close-btn",
                        r#type: "button",
                        "data-inspector-toggle": "true",
                        aria_label: "Hide run context",
                        "Hide"
                    }
                }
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
                    div { dt { "Spend · Snapshot" } dd { class: "mono", "{format_spend(run.usage)} · {snap_sha}" } }
                    if let Some(reason) = blocker_text(run.blocker.as_ref()) {
                        div { dt { "Blocker" } dd { "{reason}" } }
                    }
                }
                RunControls {
                    project_id: project_id.clone(),
                    run: run.clone(),
                    seq,
                    return_to: Some(return_to.to_owned()),
                }
                if !run.checkpoints.is_empty() {
                    div { class: "inspector-checkpoints",
                        h3 { "Recent checkpoints" }
                        ul { class: "inspector-cp-list",
                            for cp in run.checkpoints.iter().rev().take(3) {
                                li { key: "{cp.sequence}",
                                    span { "{cp.step}" }
                                    span { class: "mono work-row-sub",
                                        "{short_sha(cp.snapshot.as_str())} · #{cp.sequence}"
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "work-inspector-actions",
                    a { class: "work-btn is-primary", href: "{run_href}", "Open full run detail →" }
                }
            }
        }
    } else if let Some(task) = selected_task {
        let spec_href = format!("/projects/{project_id}/specs/{}", task.spec_id);
        rsx! {
            div { class: "inspector-content",
                div { class: "inspector-head",
                    h2 { "{task.title}" }
                    button {
                        class: "work-btn work-btn-sm inspector-close-btn",
                        r#type: "button",
                        "data-inspector-toggle": "true",
                        aria_label: "Hide run context",
                        "Hide"
                    }
                }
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
                    return_to: Some(return_to.to_owned()),
                }
            }
        }
    } else {
        rsx! {
            div { class: "inspector-content",
                h2 { "Run context" }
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
    let work_href = format!("/projects/{project_id}/work?inspect={}", run.run);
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
                RunControls { project_id: project_id.clone(), run: run.clone(), seq, return_to: None }
            }
            RunCheckpointsSection { project_id: project_id.clone(), run }
            RunDecisionsSection { decisions }
            RunEventsSection { events }
        }
    }
}

#[component]
fn RunCheckpointsSection(project_id: String, run: SessionRun) -> Element {
    rsx! {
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
    }
}

#[component]
fn RunDecisionsSection(decisions: Vec<DecisionEntry>) -> Element {
    rsx! {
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
    }
}

#[component]
fn RunEventsSection(events: Vec<SessionEvent>) -> Element {
    rsx! {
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
                                return_to: None,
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
fn StartForm(
    project_id: String,
    task: String,
    request_id: String,
    compact: bool,
    return_to: Option<String>,
) -> Element {
    rsx! {
        form { method: "post", action: "/projects/{project_id}/work/commands",
            input { r#type: "hidden", name: "action", value: "start" }
            input { r#type: "hidden", name: "target", value: "{task}" }
            input { r#type: "hidden", name: "request_id", value: "{request_id}" }
            if let Some(dest) = return_to {
                input { r#type: "hidden", name: "return_to", value: "{dest}" }
            }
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
fn RunControls(
    project_id: String,
    run: SessionRun,
    seq: u64,
    return_to: Option<String>,
) -> Element {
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
                CommandActionButton {
                    action_url: action_url.clone(),
                    action: "pause".to_owned(),
                    target: run_id.to_owned(),
                    request_id: format!("ui-pause-{run_id}-{seq}"),
                    label: "Pause".to_owned(),
                    button_class: "work-btn".to_owned(),
                    return_to: return_to.clone(),
                }
            }
            if can_resume {
                CommandActionButton {
                    action_url: action_url.clone(),
                    action: "resume".to_owned(),
                    target: run_id.to_owned(),
                    request_id: format!("ui-resume-{run_id}-{seq}"),
                    label: "Resume".to_owned(),
                    button_class: "work-btn is-primary".to_owned(),
                    return_to: return_to.clone(),
                }
            }
            if can_integrate {
                CommandActionButton {
                    action_url: action_url.clone(),
                    action: "integrate".to_owned(),
                    target: run_id.to_owned(),
                    request_id: format!("ui-integrate-{run_id}-{seq}"),
                    label: "Integrate".to_owned(),
                    button_class: "work-btn is-primary".to_owned(),
                    return_to: return_to.clone(),
                }
            }
            if can_cancel {
                CommandActionButton {
                    action_url,
                    action: "cancel".to_owned(),
                    target: run_id.to_owned(),
                    request_id: format!("ui-cancel-{run_id}-{seq}"),
                    label: "Cancel".to_owned(),
                    button_class: "work-btn is-danger".to_owned(),
                    return_to,
                }
            }
        }
    }
}

#[component]
fn CommandActionButton(
    action_url: String,
    action: String,
    target: String,
    request_id: String,
    label: String,
    button_class: String,
    return_to: Option<String>,
) -> Element {
    rsx! {
        form { method: "post", action: "{action_url}",
            input { r#type: "hidden", name: "action", value: "{action}" }
            input { r#type: "hidden", name: "target", value: "{target}" }
            input { r#type: "hidden", name: "request_id", value: "{request_id}" }
            if let Some(dest) = return_to {
                input { r#type: "hidden", name: "return_to", value: "{dest}" }
            }
            button { class: "{button_class}", r#type: "submit", "data-requires-daemon": "true", "{label}" }
        }
    }
}

fn build_composer_commands(
    data: &WorkPageData,
    selected_run: Option<&SessionRun>,
    selected_task: Option<&TaskSummary>,
) -> Vec<ComposerCommand> {
    let seq = data.snapshot.sequence;
    let mut out = Vec::new();
    if let Some(run) = selected_run {
        let run_id = run.run.as_str();
        if matches!(
            run.state,
            SessionState::Paused | SessionState::RecoveryRequired
        ) {
            out.push(ComposerCommand {
                slash: "/resume".to_owned(),
                action: "resume".to_owned(),
                target: run_id.to_owned(),
                label: "Resume session".to_owned(),
                detail: format!("Continue {} from durable snapshot", run.task),
                request_id: format!("ui-resume-{run_id}-{seq}"),
            });
        }
        if matches!(run.state, SessionState::MergeQueued | SessionState::Parked) {
            out.push(ComposerCommand {
                slash: "/integrate".to_owned(),
                action: "integrate".to_owned(),
                target: run_id.to_owned(),
                label: "Integrate worktree".to_owned(),
                detail: format!("Revalidate and merge {}", run.task),
                request_id: format!("ui-integrate-{run_id}-{seq}"),
            });
        }
        if matches!(
            run.state,
            SessionState::Queued | SessionState::Starting | SessionState::Running
        ) {
            out.push(ComposerCommand {
                slash: "/pause".to_owned(),
                action: "pause".to_owned(),
                target: run_id.to_owned(),
                label: "Pause session".to_owned(),
                detail: format!("Pause {} at last durable checkpoint", run.task),
                request_id: format!("ui-pause-{run_id}-{seq}"),
            });
        }
        if !matches!(
            run.state,
            SessionState::Integrating
                | SessionState::Integrated
                | SessionState::Cancelled
                | SessionState::CancelPending
                | SessionState::Failed
        ) {
            out.push(ComposerCommand {
                slash: "/cancel".to_owned(),
                action: "cancel".to_owned(),
                target: run_id.to_owned(),
                label: "Cancel session".to_owned(),
                detail: format!("Stop run {run_id}"),
                request_id: format!("ui-cancel-{run_id}-{seq}"),
            });
        }
    }

    let mut ordered_tasks: Vec<&TaskSummary> = Vec::new();
    if let Some(task) = selected_task {
        ordered_tasks.push(task);
    }
    for task in &data.snapshot.tasks {
        if selected_task.is_some_and(|focus| focus.task == task.task) {
            continue;
        }
        ordered_tasks.push(task);
    }
    for task in ordered_tasks {
        let has_active = data.snapshot.runs.iter().any(|run| {
            run.task == task.task
                && !matches!(run.state, SessionState::Failed | SessionState::Cancelled)
        });
        if !has_active {
            out.push(ComposerCommand {
                slash: format!("/start {}", task.task),
                action: "start".to_owned(),
                target: task.task.to_string(),
                label: format!("Start {}", task.title),
                detail: format!("Approved task {}", task.task),
                request_id: format!("ui-start-{}-{seq}", task.task),
            });
        }
    }
    out
}

fn selection_query_suffix(run: Option<&SessionRun>, focus_task: Option<&str>) -> String {
    if let Some(run) = run {
        format!("?inspect={}", run.run)
    } else if let Some(task) = focus_task {
        format!("?task={task}")
    } else {
        String::new()
    }
}

fn with_view_query(project_id: &str, view: &str, suffix: &str) -> String {
    if let Some(rest) = suffix.strip_prefix('?') {
        format!("/projects/{project_id}/work?view={view}&{rest}")
    } else {
        format!("/projects/{project_id}/work?view={view}")
    }
}

fn fleet_totals(data: &WorkPageData) -> (usize, usize, usize, Usage) {
    let active = data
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
    let blocked = data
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
    let integrated = data
        .snapshot
        .runs
        .iter()
        .filter(|run| run.state == SessionState::Integrated)
        .count();
    let usage = data
        .snapshot
        .runs
        .iter()
        .fold(Usage::default(), |mut acc, run| {
            acc.cost_microusd = acc.cost_microusd.saturating_add(run.usage.cost_microusd);
            acc
        });
    (active, blocked, integrated, usage)
}

fn is_node_selected(node: &GraphNode, focus_task: Option<&str>, inspect_run: Option<&str>) -> bool {
    if let Some(run_id) = inspect_run
        && node.run.as_ref().is_some_and(|r| r.as_str() == run_id)
    {
        return true;
    }
    focus_task == Some(node.task.as_str())
}

fn state_dot_class(state: SessionState, has_blocker: bool) -> &'static str {
    match state {
        SessionState::Running | SessionState::Starting | SessionState::Integrating => {
            "work-status-dot is-running"
        }
        SessionState::Integrated => "work-status-dot is-integrated",
        SessionState::Failed | SessionState::Cancelled => "work-status-dot is-danger",
        SessionState::PausePending
        | SessionState::CancelPending
        | SessionState::Paused
        | SessionState::RecoveryRequired
        | SessionState::Parked => "work-status-dot is-warning",
        SessionState::Queued if has_blocker => "work-status-dot is-warning",
        _ => "work-status-dot",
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
            match blocker_text(blocker.as_ref()) {
                Some(reason) => format!("{label}: {reason}"),
                None => label,
            }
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
