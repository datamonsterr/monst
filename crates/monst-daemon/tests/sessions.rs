use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    future::Future,
    net::SocketAddr,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    pin::Pin,
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use futures_util::StreamExt as _;
use http_body_util::BodyExt as _;
use monst_daemon::sessions::{AccountPolicy, SessionAccess, SessionError, SessionRuntime};
use monst_harness::{Harness, HarnessError, WorkerEvent, WorkerLaunch, WorkerOutcome};
use monst_orchestrator::{
    AccountConfig, ApprovedTask, Configuration, LocalApproval, ProjectConfig,
};
use monst_proto::sessions::{
    CommandReceipt, CommandRequest, CommitId, ProjectKey, RequestKey, SessionCommand, SessionEvent,
    SessionFrame, SessionSnapshot, SessionState, TaskContext, Usage,
};
use monst_proto::spec::{SpecHandle, SpecId};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt as _;

type TestResult = Result<(), Box<dyn Error>>;

const SPEC_DOC: &str = r#"---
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
"#;

fn git(repo: &Path, args: &[&str]) -> Result<String, Box<dyn Error>> {
    let out = Command::new("git")
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

struct ScriptedHarness;

impl Harness for ScriptedHarness {
    fn execute(
        &self,
        _launch: WorkerLaunch,
        events: mpsc::Sender<WorkerEvent>,
        _stop: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send + '_>> {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            let _ = events.send(WorkerEvent::Output("step 1".to_owned())).await;
            let _ = events.send(WorkerEvent::Output("step 2".to_owned())).await;
            let _ = events
                .send(WorkerEvent::Usage(Usage {
                    input_tokens: 10,
                    output_tokens: 5,
                    cost_microusd: 42,
                }))
                .await;
            Ok(WorkerOutcome::Complete)
        })
    }
}

