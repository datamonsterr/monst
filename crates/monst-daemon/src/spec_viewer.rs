use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use monst_daemon::sessions::{SessionAccess, SessionRuntime};
use monst_proto::spec::{SpecKind, SpecNode};
use monst_store::{SpecProject, StoreError};
use monst_trace::{Source, SymbolKind, Target, TraceStore};
use monst_ui::{
    shell,
    specs::{
        self, Attribution, CommitLink, Evidence, FileLink, Kind, Node, Project, Screen, SymbolLink,
        Tab, View,
    },
};
use serde::Deserialize;

#[derive(Clone)]
struct Viewer {
    project: SpecProject,
    trace: TraceStore,
    model: Project,
    session_navigation: Option<(SessionRuntime, SessionAccess)>,
}

// @spec E2.TS3.T1
pub(crate) fn router(
    project: SpecProject,
    trace: TraceStore,
    model: Project,
    session_navigation: Option<(SessionRuntime, SessionAccess)>,
) -> Router {
    Router::new()
        .route("/", get(projects))
        .route("/projects", get(projects))
        .route("/projects/{project}/specs", get(browse))
        .route("/projects/{project}/specs/{id}", get(overview))
        .route("/projects/{project}/specs/{id}/links", get(links))
        .route("/projects/{project}/specs/{id}/timeline", get(timeline))
        .route("/projects/{project}/search", get(search))
        .route(
            shell::SHELL_STYLESHEET_PATH,
            get(|| async { css(shell::shell_stylesheet()) }),
        )
        .route(
            shell::SHELL_SCRIPT_PATH,
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    shell::shell_script(),
                )
            }),
        )
        .route(
            specs::STYLESHEET_PATH,
            get(|| async { css(specs::stylesheet()) }),
        )
        .fallback(missing_route)
        .layer(middleware::from_fn(browser_headers))
        .with_state(Viewer {
            project,
            trace,
            model,
            session_navigation,
        })
}

async fn browser_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
    ));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn css(content: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], content)
}

async fn projects(State(viewer): State<Viewer>) -> Response {
    match viewer.project.store().list().await {
        Ok(nodes) => Html(specs::render_projects(&viewer.model, nodes.len())).into_response(),
        Err(error) => unavailable(&viewer, Vec::new(), &error),
    }
}

#[derive(Deserialize)]
struct BrowseQuery {
    view: Option<String>,
    focus: Option<String>,
}

async fn browse(
    State(viewer): State<Viewer>,
    Path(project): Path<String>,
    Query(query): Query<BrowseQuery>,
) -> Response {
    if let Some(error) = project_error(&viewer, &project) {
        return error;
    }
    let nodes = match viewer.nodes().await {
        Ok(nodes) => nodes,
        Err(error) => return unavailable(&viewer, Vec::new(), &error),
    };
    let view = match query.view.as_deref() {
        None | Some("list") => View::List,
        Some("graph") => View::Graph,
        Some(_) => {
            return screen_error(
                &viewer,
                nodes,
                StatusCode::BAD_REQUEST,
                "Unknown spec view",
                "Choose the list or graph view.",
            );
        }
    };
    if let Some(focus) = &query.focus
        && !nodes.iter().any(|node| &node.id == focus)
    {
        return screen_error(
            &viewer,
            nodes,
            StatusCode::NOT_FOUND,
            "Spec unavailable",
            "The selected branch does not exist.",
        );
    }
    viewer
        .page(
            nodes,
            Screen::Browse {
                view,
                focus: query.focus,
            },
        )
        .await
}

async fn overview(State(viewer): State<Viewer>, Path(path): Path<(String, String)>) -> Response {
    detail(viewer, path, Tab::Overview).await
}

async fn links(State(viewer): State<Viewer>, Path(path): Path<(String, String)>) -> Response {
    detail(viewer, path, Tab::Links).await
}

async fn timeline(State(viewer): State<Viewer>, Path(path): Path<(String, String)>) -> Response {
    detail(viewer, path, Tab::Timeline).await
}

