use std::collections::BTreeSet;

use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use monst_proto::sessions::{
    AccountAlias, CommandRequest, ProjectKey, RequestKey, RunKey, SessionCommand, SessionEventKind,
    TaskKey,
};
use monst_ui::work::{
    DecisionEntry, SCRIPT_PATH, STYLESHEET_PATH, WorkPageData, WorkScreen, WorkView, render,
    script, stylesheet,
};
use serde::Deserialize;

use super::{AccountPolicy, Result, SessionAccess, SessionError, SessionRuntime};

pub(super) fn router() -> Router<SessionRuntime> {
    Router::new()
        .route("/projects/{project}/work", get(work_page))
        .route("/projects/{project}/runs/{run}", get(run_detail_page))
        .route("/projects/{project}/sessions", get(sessions_page))
        .route("/projects/{project}/settings/accounts", get(accounts_page))
        .route("/projects/{project}/work/commands", post(submit_command))
        .route(
            "/projects/{project}/settings/accounts/{alias}",
            post(submit_account_policy),
        )
        .route(STYLESHEET_PATH, get(work_css))
        .route(SCRIPT_PATH, get(work_js))
}

pub(super) fn standalone_extras() -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Redirect::temporary("/projects/local/work") }),
        )
        .route(
            monst_ui::shell::SHELL_STYLESHEET_PATH,
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    monst_ui::shell::shell_stylesheet(),
                )
            }),
        )
        .route(
            monst_ui::shell::SHELL_SCRIPT_PATH,
            get(|| async {
                (
                    [(
                        header::CONTENT_TYPE,
                        "application/javascript; charset=utf-8",
                    )],
                    monst_ui::shell::shell_script(),
                )
            }),
        )
}

async fn work_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        stylesheet(),
    )
}

async fn work_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        script(),
    )
}

#[derive(Deserialize)]
struct WorkQuery {
    view: Option<String>,
    task: Option<String>,
    inspect: Option<String>,
}

async fn work_page(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
    Query(query): Query<WorkQuery>,
) -> Result<Html<String>> {
    let access = SessionAccess::read(project.clone());
    let snapshot = runtime.snapshot(&access).await?;
    let view = match query.view.as_deref() {
        Some("list") => WorkView::List,
        Some("graph") => WorkView::Graph,
        _ => WorkView::Session,
    };
    Ok(Html(render(WorkPageData {
        project_id: project.to_string(),
        project_name: project_title(&project),
        online: true,
        snapshot,
        screen: WorkScreen::Live {
            view,
            focus_task: query.task,
            inspect_run: query.inspect,
        },
    })))
}

async fn run_detail_page(
    State(runtime): State<SessionRuntime>,
    Path((project, run_key)): Path<(ProjectKey, RunKey)>,
) -> Result<Html<String>> {
    let access = SessionAccess::read(project.clone());
    let snapshot = runtime.snapshot(&access).await?;
    let Some(run) = snapshot
        .runs
        .iter()
        .find(|item| item.run == run_key)
        .cloned()
    else {
        return Err(SessionError::Orchestrator(
            monst_orchestrator::Error::NotFound,
        ));
    };
    let events = runtime.history(&access, run_key, None, 100).await?;
    let mut decisions = Vec::new();
    for item in &snapshot.runs {
        let item_events = if item.run == run.run {
            events.clone()
        } else {
            runtime
                .history(&access, item.run.clone(), None, 100)
                .await
                .unwrap_or_default()
        };
        for event in item_events {
            if let SessionEventKind::Decision { decision } = event.kind {
                decisions.push(DecisionEntry {
                    sequence: event.sequence,
                    timestamp_ms: event.timestamp_ms,
                    task: event.task,
                    run_id: event.run.to_string(),
                    decision,
                });
            }
        }
    }
    decisions.sort_by_key(|entry| entry.sequence);

    Ok(Html(render(WorkPageData {
        project_id: project.to_string(),
        project_name: project_title(&project),
        online: true,
        snapshot,
        screen: WorkScreen::RunDetail {
            run: Box::new(run),
            events,
            decisions,
        },
    })))
}

#[derive(Deserialize)]
struct SessionsQuery {
    task: Option<String>,
    spec: Option<String>,
}

async fn sessions_page(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
    Query(query): Query<SessionsQuery>,
) -> Result<Html<String>> {
    let access = SessionAccess::read(project.clone());
    let snapshot = runtime.snapshot(&access).await?;
    Ok(Html(render(WorkPageData {
        project_id: project.to_string(),
        project_name: project_title(&project),
        online: true,
        snapshot,
        screen: WorkScreen::Sessions {
            focus_task: query.task.or(query.spec),
        },
    })))
}