fn setup_config(root: &Path) -> Result<Configuration, Box<dyn Error>> {
    let repo = root.join("repo");
    fs::create_dir_all(repo.join("specs/E5-monstrator"))?;
    git(&repo, &["init", "-q", "-b", "main"])?;
    git(&repo, &["config", "user.name", "Monst Test"])?;
    git(&repo, &["config", "user.email", "test@localhost"])?;
    fs::write(
        repo.join("specs/E5-monstrator/TS4-daemon-plugin-boundary.md"),
        SPEC_DOC,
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

#[tokio::test]
async fn non_loopback_listener_and_read_only_access_are_rejected() -> TestResult {
    let temp = tempfile::tempdir()?;
    let config = setup_config(temp.path())?;
    let runtime = SessionRuntime::from_harness(config, Arc::new(ScriptedHarness)).await?;

    let err = runtime
        .router("0.0.0.0:7824".parse()?)
        .err()
        .ok_or("expected non-loopback rejection")?;
    assert!(matches!(err, SessionError::NonLoopback));

    let read_access = SessionAccess::read("local".parse()?);
    let cmd_err = runtime
        .command(
            &read_access,
            CommandRequest {
                request_id: "r1".parse()?,
                command: SessionCommand::Start {
                    task: "events-task".parse()?,
                },
            },
        )
        .await
        .err()
        .ok_or("expected forbidden command")?;
    assert!(matches!(cmd_err, SessionError::Forbidden));

    let receipt_err = runtime
        .receipt(&read_access, "r1".parse()?)
        .await
        .err()
        .ok_or("expected forbidden receipt")?;
    assert!(matches!(receipt_err, SessionError::Forbidden));

    runtime.shutdown().await;
    Ok(())
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn http_api_ws_and_cross_origin_checks_work_end_to_end() -> TestResult {
    let temp = tempfile::tempdir()?;
    let config = setup_config(temp.path())?;
    let runtime = SessionRuntime::from_harness(config, Arc::new(ScriptedHarness)).await?;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let router = runtime.router(addr)?;
    let ws_router = router.clone();
    let server = tokio::spawn(async move {
        let _ = axum::serve(
            listener,
            ws_router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    });

    let host = addr.to_string();

    // Non-loopback peer address, cross-origin, cross-port, and bad Host must all return 403.
    let mut non_loopback_req = Request::builder()
        .method("GET")
        .uri("/api/projects/local/sessions")
        .header("host", &host)
        .body(Body::empty())?;
    non_loopback_req
        .extensions_mut()
        .insert(ConnectInfo("192.0.2.10:54321".parse::<SocketAddr>()?));
    assert_eq!(
        router.clone().oneshot(non_loopback_req).await?.status(),
        StatusCode::FORBIDDEN
    );

    let bad_origin = Request::builder()
        .method("POST")
        .uri("/api/projects/local/sessions/commands")
        .header("host", &host)
        .header("origin", "http://evil.example")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"request_id":"x","command":{"type":"start","task":"events-task"}}"#,
        ))?;
    assert_eq!(
        router.clone().oneshot(bad_origin).await?.status(),
        StatusCode::FORBIDDEN
    );

    let cross_port = Request::builder()
        .method("POST")
        .uri("/api/projects/local/sessions/commands")
        .header("host", &host)
        .header("sec-fetch-site", "same-site")
        .header("origin", "http://127.0.0.1:9999")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"request_id":"x2","command":{"type":"start","task":"events-task"}}"#,
        ))?;
    assert_eq!(
        router.clone().oneshot(cross_port).await?.status(),
        StatusCode::FORBIDDEN
    );

    let bad_host = Request::builder()
        .method("GET")
        .uri("/api/projects/local/sessions")
        .header("host", "evil.example:7824")
        .body(Body::empty())?;
    assert_eq!(
        router.clone().oneshot(bad_host).await?.status(),
        StatusCode::FORBIDDEN
    );

    // Connect WebSocket and read initial snapshot.
    let (mut ws, _) =
        connect_async(format!("ws://{addr}/api/projects/local/sessions/events")).await?;
    let first_msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await?
        .ok_or("missing ws snapshot")??;
    let Message::Text(first_text) = first_msg else {
        return Err("expected text ws frame".into());
    };
    let first_frame: SessionFrame = serde_json::from_str(&first_text)?;
    let SessionFrame::Snapshot { snapshot } = first_frame else {
        return Err("expected initial snapshot frame".into());
    };
    assert_eq!(snapshot.project.as_str(), "local");
    assert_eq!(snapshot.tasks.len(), 1);

    // Submit same-origin command over HTTP.
    let req_id: RequestKey = "http-start-1".parse()?;
    let cmd_body = serde_json::to_vec(&CommandRequest {
        request_id: req_id.clone(),
        command: SessionCommand::Start {
            task: "events-task".parse()?,
        },
    })?;
    let post_req = Request::builder()
        .method("POST")
        .uri("/api/projects/local/sessions/commands")
        .header("host", &host)
        .header("origin", format!("http://{addr}"))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body(Body::from(cmd_body))?;
    let resp = router.clone().oneshot(post_req).await?;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await?.to_bytes();
    let receipt: CommandReceipt = serde_json::from_slice(&body)?;

    // Receipt lookup returns same run.
    let get_receipt = Request::builder()
        .method("GET")
        .uri(format!("/api/projects/local/sessions/commands/{req_id}"))
        .header("host", &host)
        .body(Body::empty())?;
    let receipt_resp = router.clone().oneshot(get_receipt).await?;
    assert_eq!(receipt_resp.status(), StatusCode::OK);
    let looked_up: CommandReceipt =
        serde_json::from_slice(&receipt_resp.into_body().collect().await?.to_bytes())?;
    assert_eq!(looked_up.run, receipt.run);

    // Observe WebSocket events until run reaches MergeQueued.
    let mut seen_seq = snapshot.sequence;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if tokio::time::Instant::now() >= deadline {
            return Err("timed out waiting for MergeQueued over WS".into());
        }
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await?
            .ok_or("ws closed early")??;
        let Message::Text(text) = msg else {
            continue;
        };
        let frame: SessionFrame = serde_json::from_str(&text)?;
        match frame {
            SessionFrame::Snapshot { snapshot } => {
                assert!(snapshot.sequence >= seen_seq);
                seen_seq = snapshot.sequence;
                if snapshot
                    .runs
                    .iter()
                    .any(|r| r.run == receipt.run && r.state == SessionState::MergeQueued)
                {
                    break;
                }
            }
            SessionFrame::Event { event } => {
                assert_eq!(event.sequence, seen_seq + 1);
                seen_seq = event.sequence;
                if matches!(
                    event.kind,
                    monst_proto::sessions::SessionEventKind::StateChanged {
                        state: SessionState::MergeQueued,
                        ..
                    }
                ) {
                    break;
                }
            }
            _ => {}
        }
    }

    // Bounded history endpoint with `limit=2` and `before` cursor.
    let hist_req = Request::builder()
        .method("GET")
        .uri(format!(
            "/api/projects/local/sessions/runs/{}/events?limit=2",
            receipt.run
        ))
        .header("host", &host)
        .body(Body::empty())?;
    let hist_resp = router.clone().oneshot(hist_req).await?;
    assert_eq!(hist_resp.status(), StatusCode::OK);
    let page1: Vec<SessionEvent> =
        serde_json::from_slice(&hist_resp.into_body().collect().await?.to_bytes())?;
    assert_eq!(page1.len(), 2);
    let first_seq = page1.first().ok_or("missing event")?.sequence;

    let hist_req2 = Request::builder()
        .method("GET")
        .uri(format!(
            "/api/projects/local/sessions/runs/{}/events?before={first_seq}&limit=2",
            receipt.run
        ))
        .header("host", &host)
        .body(Body::empty())?;
    let page2: Vec<SessionEvent> = serde_json::from_slice(
        &router
            .clone()
            .oneshot(hist_req2)
            .await?
            .into_body()
            .collect()
            .await?
            .to_bytes(),
    )?;
    assert_ne!(page2.len(), 0);
    assert!(page2.iter().all(|ev| ev.sequence < first_seq));

    // Update account policy via HTTP PUT.
    let put_policy = Request::builder()
        .method("PUT")
        .uri("/api/session-accounts/cedar")
        .header("host", &host)
        .header("origin", format!("http://{addr}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&AccountPolicy {
            available: false,
            projects: BTreeSet::new(),
        })?))?;
    assert_eq!(
        router.clone().oneshot(put_policy).await?.status(),
        StatusCode::NO_CONTENT
    );

    // Snapshot reflects updated account availability (removed from project view).
    let snap_req = Request::builder()
        .method("GET")
        .uri("/api/projects/local/sessions")
        .header("host", &host)
        .body(Body::empty())?;
    let snap: SessionSnapshot = serde_json::from_slice(
        &router
            .oneshot(snap_req)
            .await?
            .into_body()
            .collect()
            .await?
            .to_bytes(),
    )?;
    assert_eq!(snap.accounts.len(), 0);

    let _ = ws.close(None).await;
    runtime.shutdown().await;
    server.abort();
    Ok(())
}

