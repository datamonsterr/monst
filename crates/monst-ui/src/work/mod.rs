//! Live work graph, session controls, run details, and account pool views.

mod views;

use std::rc::Rc;

use dioxus::prelude::*;
use monst_proto::sessions::{
    Blocker, Claim, SessionDecision, SessionEvent, SessionRun, SessionSnapshot, SessionState,
    TaskKey, Usage,
};
use monst_ui_graph::WorkGraph;

use crate::shell::{NavLink, PageShell, ShellProject, render_document_with_styles};

pub(crate) use views::project_sessions;

pub const STYLESHEET_PATH: &str = "/assets/work.css";
pub const SCRIPT_PATH: &str = "/assets/work.js";

/// Return the CSS extension for live work, graph, and run detail screens.
#[must_use]
pub fn stylesheet() -> &'static str {
    include_str!("../../assets/work.css")
}

/// Return the progressive WebSocket reconciliation script.
#[must_use]
pub fn script() -> &'static str {
    include_str!("../../assets/work.js")
}

/// View mode for `/projects/{project}/work`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[non_exhaustive]
pub enum WorkView {
    /// Conversation-first session activity stream and contextual command composer.
    #[default]
    Session,
    /// Accessible linear task and run list.
    List,
    /// Layered dependency and conflict graph.
    Graph,
}

/// A project-visible decision entry projected with its originating task and run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecisionEntry {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub task: TaskKey,
    pub run_id: String,
    pub decision: SessionDecision,
}

/// Screen variant rendered within the shared Monst application shell.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum WorkScreen {
    /// Live work graph or accessible list at `/projects/{project}/work`.
    Live {
        view: WorkView,
        focus_task: Option<String>,
        inspect_run: Option<String>,
    },
    /// Ordered run timeline, checkpoints, decisions ledger, and controls.
    RunDetail {
        run: Box<SessionRun>,
        events: Vec<SessionEvent>,
        decisions: Vec<DecisionEntry>,
    },
    /// Approved tasks staging table and session history.
    Sessions { focus_task: Option<String> },
    /// Sanitized provider account pool and project eligibility controls.
    Accounts,
    /// Error surface keeping navigation and project context intact.
    Error { title: String, message: String },
}

pub(crate) fn destinations(project_id: &str, screen: Option<&WorkScreen>) -> [NavLink; 3] {
    [
        NavLink {
            label: "Work".to_owned(),
            href: format!("/projects/{project_id}/work"),
            active: matches!(
                screen,
                Some(WorkScreen::Live { .. } | WorkScreen::RunDetail { .. })
            ),
        },
        NavLink {
            label: "Sessions".to_owned(),
            href: format!("/projects/{project_id}/sessions"),
            active: matches!(screen, Some(WorkScreen::Sessions { .. })),
        },
        NavLink {
            label: "Accounts".to_owned(),
            href: format!("/projects/{project_id}/settings/accounts"),
            active: matches!(screen, Some(WorkScreen::Accounts)),
        },
    ]
}

/// Typed request context passed by the daemon into the live-work renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkPageData {
    pub project_id: String,
    pub project_name: String,
    pub online: bool,
    pub snapshot: SessionSnapshot,
    pub screen: WorkScreen,
}

/// Render a live-work, run-detail, sessions, or accounts HTML page using [`PageShell`].
#[must_use]
pub fn render(data: WorkPageData) -> String {
    let title = match &data.screen {
        WorkScreen::Live { .. } => "Live work",
        WorkScreen::RunDetail { run, .. } => run.title.as_str(),
        WorkScreen::Sessions { .. } => "Sessions",
        WorkScreen::Accounts => "Accounts",
        WorkScreen::Error { title, .. } => title.as_str(),
    };
    let page_title = format!("{title} · {} · Monst", data.project_name);
    let data = Rc::new(data);
    render_document_with_styles(
        &page_title,
        &[STYLESHEET_PATH],
        rsx! { WorkWorkspace { data } },
    )
}

