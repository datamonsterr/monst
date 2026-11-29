use std::{net::SocketAddr, time::Duration};

use axum::{
    Json, Router,
    extract::{
        ConnectInfo, DefaultBodyLimit, Path, Query, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header, uri::Authority},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use monst_orchestrator::Update;
use monst_proto::sessions::{
    AccountAlias, CommandRequest, ProjectKey, RequestKey, RunKey, SessionFrame,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use super::{AccountPolicy, Result, SessionAccess, SessionError, SessionRuntime};

pub(super) fn router(runtime: SessionRuntime) -> Router {
    Router::new()
        .route("/api/projects/{project}/sessions", get(snapshot))
        .route("/api/projects/{project}/sessions/events", get(events))
        .route("/api/projects/{project}/sessions/commands", post(command))
        .route(
            "/api/projects/{project}/sessions/commands/{request}",
            get(receipt),
        )
        .route(
            "/api/projects/{project}/sessions/runs/{run}/events",
            get(history),
        )
        .route("/api/session-accounts/{alias}", put(account_policy))
        .merge(super::ui::router())
        .route_layer(DefaultBodyLimit::max(8 * 1024))
        .route_layer(middleware::from_fn(local_only))
        .with_state(runtime)
}

async fn local_only(request: Request, next: Next) -> Response {
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
    if peer.is_some_and(|address| !address.0.ip().is_loopback()) || !local_origin(request.headers())
    {
        return SessionError::Forbidden.into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn local_origin(headers: &HeaderMap) -> bool {
    if headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|site| matches!(site, "cross-site" | "same-site"))
    {
        return false;
    }
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    if !matches!(
        authority.host(),
        "localhost" | "127.0.0.1" | "[::1]" | "::1"
    ) {
        return false;
    }
    let mut origins = headers.get_all(header::ORIGIN).iter();
    match origins.next() {
        None => true,
        Some(origin) => {
            origins.next().is_none()
                && origin
                    .to_str()
                    .is_ok_and(|origin| origin.strip_prefix("http://") == Some(host))
        }
    }
}

async fn snapshot(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
) -> Result<impl IntoResponse> {
    Ok(Json(runtime.snapshot(&SessionAccess::read(project)).await?))
}

async fn command(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
    Json(request): Json<CommandRequest>,
) -> Result<impl IntoResponse> {
    Ok(Json(
        runtime
            .command(&SessionAccess::operate(project), request)
            .await?,
    ))
}

async fn receipt(
    State(runtime): State<SessionRuntime>,
    Path((project, request)): Path<(ProjectKey, RequestKey)>,
) -> Result<impl IntoResponse> {
    Ok(Json(
        runtime
            .receipt(&SessionAccess::operate(project), request)
            .await?,
    ))
}

#[derive(Deserialize)]
struct HistoryQuery {
    before: Option<u64>,
    limit: Option<usize>,
}

async fn history(
    State(runtime): State<SessionRuntime>,
    Path((project, run)): Path<(ProjectKey, RunKey)>,
    Query(query): Query<HistoryQuery>,
) -> Result<impl IntoResponse> {
    Ok(Json(
        runtime
            .history(
                &SessionAccess::read(project),
                run,
                query.before,
                query.limit.unwrap_or(50),
            )
            .await?,
    ))
}

async fn account_policy(
    State(runtime): State<SessionRuntime>,
    Path(alias): Path<AccountAlias>,
    Json(policy): Json<AccountPolicy>,
) -> Result<StatusCode> {
    runtime.account_policy(alias, policy).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn events(
    State(runtime): State<SessionRuntime>,
    Path(project): Path<ProjectKey>,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse> {
    let receiver = runtime.orchestrator.subscribe();
    let access = SessionAccess::read(project);
    let snapshot = runtime.snapshot(&access).await?;
    Ok(ws
        .max_frame_size(8192)
        .max_message_size(8192)
        .on_upgrade(move |mut socket| async move {
            let mut sequence = snapshot.sequence;
            if !send(&mut socket, SessionFrame::Snapshot { snapshot }).await {
                return;
            }
            stream(&runtime, &access, receiver, &mut socket, &mut sequence).await;
        }))
}

async fn stream(
    runtime: &SessionRuntime,
    access: &SessionAccess,
    mut receiver: broadcast::Receiver<Update>,
    socket: &mut WebSocket,
    sequence: &mut u64,
) {
    loop {
        let frame = tokio::select! {
            () = runtime.closing.cancelled() => break,
            message = socket.recv() => {
                match message {
                    None | Some(Ok(Message::Close(_)) | Err(_)) => break,
                    _ => continue,
                }
            }
            update = receiver.recv() => match update {
                Ok(Update::Event(event)) if &event.project == access.project() && event.sequence > *sequence => {
                    if event.sequence == sequence.saturating_add(1) {
                        *sequence = event.sequence;
                        SessionFrame::Event { event: *event }
                    } else if let Some(snapshot) = refreshed(runtime, access, sequence).await {
                        snapshot
                    } else { break; }
                }
                Ok(Update::AccountPolicy) | Err(broadcast::error::RecvError::Lagged(_)) => {
                    if let Some(snapshot) = refreshed(runtime, access, sequence).await { snapshot } else { break; }
                }
                Ok(_) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        };
        if !send(socket, frame).await {
            break;
        }
    }
}

async fn refreshed(
    runtime: &SessionRuntime,
    access: &SessionAccess,
    sequence: &mut u64,
) -> Option<SessionFrame> {
    let snapshot = runtime.snapshot(access).await.ok()?;
    *sequence = snapshot.sequence;
    Some(SessionFrame::Snapshot { snapshot })
}

async fn send(socket: &mut WebSocket, frame: SessionFrame) -> bool {
    let Ok(text) = serde_json::to_string(&frame) else {
        return false;
    };
    tokio::time::timeout(
        Duration::from_secs(5),
        socket.send(Message::Text(text.into())),
    )
    .await
    .is_ok_and(|result| result.is_ok())
}

#[derive(Serialize)]
struct ErrorBody {
    code: &'static str,
    message: String,
}

impl IntoResponse for SessionError {
    fn into_response(self) -> Response {
        use monst_orchestrator::Error;

        let (status, code) = match &self {
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Self::Orchestrator(Error::NotFound) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Orchestrator(Error::Conflict(_)) => (StatusCode::CONFLICT, "conflict"),
            Self::Orchestrator(Error::Closed) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        let message = if status.is_server_error() {
            "session service unavailable".into()
        } else {
            self.to_string()
        };
        (status, Json(ErrorBody { code, message })).into_response()
    }
}