#[tokio::test]
async fn session_runtime_open_validates_manifest_and_executes_fake_claude() -> TestResult {
    let temp = tempfile::tempdir()?;
    let config = setup_config(temp.path())?;
    let worker = temp.path().join("dummy-claude");
    fs::write(
        &worker,
        r#"#!/usr/bin/env python3
import json, sys
sys.stdin.readline()
print(json.dumps({"type": "system", "subtype": "init"}), flush=True)
print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": "ok", "usage": {"input_tokens": 5, "output_tokens": 3}, "total_cost_usd": 0.001}), flush=True)
"#,
    )?;
    let mut perms = fs::metadata(&worker)?.permissions();
    perms.set_mode(0o700);
    fs::set_permissions(&worker, perms)?;

    let project_cfg = &config.projects[0];
    let acct_cfg = &config.accounts[0];
    let manifest = serde_json::json!({
        "claude_executable": worker,
        "worker_timeout_seconds": 15,
        "orchestrator": {
            "state_directory": config.state_directory,
            "worktree_directory": config.worktree_directory,
            "projects": [{
                "project": project_cfg.project,
                "repository": project_cfg.repository,
                "target": project_cfg.target,
                "tasks": project_cfg.tasks,
            }],
            "accounts": [{
                "alias": acct_cfg.alias,
                "directory": acct_cfg.directory,
                "model": acct_cfg.model,
                "projects": acct_cfg.projects,
                "available": acct_cfg.available,
                "capacity": acct_cfg.capacity,
                "priority": acct_cfg.priority,
            }],
        }
    });
    let manifest_path = temp.path().join("sessions.json");
    fs::write(&manifest_path, serde_json::to_vec_pretty(&manifest)?)?;

    let runtime = SessionRuntime::open(&manifest_path).await?;
    let project: ProjectKey = "local".parse()?;
    let access = SessionAccess::operate(project);
    let receipt = runtime
        .command(
            &access,
            CommandRequest {
                request_id: "open-1".parse()?,
                command: SessionCommand::Start {
                    task: "events-task".parse()?,
                },
            },
        )
        .await?;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let snap = runtime.snapshot(&access).await?;
        if snap
            .runs
            .iter()
            .any(|r| r.run == receipt.run && r.state == SessionState::MergeQueued)
        {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "run did not finish");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    runtime.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn live_work_ui_routes_and_form_actions_work_on_loopback() -> TestResult {
    let temp = tempfile::tempdir()?;
    let config = setup_config(temp.path())?;
    let runtime = SessionRuntime::from_harness(config, Arc::new(ScriptedHarness)).await?;

    let addr: SocketAddr = "127.0.0.1:7824".parse()?;
    let router = runtime.standalone_router(addr)?;
    let host = addr.to_string();

    // Render live work graph, list, sessions, accounts, and assets.
    for (uri, needle) in [
        ("/projects/local/work", "app-shell"),
        ("/projects/local/work?view=list", "work-list"),
        ("/projects/local/sessions", "Approved tasks"),
        ("/projects/local/settings/accounts", "cedar"),
        ("/assets/work.css", ".work-graph-canvas"),
        ("/assets/work.js", "WebSocket"),
    ] {
        let req = Request::builder()
            .method("GET")
            .uri(uri)
            .header("host", &host)
            .body(Body::empty())?;
        let resp = router.clone().oneshot(req).await?;
        assert_eq!(resp.status(), StatusCode::OK, "GET {uri}");
        let body = String::from_utf8(resp.into_body().collect().await?.to_bytes().to_vec())?;
        assert!(body.contains(needle), "missing {needle} in {uri}");
    }

    // Cross-origin form submission must be rejected.
    let bad_form = Request::builder()
        .method("POST")
        .uri("/projects/local/work/commands")
        .header("host", &host)
        .header("origin", "http://evil.example")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(
            "action=start&target=events-task&request_id=ui-bad",
        ))?;
    assert_eq!(
        router.clone().oneshot(bad_form).await?.status(),
        StatusCode::FORBIDDEN
    );

    // Same-origin form submission starts the task and redirects.
    let good_form = Request::builder()
        .method("POST")
        .uri("/projects/local/work/commands")
        .header("host", &host)
        .header("origin", format!("http://{host}"))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(
            "action=start&target=events-task&request_id=ui-start-1",
        ))?;
    let post_resp = router.clone().oneshot(good_form).await?;
    assert_eq!(post_resp.status(), StatusCode::SEE_OTHER);
    let location = post_resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or("missing redirect location")?;
    let run_id = location
        .split("inspect=")
        .nth(1)
        .ok_or("missing run id in redirect")?;

    let detail_req = Request::builder()
        .method("GET")
        .uri(format!("/projects/local/runs/{run_id}"))
        .header("host", &host)
        .body(Body::empty())?;
    let detail_resp = router.oneshot(detail_req).await?;
    assert_eq!(detail_resp.status(), StatusCode::OK);
    let detail_body =
        String::from_utf8(detail_resp.into_body().collect().await?.to_bytes().to_vec())?;
    assert!(detail_body.contains("Ordered output and event ledger"));
    assert!(detail_body.contains("Verification unavailable"));

    runtime.shutdown().await;
    Ok(())
}