#[component]
fn WorkWorkspace(data: Rc<WorkPageData>) -> Element {
    let project_id = &data.project_id;
    let [work, sessions, accounts] = destinations(project_id, Some(&data.screen));
    let work_href = work.href.clone();

    let shell_project = ShellProject {
        name: data.project_name.clone(),
        search_href: format!("/projects/{project_id}/search"),
        query: String::new(),
        online: data.online,
        nav: vec![
            NavLink {
                label: "Specs".to_owned(),
                href: format!("/projects/{project_id}/specs"),
                active: false,
            },
            work,
            sessions,
            accounts,
        ],
    };

    let selected_run = match &data.screen {
        WorkScreen::Live {
            inspect_run: Some(run_id),
            ..
        } => data
            .snapshot
            .runs
            .iter()
            .find(|run| run.run.as_str() == run_id),
        WorkScreen::Live {
            focus_task: Some(task_key),
            ..
        } => data
            .snapshot
            .runs
            .iter()
            .rfind(|run| run.task.as_str() == task_key),
        WorkScreen::Live { .. } => data.snapshot.runs.last(),
        _ => None,
    };

    let selected_task = match &data.screen {
        WorkScreen::Live {
            focus_task: Some(task_key),
            ..
        } => data
            .snapshot
            .tasks
            .iter()
            .find(|task| task.task.as_str() == task_key),
        WorkScreen::Live { .. } => selected_run
            .and_then(|run| {
                data.snapshot
                    .tasks
                    .iter()
                    .find(|task| task.task == run.task)
            })
            .or_else(|| data.snapshot.tasks.first()),
        _ => None,
    };

    let rail_view = match &data.screen {
        WorkScreen::Live { view, .. } => Some(*view),
        _ => None,
    };

    let inspector = match &data.screen {
        WorkScreen::Live { view, .. } => Some(rsx! {
            views::LiveInspector {
                data: data.clone(),
                view: *view,
                selected_run: selected_run.cloned(),
                selected_task: selected_task.cloned(),
            }
        }),
        _ => None,
    };

    let ws_path = format!("/api/projects/{project_id}/sessions/events");
    let seq = data.snapshot.sequence;
    let active_run_id = selected_run.map_or_default(|r| r.run.to_string());

    rsx! {
        PageShell {
            project: Some(shell_project),
            rail: rsx! {
                views::WorkRail {
                    data: data.clone(),
                    active_run: selected_run.map(|r| r.run.to_string()),
                    active_task: selected_task.map(|t| t.task.to_string()),
                    live_view: rail_view,
                }
            },
            drawer_content: Some(project_sessions(
                &data.project_name,
                project_id,
                &data.snapshot.runs,
                selected_run.map(|run| run.run.as_str()),
                rail_view,
            )),
            inspector,
            inspector_label: Some("Run context & controls".to_owned()),
            div {
                "data-work-root": "true",
                "data-project": "{project_id}",
                "data-ws-path": "{ws_path}",
                "data-sequence": "{seq}",
                "data-active-run": "{active_run_id}",
                match &data.screen {
                    WorkScreen::Live { view, focus_task, inspect_run } => {
                        let graph = WorkGraph::from_snapshot(&data.snapshot);
                        rsx! {
                            views::LiveScreen {
                                data: data.clone(),
                                view: *view,
                                graph,
                                selected_run: selected_run.cloned(),
                                selected_task: selected_task.cloned(),
                                focus_task: focus_task.clone(),
                                inspect_run: inspect_run.clone(),
                            }
                        }
                    }
                    WorkScreen::RunDetail { run, events, decisions } => rsx! {
                        views::RunDetailScreen {
                            data: data.clone(),
                            run: (**run).clone(),
                            events: events.clone(),
                            decisions: decisions.clone(),
                        }
                    },
                    WorkScreen::Sessions { focus_task } => rsx! {
                        views::SessionsScreen {
                            data: data.clone(),
                            focus_task: focus_task.clone(),
                        }
                    },
                    WorkScreen::Accounts => rsx! {
                        views::AccountsScreen { data: data.clone() }
                    },
                    WorkScreen::Error { title, message } => rsx! {
                        section { class: "work-screen",
                            a { class: "work-btn", href: "{work_href}", "← Live work" }
                            h1 { "{title}" }
                            p { class: "work-empty", role: "alert", "{message}" }
                        }
                    },
                }
                script { src: "{SCRIPT_PATH}", defer: true }
            }
        }
    }
}

