use std::{
    fmt::Write as _,
    net::SocketAddr,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, FromRequest, Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use monst_daemon::sessions::{SessionAccess, SessionError, SessionRuntime};
use monst_net::remote::{
    Action, Detail, Edge, Intent, Outcome, OutcomeState, ProjectId, RequestId, Role, Session,
    Snapshot, Target, TargetId, TargetKind, Task,
    bridge::{AuthorizedRequest, HttpReply, Operation, Reply, VERSION},
};
use monst_orchestrator::Error as OrchestratorError;
use monst_proto::sessions::{
    Blocker, CommandReceipt, CommandRequest, ProjectKey, RequestKey, SessionCommand,
    SessionEventKind, SessionRun, SessionSnapshot, SessionState, TaskKey,
};
use ring::{digest, hmac};

const PROBE: &[u8] = b"Monst remote session bridge v1";
const MAX_BRIDGE_REPLY: usize = 128 * 1024;

#[derive(Clone)]
struct Bridge {
    proof: Arc<hmac::Tag>,
    runtime: SessionRuntime,
}

pub(crate) async fn router(
    runtime: SessionRuntime,
    listen: SocketAddr,
    token_file: &Path,
) -> anyhow::Result<Router> {
    anyhow::ensure!(
        listen.ip().is_loopback(),
        "remote session bridge requires a loopback listener"
    );
    let metadata = tokio::fs::symlink_metadata(token_file).await?;
    anyhow::ensure!(
        metadata.is_file() && metadata.len() <= 1024,
        "invalid private bridge token file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        #[allow(clippy::verbose_bit_mask)]
        let owner_only = metadata.permissions().mode() & 0o077 == 0;
        anyhow::ensure!(owner_only, "bridge token file must be owner-readable only");
    }
    let token = tokio::fs::read_to_string(token_file).await?;
    let proof = proof(token.trim())
        .ok_or_else(|| anyhow::anyhow!("invalid remote session bridge token"))?;
    Ok(Router::new()
        .route("/internal/v1/remote-sessions", post(request))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(Bridge {
            proof: Arc::new(proof),
            runtime,
        }))
}

fn proof(token: &str) -> Option<hmac::Tag> {
    token_is_valid(token)
        .then(|| hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes()), PROBE))
}

fn token_is_valid(token: &str) -> bool {
    (32..=512).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_graphic())
}