async fn accounts_page(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
) -> Result<Html<String>> {
    let access = SessionAccess::read(project.clone());
    let snapshot = runtime.snapshot(&access).await?;
    Ok(Html(render(WorkPageData {
        project_id: project.to_string(),
        project_name: project_title(&project),
        online: true,
        snapshot,
        screen: WorkScreen::Accounts,
    })))
}

#[derive(Deserialize)]
struct CommandForm {
    action: String,
    target: String,
    request_id: RequestKey,
    #[serde(default)]
    return_to: Option<String>,
}

async fn submit_command(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
    Form(form): Form<CommandForm>,
) -> Response {
    let command = match form.action.as_str() {
        "start" => match form.target.parse::<TaskKey>() {
            Ok(task) => SessionCommand::Start { task },
            Err(_) => {
                return ui_error(&project, StatusCode::BAD_REQUEST, "Invalid task key");
            }
        },
        "pause" => match form.target.parse::<RunKey>() {
            Ok(run) => SessionCommand::Pause { run },
            Err(_) => {
                return ui_error(&project, StatusCode::BAD_REQUEST, "Invalid run key");
            }
        },
        "resume" => match form.target.parse::<RunKey>() {
            Ok(run) => SessionCommand::Resume { run },
            Err(_) => {
                return ui_error(&project, StatusCode::BAD_REQUEST, "Invalid run key");
            }
        },
        "cancel" => match form.target.parse::<RunKey>() {
            Ok(run) => SessionCommand::Cancel { run },
            Err(_) => {
                return ui_error(&project, StatusCode::BAD_REQUEST, "Invalid run key");
            }
        },
        "integrate" => match form.target.parse::<RunKey>() {
            Ok(run) => SessionCommand::Integrate { run },
            Err(_) => {
                return ui_error(&project, StatusCode::BAD_REQUEST, "Invalid run key");
            }
        },
        _ => return ui_error(&project, StatusCode::BAD_REQUEST, "Unknown command action"),
    };
    let request = CommandRequest {
        request_id: form.request_id,
        command,
    };
    match runtime
        .command(&SessionAccess::operate(project.clone()), request)
        .await
    {
        Ok(receipt) => {
            let destination = match form.return_to.as_deref() {
                Some("work") => format!("/projects/{project}/work?inspect={}", receipt.run),
                Some("work-list") => {
                    format!("/projects/{project}/work?view=list&inspect={}", receipt.run)
                }
                Some("work-graph") => {
                    format!(
                        "/projects/{project}/work?view=graph&inspect={}",
                        receipt.run
                    )
                }
                _ if form.action == "start" => {
                    format!("/projects/{project}/work?inspect={}", receipt.run)
                }
                _ => format!("/projects/{project}/runs/{}", receipt.run),
            };
            Redirect::to(&destination).into_response()
        }
        Err(error) => {
            let status = match &error {
                SessionError::Forbidden => StatusCode::FORBIDDEN,
                SessionError::Orchestrator(monst_orchestrator::Error::NotFound) => {
                    StatusCode::NOT_FOUND
                }
                SessionError::Orchestrator(monst_orchestrator::Error::Conflict(_)) => {
                    StatusCode::CONFLICT
                }
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            ui_error(&project, status, &error.to_string())
        }
    }
}

#[derive(Deserialize)]
struct AccountForm {
    available: String,
    project_eligible: Option<String>,
}

async fn submit_account_policy(
    State(runtime): State<SessionRuntime>,
    Path((project, alias)): Path<(ProjectKey, AccountAlias)>,
    Form(form): Form<AccountForm>,
) -> Response {
    let available = form.available == "true";
    let mut projects = BTreeSet::new();
    if form.project_eligible.as_deref() != Some("false") {
        projects.insert(project.clone());
    }
    match runtime
        .account_policy(
            alias,
            AccountPolicy {
                available,
                projects,
            },
        )
        .await
    {
        Ok(()) => Redirect::to(&format!("/projects/{project}/settings/accounts")).into_response(),
        Err(error) => ui_error(&project, StatusCode::BAD_REQUEST, &error.to_string()),
    }
}

fn ui_error(project: &ProjectKey, status: StatusCode, message: &str) -> Response {
    let empty_snapshot = monst_proto::sessions::SessionSnapshot {
        project: project.clone(),
        sequence: 0,
        timestamp_ms: 0,
        tasks: Vec::new(),
        runs: Vec::new(),
        accounts: Vec::new(),
    };
    let html = render(WorkPageData {
        project_id: project.to_string(),
        project_name: project_title(project),
        online: false,
        snapshot: empty_snapshot,
        screen: WorkScreen::Error {
            title: "Session action failed".to_owned(),
            message: message.to_owned(),
        },
    });
    (status, Html(html)).into_response()
}

fn project_title(project: &ProjectKey) -> String {
    if project.as_str() == "local" {
        "Monst".to_owned()
    } else {
        project.to_string()
    }
}