pub(super) fn state_label(state: SessionState, blocker: Option<&Blocker>) -> String {
    match (state, blocker) {
        (SessionState::Queued, Some(Blocker::Dependencies { .. })) => {
            "Queued (dependencies)".to_owned()
        }
        (SessionState::Queued, Some(Blocker::TracedFiles { .. })) => {
            "Queued (traced files)".to_owned()
        }
        (SessionState::Queued, Some(Blocker::Accounts { .. })) => "Queued (accounts)".to_owned(),
        (SessionState::Queued, _) => "Queued".to_owned(),
        (SessionState::Starting, _) => "Starting".to_owned(),
        (SessionState::Running, _) => "Running".to_owned(),
        (SessionState::PausePending, _) => "Pause pending".to_owned(),
        (SessionState::CancelPending, _) => "Cancel pending".to_owned(),
        (SessionState::Paused, _) => "Paused".to_owned(),
        (SessionState::RecoveryRequired, _) => "Recovery required".to_owned(),
        (SessionState::MergeQueued, _) => "Merge queued".to_owned(),
        (SessionState::Integrating, _) => "Integrating".to_owned(),
        (SessionState::Parked, _) => "Parked".to_owned(),
        (SessionState::Integrated, _) => "Integrated".to_owned(),
        (SessionState::Failed, _) => "Failed".to_owned(),
        (SessionState::Cancelled, _) => "Cancelled".to_owned(),
        _ => "Active".to_owned(),
    }
}

pub(super) fn state_badge_class(state: SessionState, blocker: Option<&Blocker>) -> &'static str {
    match state {
        SessionState::Running | SessionState::Starting | SessionState::Integrating => {
            "work-badge is-running"
        }
        SessionState::Integrated => "work-badge is-integrated",
        SessionState::PausePending
        | SessionState::CancelPending
        | SessionState::Paused
        | SessionState::RecoveryRequired
        | SessionState::Parked => "work-badge is-warning",
        SessionState::Failed | SessionState::Cancelled => "work-badge is-danger",
        SessionState::Queued if blocker.is_some() => "work-badge is-warning",
        _ => "work-badge",
    }
}

pub(super) fn blocker_text(blocker: Option<&Blocker>) -> Option<String> {
    match blocker? {
        Blocker::Dependencies { tasks } => Some(format!(
            "Waiting on dependencies: {}",
            tasks
                .iter()
                .map(TaskKey::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Blocker::TracedFiles { files, .. } => Some(format!(
            "Traced-file conflict: {}",
            files
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        Blocker::Accounts { reason }
        | Blocker::Recovery { reason }
        | Blocker::Integration { reason }
        | Blocker::Failure { reason } => Some(reason.clone()),
        _ => None,
    }
}

pub(super) fn format_spend(usage: Usage) -> String {
    let whole = usage.cost_microusd / 1_000_000;
    let frac = (usage.cost_microusd % 1_000_000) / 100;
    format!("${whole}.{frac:04}")
}

pub(super) fn claimed_count(run: &SessionRun) -> (usize, usize) {
    let completed = run
        .checkpoints
        .iter()
        .filter(|cp| cp.claim == Claim::Complete)
        .count();
    (completed, run.checkpoints.len())
}

pub(super) fn verified_label(verified: Option<u32>) -> String {
    match verified {
        Some(count) => format!("{count} criteria verified"),
        None => "Verification unavailable".to_owned(),
    }
}

pub(super) fn short_sha(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}