async fn request(
    State(bridge): State<Bridge>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    incoming: Request,
) -> Response {
    let presented = incoming
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));
    if !peer.ip().is_loopback()
        || incoming.headers().contains_key(header::ORIGIN)
        || incoming.headers().contains_key("sec-fetch-site")
        || !presented.is_some_and(|token| {
            token_is_valid(token)
                && hmac::verify(
                    &hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes()),
                    PROBE,
                    bridge.proof.as_ref().as_ref(),
                )
                .is_ok()
        })
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(Json(incoming)) = Json::<AuthorizedRequest>::from_request(incoming, &()).await else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let reply = match dispatch(&bridge.runtime, incoming).await {
        Ok(reply) => HttpReply {
            version: VERSION,
            reply,
        },
        Err(status) => return status.into_response(),
    };
    match serde_json::to_vec(&reply) {
        Ok(bytes) if bytes.len() <= MAX_BRIDGE_REPLY => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Ok(_) => StatusCode::INSUFFICIENT_STORAGE.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn dispatch(
    runtime: &SessionRuntime,
    incoming: AuthorizedRequest,
) -> Result<Reply, StatusCode> {
    let Ok(project) = incoming.project_id.0.parse::<ProjectKey>() else {
        return Ok(Reply::InvalidRequest);
    };
    if incoming.version != VERSION
        || incoming.actor.device_id.is_empty()
        || incoming.actor.device_id.len() > 128
        || incoming.actor.device_id.chars().any(char::is_control)
    {
        return Ok(Reply::InvalidRequest);
    }
    let access = match incoming.actor.role {
        Role::Viewer => SessionAccess::read(project),
        Role::Admin | Role::Operator => SessionAccess::operate(project),
        _ => return Ok(Reply::Forbidden),
    };
    match incoming.operation {
        Operation::Snapshot => match runtime.snapshot(&access).await {
            Ok(snapshot) => Ok(Reply::Snapshot(project_snapshot(
                incoming.project_id,
                snapshot,
            ))),
            Err(error) => runtime_error(&error),
        },
        Operation::Detail { target } => match runtime.snapshot(&access).await {
            Ok(snapshot) => Ok(detail(snapshot, target).map_or(Reply::NotFound, Reply::Detail)),
            Err(error) => runtime_error(&error),
        },
        Operation::Intent { intent } => {
            if !matches!(incoming.actor.role, Role::Admin | Role::Operator) {
                return Ok(Reply::Forbidden);
            }
            let Some(command) = session_command(&intent) else {
                return Ok(Reply::InvalidRequest);
            };
            let Ok(request_id) = request_key(&incoming.actor.device_id, &intent.request_id) else {
                return Ok(Reply::InvalidRequest);
            };
            match runtime
                .command(
                    &access,
                    CommandRequest {
                        request_id,
                        command,
                    },
                )
                .await
            {
                Ok(receipt) => Ok(Reply::Outcome(outcome(intent.request_id, &receipt))),
                Err(SessionError::Orchestrator(OrchestratorError::Conflict(message))) => {
                    Ok(Reply::Outcome(Outcome {
                        request_id: intent.request_id,
                        state: OutcomeState::Rejected,
                        message: Some(message),
                    }))
                }
                Err(error) => runtime_error(&error),
            }
        }
        Operation::Outcome { request_id } => {
            if !matches!(incoming.actor.role, Role::Admin | Role::Operator) {
                return Ok(Reply::Forbidden);
            }
            let Ok(key) = request_key(&incoming.actor.device_id, &request_id) else {
                return Ok(Reply::InvalidRequest);
            };
            match runtime.receipt(&access, key).await {
                Ok(receipt) => Ok(Reply::Outcome(outcome(request_id, &receipt))),
                Err(SessionError::Orchestrator(OrchestratorError::NotFound)) => {
                    Ok(Reply::Outcome(Outcome {
                        request_id,
                        state: OutcomeState::Unknown,
                        message: None,
                    }))
                }
                Err(error) => runtime_error(&error),
            }
        }
        _ => Ok(Reply::InvalidRequest),
    }
}

fn runtime_error(error: &SessionError) -> Result<Reply, StatusCode> {
    match error {
        SessionError::Forbidden => Ok(Reply::Forbidden),
        SessionError::Orchestrator(OrchestratorError::NotFound) => Ok(Reply::NotFound),
        SessionError::Orchestrator(OrchestratorError::Conflict(_)) => Ok(Reply::InvalidRequest),
        _ => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

fn request_key(
    actor_id: &str,
    id: &RequestId,
) -> Result<RequestKey, monst_proto::sessions::InvalidSessionKey> {
    let mut hash = digest::Context::new(&digest::SHA256);
    hash.update(actor_id.as_bytes());
    hash.update(&[0]);
    hash.update(id.0.as_bytes());
    let mut encoded = String::with_capacity(64);
    for byte in hash.finish().as_ref() {
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded.parse()
}

fn session_command(intent: &Intent) -> Option<SessionCommand> {
    let target = intent.target.as_ref()?;
    match (intent.action, target.kind) {
        (Action::Start, TargetKind::Task) => Some(SessionCommand::Start {
            task: target.id.0.parse().ok()?,
        }),
        (Action::Pause, TargetKind::Run | TargetKind::Session) => Some(SessionCommand::Pause {
            run: target.id.0.parse().ok()?,
        }),
        (Action::Resume, TargetKind::Run | TargetKind::Session) => Some(SessionCommand::Resume {
            run: target.id.0.parse().ok()?,
        }),
        _ => None,
    }
}

fn outcome(request_id: RequestId, receipt: &CommandReceipt) -> Outcome {
    let state = if receipt.state == SessionState::PausePending {
        OutcomeState::Pending
    } else {
        OutcomeState::Applied
    };
    Outcome {
        request_id,
        state,
        message: None,
    }
}

fn state_name(state: SessionState) -> String {
    match serde_json::to_value(state) {
        Ok(serde_json::Value::String(label)) => label,
        _ => "unknown".to_owned(),
    }
}

fn latest_task_status(runs: &[SessionRun], task: &TaskKey) -> String {
    runs.iter()
        .rfind(|run| &run.task == task)
        .map_or_else(|| "approved".into(), |run| state_name(run.state))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn project_snapshot(project_id: ProjectId, snapshot: SessionSnapshot) -> Snapshot {
    let mut edges = Vec::new();
    let tasks = snapshot
        .tasks
        .into_iter()
        .map(|task| {
            let id = TargetId(task.task.to_string());
            let status = latest_task_status(&snapshot.runs, &task.task);
            for dependency in task.dependencies {
                edges.push(Edge {
                    from: TargetId(dependency.to_string()),
                    to: id.clone(),
                });
            }
            Task {
                id,
                label: task.title,
                status,
            }
        })
        .collect();
    let sessions = snapshot
        .runs
        .into_iter()
        .map(|run| {
            let id = TargetId(run.run.to_string());
            edges.push(Edge {
                from: TargetId(run.task.to_string()),
                to: id.clone(),
            });
            Session {
                id,
                label: run.title,
                status: state_name(run.state),
                checkpoint: run
                    .checkpoints
                    .last()
                    .map(|checkpoint| checkpoint.step.clone()),
            }
        })
        .collect();
    let confirmed_at = if snapshot.timestamp_ms == 0 {
        now_secs()
    } else {
        snapshot.timestamp_ms / 1_000
    };
    Snapshot {
        project_label: project_id.0.clone(),
        project_id,
        confirmed_at,
        sessions,
        tasks,
        reviews: Vec::new(),
        edges,
    }
}

fn blocker_line(blocker: &Blocker) -> String {
    match blocker {
        Blocker::Dependencies { tasks } => {
            let list = tasks
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            format!("Blocked by dependencies: {list}")
        }
        Blocker::TracedFiles { files, .. } => {
            let list = files
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            format!("Blocked by overlapping traced files: {list}")
        }
        Blocker::Accounts { reason } => format!("Waiting for account: {reason}"),
        Blocker::Recovery { reason } => format!("Recovery required: {reason}"),
        Blocker::Integration { reason } => format!("Integration blocked: {reason}"),
        Blocker::Failure { reason } => format!("Failed: {reason}"),
        _ => "Blocked".to_owned(),
    }
}

fn detail(snapshot: SessionSnapshot, target: Target) -> Option<Detail> {
    match target.kind {
        TargetKind::Run | TargetKind::Session => {
            let run = snapshot
                .runs
                .into_iter()
                .find(|run| run.run.as_str() == target.id.0)?;
            let mut lines = vec![
                format!("Spec {}", run.spec_id),
                format!("Approved revision {}", run.revision),
            ];
            if let Some(route) = run.route {
                lines.push(format!("Route {} ({})", route.account, route.model));
            }
            if let Some(commit) = run.worktree_commit {
                lines.push(format!("Snapshot {commit}"));
            }
            if let Some(checkpoint) = run.checkpoints.last() {
                lines.push(format!("Checkpoint {}", checkpoint.step));
            }
            if let Some(blocker) = run.blocker.as_ref() {
                lines.push(blocker_line(blocker));
            }
            for event in run.events.into_iter().rev().take(15).rev() {
                if let SessionEventKind::Output { text } = event.kind {
                    lines.push(text.chars().take(500).collect());
                }
            }
            Some(Detail {
                target,
                title: run.title,
                status: state_name(run.state),
                lines,
            })
        }
        TargetKind::Task => {
            let task = snapshot
                .tasks
                .iter()
                .find(|task| task.task.as_str() == target.id.0)?;
            let status = latest_task_status(&snapshot.runs, &task.task);
            let mut lines = vec![
                format!("Spec {}", task.spec_id),
                format!("Approved revision {}", task.revision),
            ];
            if !task.dependencies.is_empty() {
                let deps = task
                    .dependencies
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.push(format!("Dependencies {deps}"));
            }
            if !task.conflicts.is_empty() {
                let conflicts = task
                    .conflicts
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.push(format!("Overlapping files with {conflicts}"));
            }
            Some(Detail {
                target,
                title: task.title.clone(),
                status,
                lines,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        fs,
        future::Future,
        os::unix::fs::PermissionsExt as _,
        path::{Path, PathBuf},
        pin::Pin,
        process::Command,
        sync::Arc,
        time::Duration,
    };

    use axum::body::Body;
    use http_body_util::BodyExt as _;
    use monst_harness::{Harness, HarnessError, WorkerEvent, WorkerLaunch, WorkerOutcome};
    use monst_net::remote::bridge::Actor;
    use monst_orchestrator::{
        AccountConfig, ApprovedTask, Configuration, LocalApproval, ProjectConfig,
    };
    use monst_proto::{
        sessions::{CommitId, TaskContext, Usage},
        spec::{SpecHandle, SpecId},
    };
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt as _;

    use super::*;

    const TOKEN: &str = "synthetic-bridge-key-for-test-only";

    struct HoldHarness;

    impl Harness for HoldHarness {
        fn execute(
            &self,
            _launch: WorkerLaunch,
            events: mpsc::Sender<WorkerEvent>,
            stop: CancellationToken,
        ) -> Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send + '_>>
        {
            Box::pin(async move {
                let _ = events.send(WorkerEvent::Ready).await;
                let _ = events
                    .send(WorkerEvent::Output("working on step".to_owned()))
                    .await;
                let _ = events
                    .send(WorkerEvent::Usage(Usage {
                        input_tokens: 4,
                        output_tokens: 2,
                        cost_microusd: 10,
                    }))
                    .await;
                stop.cancelled().await;
                Ok(WorkerOutcome::Stopped)
            })
        }
    }

    fn git(repo: &Path, args: &[&str]) -> anyhow::Result<String> {
        let out = Command::new("git")
            .current_dir(repo)
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(args)
            .output()?;
        anyhow::ensure!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn setup_config(root: &Path) -> anyhow::Result<Configuration> {
        let repo = root.join("repo");
        fs::create_dir_all(repo.join("specs/E5-monstrator"))?;
        git(&repo, &["init", "-q", "-b", "main"])?;
        git(&repo, &["config", "user.name", "Monst Test"])?;
        git(&repo, &["config", "user.email", "test@localhost"])?;
        fs::write(
            repo.join("specs/E5-monstrator/TS4-daemon-plugin-boundary.md"),
            r#"---
id: "01M8HJAB277GG286Q6VHSNXR4Q"
handle: E5.TS4
kind: tech
parent_id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
status: draft
---

# E5.TS4 Daemon events

## E5.TS4.T1 Serve consistent session events

**ID** `01M8HJAB277M02RCZ7CGRZQSXE`

### E5.TS4.T1.AC1 Share typed contracts

**ID** `01M8HJAB27VCAXGB0MNJDKPAF5`

Serve snapshots and WS events.
"#,
        )?;
        git(&repo, &["add", "."])?;
        git(&repo, &["commit", "-qm", "seed"])?;
        let rev: CommitId = git(&repo, &["rev-parse", "HEAD"])?.parse()?;
        let spec_id: SpecId = "01M8HJAB277M02RCZ7CGRZQSXE".parse()?;
        let crit: SpecId = "01M8HJAB27VCAXGB0MNJDKPAF5".parse()?;
        let handle: SpecHandle = "E5.TS4.T1".parse()?;
        let task = ApprovedTask {
            context: TaskContext {
                task: "events-task".parse()?,
                spec_id,
                spec_path: PathBuf::from("specs/E5-monstrator/TS4-daemon-plugin-boundary.md"),
                handle,
                title: "Serve events".to_owned(),
                revision: rev,
                instruction: "Run events task".to_owned(),
                criteria: vec![crit],
                ranked_context: Vec::new(),
                adrs: Vec::new(),
                traced_files: vec![PathBuf::from("src/events.rs")],
                dependencies: Vec::new(),
            },
            approval: LocalApproval {
                approved_by: "reviewer".to_owned(),
                approved_at_ms: 1_700_000_000_000,
            },
            tools: vec!["Read".to_owned()],
            checks: Vec::new(),
        };
        let acct_dir = root.join("cedar");
        fs::create_dir_all(&acct_dir)?;
        let mut projects = BTreeSet::new();
        projects.insert("local".parse()?);
        Ok(Configuration {
            state_directory: root.join("state"),
            worktree_directory: root.join("worktrees"),
            projects: vec![ProjectConfig {
                project: "local".parse()?,
                repository: repo,
                target: "main".to_owned(),
                tasks: vec![task],
            }],
            accounts: vec![AccountConfig {
                alias: "cedar".parse()?,
                directory: acct_dir,
                model: "claude-sonnet-4-6".to_owned(),
                projects,
                available: true,
                capacity: 2,
                priority: 1,
                headroom_percent: Some(90),
            }],
            parallelism: 2,
        })
    }

    fn write_token(path: &Path, mode: u32) -> anyhow::Result<()> {
        fs::write(path, format!("{TOKEN}\n"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
        Ok(())
    }

    async fn post_bridge(
        app: &Router,
        peer: SocketAddr,
        auth: Option<&str>,
        extra_header: Option<(&str, &str)>,
        body: &AuthorizedRequest,
    ) -> anyhow::Result<(StatusCode, Option<HttpReply>)> {
        let mut builder = axum::http::Request::builder()
            .method("POST")
            .uri("/internal/v1/remote-sessions")
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(auth) = auth {
            builder = builder.header(header::AUTHORIZATION, auth);
        }
        if let Some((name, value)) = extra_header {
            builder = builder.header(name, value);
        }
        let mut req = builder.body(Body::from(serde_json::to_vec(body)?))?;
        req.extensions_mut().insert(ConnectInfo(peer));
        let resp = app.clone().oneshot(req).await?;
        let status = resp.status();
        let bytes = resp.into_body().collect().await?.to_bytes();
        let reply = if status == StatusCode::OK {
            Some(serde_json::from_slice(&bytes)?)
        } else {
            None
        };
        Ok((status, reply))
    }

    #[tokio::test]
    async fn bridge_rejects_bad_permissions_headers_and_untrusted_peers() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let runtime =
            SessionRuntime::from_harness(setup_config(temp.path())?, Arc::new(HoldHarness)).await?;
        let loopback: SocketAddr = "127.0.0.1:47109".parse()?;

        let unsafe_token = temp.path().join("unsafe.token");
        write_token(&unsafe_token, 0o644)?;
        assert!(
            router(runtime.clone(), loopback, &unsafe_token)
                .await
                .is_err()
        );

        let token_path = temp.path().join("bridge.token");
        write_token(&token_path, 0o600)?;
        assert!(
            router(runtime.clone(), "0.0.0.0:47109".parse()?, &token_path)
                .await
                .is_err()
        );
        let app = router(runtime.clone(), loopback, &token_path).await?;
        let body = AuthorizedRequest::new(
            Actor {
                device_id: "dev-a".into(),
                role: Role::Viewer,
            },
            ProjectId("local".into()),
            Operation::Snapshot,
        );
        let auth = format!("Bearer {TOKEN}");

        let (status, _) =
            post_bridge(&app, "192.0.2.10:50000".parse()?, Some(&auth), None, &body).await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = post_bridge(
            &app,
            loopback,
            Some("Bearer wrong-token-value-1234567890123456"),
            None,
            &body,
        )
        .await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = post_bridge(
            &app,
            loopback,
            Some(&auth),
            Some(("origin", "http://127.0.0.1:47109")),
            &body,
        )
        .await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = post_bridge(
            &app,
            loopback,
            Some(&auth),
            Some(("sec-fetch-site", "same-origin")),
            &body,
        )
        .await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        runtime.shutdown().await;
        Ok(())
    }

    async fn call_bridge(
        app: &Router,
        device_id: &str,
        role: Role,
        operation: Operation,
    ) -> anyhow::Result<Reply> {
        let loopback: SocketAddr = "127.0.0.1:47109".parse()?;
        let auth = format!("Bearer {TOKEN}");
        let (status, reply) = post_bridge(
            app,
            loopback,
            Some(&auth),
            None,
            &AuthorizedRequest::new(
                Actor {
                    device_id: device_id.to_owned(),
                    role,
                },
                ProjectId("local".into()),
                operation,
            ),
        )
        .await?;
        anyhow::ensure!(status == StatusCode::OK, "unexpected status {status}");
        reply
            .map(|inner| inner.reply)
            .ok_or_else(|| anyhow::anyhow!("missing JSON reply"))
    }

    async fn setup_bridge_app(temp: &Path) -> anyhow::Result<(SessionRuntime, Router)> {
        let runtime =
            SessionRuntime::from_harness(setup_config(temp)?, Arc::new(HoldHarness)).await?;
        let loopback: SocketAddr = "127.0.0.1:47109".parse()?;
        let token_path = temp.join("bridge.token");
        write_token(&token_path, 0o600)?;
        let app = router(runtime.clone(), loopback, &token_path).await?;
        Ok((runtime, app))
    }

    #[tokio::test]
    async fn bridge_enforces_viewer_permissions_and_returns_503_after_shutdown()
    -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let (runtime, app) = setup_bridge_app(temp.path()).await?;

        let Reply::Snapshot(snap) =
            call_bridge(&app, "viewer-1", Role::Viewer, Operation::Snapshot).await?
        else {
            anyhow::bail!("expected snapshot reply");
        };
        assert_ne!(snap.confirmed_at, 0);
        assert_eq!(snap.tasks.len(), 1);
        assert_eq!(snap.tasks[0].status, "approved");

        for op in [
            Operation::Intent {
                intent: Intent {
                    request_id: RequestId("v-1".into()),
                    action: Action::Approve,
                    target: Some(Target {
                        kind: TargetKind::Review,
                        id: TargetId("rev-1".into()),
                    }),
                    reason: None,
                },
            },
            Operation::Outcome {
                request_id: RequestId("v-1".into()),
            },
        ] {
            let reply = call_bridge(&app, "viewer-1", Role::Viewer, op).await?;
            assert!(matches!(reply, Reply::Forbidden));
        }

        runtime.shutdown().await;
        let loopback: SocketAddr = "127.0.0.1:47109".parse()?;
        let (status, _) = post_bridge(
            &app,
            loopback,
            Some(&format!("Bearer {TOKEN}")),
            None,
            &AuthorizedRequest::new(
                Actor {
                    device_id: "op-a".into(),
                    role: Role::Operator,
                },
                ProjectId("local".into()),
                Operation::Snapshot,
            ),
        )
        .await?;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        Ok(())
    }

    #[tokio::test]
    async fn bridge_scopes_receipts_per_actor_and_rejects_conflicts() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let (runtime, app) = setup_bridge_app(temp.path()).await?;

        let req_id = RequestId("req-1".into());
        let start_intent = Intent {
            request_id: req_id.clone(),
            action: Action::Start,
            target: Some(Target {
                kind: TargetKind::Task,
                id: TargetId("events-task".into()),
            }),
            reason: None,
        };
        let reply = call_bridge(
            &app,
            "op-a",
            Role::Operator,
            Operation::Intent {
                intent: start_intent.clone(),
            },
        )
        .await?;
        assert!(matches!(
            reply,
            Reply::Outcome(Outcome {
                state: OutcomeState::Applied,
                ..
            })
        ));
        let repeated = call_bridge(
            &app,
            "op-a",
            Role::Operator,
            Operation::Intent {
                intent: start_intent,
            },
        )
        .await?;
        assert!(matches!(
            repeated,
            Reply::Outcome(Outcome {
                state: OutcomeState::Applied,
                ..
            })
        ));
        let conflict = call_bridge(
            &app,
            "op-a",
            Role::Operator,
            Operation::Intent {
                intent: Intent {
                    request_id: req_id.clone(),
                    action: Action::Pause,
                    target: Some(Target {
                        kind: TargetKind::Run,
                        id: TargetId("other-run".into()),
                    }),
                    reason: None,
                },
            },
        )
        .await?;
        assert!(matches!(
            conflict,
            Reply::Outcome(Outcome {
                state: OutcomeState::Rejected,
                ..
            })
        ));
        let other_actor = call_bridge(
            &app,
            "op-b",
            Role::Operator,
            Operation::Outcome { request_id: req_id },
        )
        .await?;
        assert!(matches!(
            other_actor,
            Reply::Outcome(Outcome {
                state: OutcomeState::Unknown,
                ..
            })
        ));

        runtime.shutdown().await;
        Ok(())
    }

    #[tokio::test]
    async fn bridge_projects_live_pause_transition_and_task_detail() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let (runtime, app) = setup_bridge_app(temp.path()).await?;

        let reply = call_bridge(
            &app,
            "op-a",
            Role::Operator,
            Operation::Intent {
                intent: Intent {
                    request_id: RequestId("req-start".into()),
                    action: Action::Start,
                    target: Some(Target {
                        kind: TargetKind::Task,
                        id: TargetId("events-task".into()),
                    }),
                    reason: None,
                },
            },
        )
        .await?;
        assert!(matches!(
            reply,
            Reply::Outcome(Outcome {
                state: OutcomeState::Applied,
                ..
            })
        ));

        let run_id = wait_for_running(&app).await?;
        let Reply::Detail(task_detail) = call_bridge(
            &app,
            "op-a",
            Role::Operator,
            Operation::Detail {
                target: Target {
                    kind: TargetKind::Task,
                    id: TargetId("events-task".into()),
                },
            },
        )
        .await?
        else {
            anyhow::bail!("expected task detail");
        };
        assert_eq!(task_detail.status, "running");

        let pause_req = RequestId("pause-1".into());
        let pause_reply = call_bridge(
            &app,
            "op-a",
            Role::Operator,
            Operation::Intent {
                intent: Intent {
                    request_id: pause_req.clone(),
                    action: Action::Pause,
                    target: Some(Target {
                        kind: TargetKind::Session,
                        id: run_id,
                    }),
                    reason: None,
                },
            },
        )
        .await?;
        assert!(matches!(
            pause_reply,
            Reply::Outcome(Outcome {
                state: OutcomeState::Pending,
                ..
            })
        ));
        wait_for_outcome(&app, pause_req, OutcomeState::Applied).await?;
        runtime.shutdown().await;
        Ok(())
    }

    async fn wait_for_running(app: &Router) -> anyhow::Result<TargetId> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Reply::Snapshot(snap) =
                call_bridge(app, "op-a", Role::Operator, Operation::Snapshot).await?
                && let Some(session) = snap.sessions.first()
                && session.status == "running"
            {
                assert_eq!(snap.tasks[0].status, "running");
                return Ok(session.id.clone());
            }
            anyhow::ensure!(
                tokio::time::Instant::now() < deadline,
                "run did not reach running"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    async fn wait_for_outcome(
        app: &Router,
        request_id: RequestId,
        expected: OutcomeState,
    ) -> anyhow::Result<()> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Reply::Outcome(outcome) = call_bridge(
                app,
                "op-a",
                Role::Operator,
                Operation::Outcome {
                    request_id: request_id.clone(),
                },
            )
            .await?
                && outcome.state == expected
            {
                return Ok(());
            }
            anyhow::ensure!(
                tokio::time::Instant::now() < deadline,
                "outcome did not reach expected state"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
}