struct RecordingPlugin {
    project: monst_plugin_host::ProjectId,
    fail_on_event: bool,
    events: Arc<Mutex<Vec<monst_plugin_host::PluginEvent>>>,
}

impl monst_plugin_host::BuiltinPlugin for RecordingPlugin {
    fn register(
        &mut self,
        request: monst_plugin_host::RegisterRequest,
    ) -> monst_plugin_host::PluginFuture<'_, monst_plugin_host::Registration> {
        let project = self.project.clone();
        Box::pin(async move {
            let mut projects = BTreeSet::new();
            projects.insert(project);
            let mut capabilities = BTreeSet::new();
            capabilities.insert(monst_plugin_host::Capability::SessionEvents);
            Ok(monst_plugin_host::Registration {
                contract_version: request.contract_version,
                projects,
                capabilities,
            })
        })
    }

    fn on_event<'a>(
        &'a mut self,
        event: &'a monst_plugin_host::PluginEvent,
    ) -> monst_plugin_host::PluginFuture<'a, ()> {
        let fail = self.fail_on_event;
        let events = Arc::clone(&self.events);
        let event = event.clone();
        Box::pin(async move {
            if fail {
                return Err("plugin callback fault".to_owned());
            }
            if let Ok(mut guard) = events.lock() {
                guard.push(event);
            }
            Ok(())
        })
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn plugin_host_delivers_scoped_events_and_isolates_failures() -> TestResult {
    use monst_plugin_host::{
        Capability, PluginAdapter, PluginId, PluginPolicy, PluginStatus, ProjectId,
    };

    let temp = tempfile::tempdir()?;
    let config = setup_config(temp.path())?;
    let runtime = SessionRuntime::from_harness(config, Arc::new(ScriptedHarness)).await?;

    let local_proj: ProjectId = "local".parse()?;
    let other_proj: ProjectId = "other".parse()?;

    let local_events = Arc::new(Mutex::new(Vec::new()));
    let other_events = Arc::new(Mutex::new(Vec::new()));

    let mut local_policy = PluginPolicy::default();
    local_policy.projects.insert(local_proj.clone());
    local_policy.capabilities.insert(Capability::SessionEvents);

    let mut other_policy = PluginPolicy::default();
    other_policy.projects.insert(other_proj.clone());
    other_policy.capabilities.insert(Capability::SessionEvents);

    let local_id: PluginId = "local-watcher".parse()?;
    let other_id: PluginId = "other-watcher".parse()?;
    let failing_id: PluginId = "failing-watcher".parse()?;

    runtime
        .plugins()
        .register(
            local_id.clone(),
            PluginAdapter::Builtin(Box::new(RecordingPlugin {
                project: local_proj.clone(),
                fail_on_event: false,
                events: Arc::clone(&local_events),
            })),
            local_policy.clone(),
        )
        .await?;
    runtime
        .plugins()
        .register(
            other_id.clone(),
            PluginAdapter::Builtin(Box::new(RecordingPlugin {
                project: other_proj,
                fail_on_event: false,
                events: Arc::clone(&other_events),
            })),
            other_policy,
        )
        .await?;
    runtime
        .plugins()
        .register(
            failing_id.clone(),
            PluginAdapter::Builtin(Box::new(RecordingPlugin {
                project: local_proj,
                fail_on_event: true,
                events: Arc::new(Mutex::new(Vec::new())),
            })),
            local_policy,
        )
        .await?;

    let project: ProjectKey = "local".parse()?;
    let access = SessionAccess::operate(project);
    let receipt = runtime
        .command(
            &access,
            CommandRequest {
                request_id: "plug-1".parse()?,
                command: SessionCommand::Start {
                    task: "events-task".parse()?,
                },
            },
        )
        .await?;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let count = local_events.lock().map_or(0, |g| g.len());
        let failed = matches!(
            runtime.plugins().status(&failing_id),
            Some(PluginStatus::Failed(_))
        );
        if count >= 2 && failed {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "plugin events not observed"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    let captured = local_events.lock().map_or_default(|g| g.clone());
    assert!(captured.iter().all(|ev| ev.project.as_str() == "local"));
    assert!(captured.iter().any(|ev| {
        ev.subject["run"].as_str() == Some(receipt.run.as_str())
            && ev.subject["task"].as_str() == Some("events-task")
            && ev.subject["spec_id"].as_str() == Some("01M8HJAB277M02RCZ7CGRZQSXE")
    }));
    assert_eq!(other_events.lock().map_or(0, |g| g.len()), 0);

    // Daemon session runtime stays available despite failing plugin.
    let snap = runtime.snapshot(&access).await?;
    assert_eq!(snap.runs.len(), 1);

    runtime.shutdown().await;
    Ok(())
}