async fn detail(viewer: Viewer, (project, id): (String, String), tab: Tab) -> Response {
    if let Some(error) = project_error(&viewer, &project) {
        return error;
    }
    let nodes = match viewer.nodes().await {
        Ok(nodes) => nodes,
        Err(error) => return unavailable(&viewer, Vec::new(), &error),
    };
    let node = match viewer.project.store().show(&id).await {
        Ok(detail) => detail.node,
        Err(StoreError::UnknownIdentity(_)) => {
            return screen_error(
                &viewer,
                nodes,
                StatusCode::NOT_FOUND,
                "Spec unavailable",
                "No indexed spec has that ID or handle.",
            );
        }
        Err(error) => return unavailable(&viewer, nodes, &error),
    };
    if node.id.as_str() != id {
        let suffix = match tab {
            Tab::Links => "/links",
            Tab::Timeline => "/timeline",
            _ => "",
        };
        return Redirect::temporary(&format!("/projects/{project}/specs/{}{suffix}", node.id))
            .into_response();
    }
    match viewer.trace.links_for(&node.id).await {
        Ok(links) => {
            viewer
                .page(
                    nodes,
                    Screen::Detail {
                        id,
                        tab,
                        evidence: evidence(links),
                    },
                )
                .await
        }
        Err(error) => unavailable(&viewer, nodes, &error),
    }
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    kind: String,
}

async fn search(
    State(viewer): State<Viewer>,
    Path(project): Path<String>,
    Query(query): Query<SearchQuery>,
) -> Response {
    if let Some(error) = project_error(&viewer, &project) {
        return error;
    }
    let nodes = match viewer.nodes().await {
        Ok(nodes) => nodes,
        Err(error) => return unavailable(&viewer, Vec::new(), &error),
    };
    let kind = if query.kind.is_empty() {
        None
    } else if let Ok(kind) = query.kind.parse::<SpecKind>() {
        ui_kind(kind)
    } else {
        return screen_error(
            &viewer,
            nodes,
            StatusCode::BAD_REQUEST,
            "Unknown spec kind",
            "Choose epic, tech, task, or criterion.",
        );
    };
    let hits = if query.q.trim().is_empty() {
        Vec::new()
    } else {
        match viewer.project.store().search(&query.q).await {
            Ok(hits) => hits
                .into_iter()
                .filter(|node| kind.is_none() || ui_kind(node.kind) == kind)
                .map(|node| node.id.to_string())
                .collect(),
            Err(StoreError::Query(message)) => {
                return screen_error(
                    &viewer,
                    nodes,
                    StatusCode::BAD_REQUEST,
                    "Invalid search",
                    message,
                );
            }
            Err(error) => return unavailable(&viewer, nodes, &error),
        }
    };
    viewer
        .page(
            nodes,
            Screen::Search {
                query: query.q,
                kind,
                hits,
            },
        )
        .await
}

fn project_error(viewer: &Viewer, project: &str) -> Option<Response> {
    (viewer.model.id != project).then(|| {
        screen_error(
            viewer,
            Vec::new(),
            StatusCode::NOT_FOUND,
            "Project unavailable",
            "This daemon has no project at that route.",
        )
    })
}

async fn missing_route(State(viewer): State<Viewer>) -> Response {
    screen_error(
        &viewer,
        Vec::new(),
        StatusCode::NOT_FOUND,
        "Page unavailable",
        "Return to the project spec index.",
    )
}

fn unavailable(viewer: &Viewer, nodes: Vec<Node>, error: &impl std::fmt::Display) -> Response {
    eprintln!("Monst viewer: {error}");
    screen_error(
        viewer,
        nodes,
        StatusCode::SERVICE_UNAVAILABLE,
        "Spec data unavailable",
        "The local daemon could not read the project index. Retry or return to Specs.",
    )
}

fn screen_error(
    viewer: &Viewer,
    nodes: Vec<Node>,
    status: StatusCode,
    title: &str,
    message: &str,
) -> Response {
    (
        status,
        Html(specs::render(
            viewer.model.clone(),
            nodes,
            Screen::Error {
                title: title.to_owned(),
                message: message.to_owned(),
            },
        )),
    )
        .into_response()
}

impl Viewer {
    async fn page(self, nodes: Vec<Node>, screen: Screen) -> Response {
        let runs = match self.session_navigation {
            Some((runtime, access)) => runtime.snapshot(&access).await.ok().map(|view| view.runs),
            None => None,
        };
        Html(specs::render_with_session_navigation(
            self.model, nodes, screen, runs,
        ))
        .into_response()
    }

    async fn nodes(&self) -> Result<Vec<Node>, StoreError> {
        Ok(self
            .project
            .store()
            .list()
            .await?
            .into_iter()
            .filter_map(ui_node)
            .collect())
    }
}

fn ui_node(node: SpecNode) -> Option<Node> {
    Some(Node {
        id: node.id.to_string(),
        handle: node.handle.to_string(),
        kind: ui_kind(node.kind)?,
        status: node.status.to_string(),
        title: node.title,
        body: node.body,
        path: node.path.to_string_lossy().into_owned(),
        parent_id: node.parent_id.map(|id| id.to_string()),
    })
}

const fn ui_kind(kind: SpecKind) -> Option<Kind> {
    Some(match kind {
        SpecKind::Epic => Kind::Epic,
        SpecKind::Tech => Kind::Tech,
        SpecKind::Task => Kind::Task,
        SpecKind::Criterion => Kind::Criterion,
        _ => return None,
    })
}

fn evidence(links: Vec<monst_trace::Link>) -> Evidence {
    let mut files = BTreeMap::<_, (BTreeSet<_>, Vec<_>)>::new();
    let mut commits = Vec::new();
    for link in links {
        if !matches!(link.source, Source::CommitTrailer | Source::SymbolTag) {
            continue;
        }
        match link.target {
            Target::File { path } => {
                files
                    .entry(path)
                    .or_default()
                    .0
                    .insert((link.source, link.revision));
            }
            Target::Symbol { symbol } => files.entry(symbol.path).or_default().1.push(SymbolLink {
                name: symbol.name,
                kind: symbol_kind(symbol.kind).to_owned(),
                start_line: symbol.start_line,
                end_line: symbol.end_line,
                attribution: attribution(link.source, link.revision),
            }),
            Target::Commit { commit } => commits.push((
                commit.unix_seconds,
                CommitLink {
                    id: commit.id,
                    summary: commit.summary,
                    timestamp: commit.timestamp,
                    attribution: attribution(link.source, link.revision),
                },
            )),
            _ => (),
        }
    }
    commits.sort_by(|left, right| right.0.cmp(&left.0).then(left.1.id.cmp(&right.1.id)));
    Evidence {
        files: files
            .into_iter()
            .map(|(path, (sources, mut symbols))| {
                symbols.sort_by(|left, right| {
                    left.start_line
                        .cmp(&right.start_line)
                        .then(left.name.cmp(&right.name))
                });
                FileLink {
                    path: path.as_str().to_owned(),
                    sources: sources
                        .into_iter()
                        .map(|(source, revision)| attribution(source, revision))
                        .collect(),
                    symbols,
                }
            })
            .collect(),
        commits: commits.into_iter().map(|(_, link)| link).collect(),
    }
}

fn attribution(source: Source, revision: Option<String>) -> Attribution {
    let source = match source {
        Source::CommitTrailer => "Commit trailer",
        Source::SymbolTag => "Symbol tag",
        _ => "Static link",
    };
    Attribution {
        source: source.to_owned(),
        revision,
    }
}

const fn symbol_kind(kind: SymbolKind) -> &'static str {
    match kind {
        SymbolKind::Module => "module",
        SymbolKind::Function => "function",
        SymbolKind::Struct => "struct",
        SymbolKind::Enum => "enum",
        SymbolKind::Union => "union",
        SymbolKind::Trait => "trait",
        SymbolKind::Type => "type alias",
        SymbolKind::Constant => "constant",
        SymbolKind::Static => "static",
        SymbolKind::Macro => "macro",
        _ => "declaration",
    }
}
