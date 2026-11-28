use std::{
    error::Error,
    fs,
    net::{TcpListener, UdpSocket},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

use monst_net::{
    InvitationCode, RelayMode, SecretKey,
    remote::{
        Detail, ErrorCode, Invitation, Outcome, OutcomeState, Pairing, Project, ProjectId,
        Response, Role, Snapshot, TargetKind,
    },
    transport::Client,
};
use monst_proto::{
    sessions::{CommitId, TaskContext},
    spec::{SpecHandle, SpecId},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::time::sleep;

type TestResult = Result<(), Box<dyn Error>>;

const BRIDGE_TOKEN: &str = "synthetic-e8-e5-bridge-token-for-integration-test";

const EPIC_DOC: &str = r#"---
id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
handle: E5
kind: epic
status: draft
---

# E5 Monstrator
"#;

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

const DUMMY_WORKER: &str = r#"#!/usr/bin/env python3
import json
import os
from pathlib import Path
import signal
import sys
import time

stopping = False
def handle_stop(_signum, _frame):
    global stopping
    stopping = True

signal.signal(signal.SIGTERM, handle_stop)
prompt = json.loads(sys.stdin.readline())["message"]["content"][0]["text"]
print(json.dumps({"type": "system", "subtype": "init"}), flush=True)
work = Path("src/events.rs")
work.parent.mkdir(parents=True, exist_ok=True)
if "Resume from durable snapshot" in prompt:
    if not work.exists():
        print(json.dumps({"type": "result", "subtype": "error_during_execution", "is_error": True, "errors": ["missing checkpoint work"]}), flush=True)
        sys.exit(2)
    print(json.dumps({"type": "assistant", "message": {"content": [{"type": "text", "text": "Resumed from durable checkpoint"}]}}), flush=True)
    print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": "ok", "usage": {"input_tokens": 6, "output_tokens": 4}, "total_cost_usd": 0.002}), flush=True)
    sys.exit(0)

work.write_text("pub fn checkpointed() -> bool { true }\n", encoding="utf-8")
print(json.dumps({"type": "assistant", "message": {"content": [{"type": "text", "text": 'MONST {"operation":"plan.step","step":"Write checkpointed file","criteria":["01M8HJAB27VCAXGB0MNJDKPAF5"],"claim":"complete"}'}]}}), flush=True)
deadline = time.monotonic() + 30.0
while not stopping and time.monotonic() < deadline:
    time.sleep(0.05)
sys.exit(0)
"#;

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn terminate(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(mut child) = self.0.take() else {
            return Ok(());
        };
        let pid = child.id().to_string();
        let _ = Command::new("kill").args(["-TERM", &pid]).status();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out waiting for child process to stop".into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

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

fn free_loopback_addr() -> Result<String, Box<dyn Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.to_string())
}

fn free_udp_port() -> Result<u16, Box<dyn Error>> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    Ok(socket.local_addr()?.port())
}

struct Fixture {
    repo: PathBuf,
    sessions_file: PathBuf,
    data_dir: PathBuf,
    token_file: PathBuf,
}

fn setup_fixture(root: &Path) -> Result<Fixture, Box<dyn Error>> {
    let repo = root.join("repo");
    fs::create_dir_all(repo.join("specs/E5-monstrator"))?;
    git(&repo, &["init", "-q", "-b", "main"])?;
    git(&repo, &["config", "user.name", "Monst Test"])?;
    git(&repo, &["config", "user.email", "test@localhost"])?;
    fs::write(repo.join("specs/E5-monstrator/spec.md"), EPIC_DOC)?;
    fs::write(
        repo.join("specs/E5-monstrator/TS4-daemon-plugin-boundary.md"),
        SPEC_DOC,
    )?;
    git(&repo, &["add", "."])?;
    git(&repo, &["commit", "-qm", "seed"])?;
    let rev: CommitId = git(&repo, &["rev-parse", "HEAD"])?.parse()?;

    let worker = root.join("dummy-claude");
    fs::write(&worker, DUMMY_WORKER)?;
    fs::set_permissions(&worker, fs::Permissions::from_mode(0o700))?;

    let acct_dir = root.join("cedar");
    fs::create_dir_all(&acct_dir)?;
    let spec_id: SpecId = "01M8HJAB277M02RCZ7CGRZQSXE".parse()?;
    let crit: SpecId = "01M8HJAB27VCAXGB0MNJDKPAF5".parse()?;
    let handle: SpecHandle = "E5.TS4.T1".parse()?;
    let task = TaskContext {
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
    };
    let manifest = json!({
        "claude_executable": worker,
        "worker_timeout_seconds": 30,
        "orchestrator": {
            "state_directory": root.join("data/sessions"),
            "worktree_directory": root.join("data/worktrees"),
            "projects": [{
                "project": "local",
                "repository": repo,
                "target": "main",
                "tasks": [{
                    "context": task,
                    "approval": {
                        "approved_by": "fixture-operator",
                        "approved_at_ms": 1_700_000_000_000u64,
                    },
                    "tools": ["Read"],
                }],
            }],
            "accounts": [{
                "alias": "cedar",
                "directory": acct_dir,
                "model": "claude-sonnet-4-6",
                "projects": ["local"],
                "available": true,
                "capacity": 2,
                "priority": 1,
            }],
        }
    });
    let sessions_file = root.join("sessions.json");
    fs::write(&sessions_file, serde_json::to_vec_pretty(&manifest)?)?;
    fs::set_permissions(&sessions_file, fs::Permissions::from_mode(0o600))?;

    let data_dir = root.join("data");
    fs::create_dir_all(&data_dir)?;
    let token_file = root.join("bridge.token");
    fs::write(&token_file, format!("{BRIDGE_TOKEN}\n"))?;
    fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600))?;

    Ok(Fixture {
        repo,
        sessions_file,
        data_dir,
        token_file,
    })
}

async fn start_monstd(fixture: &Fixture) -> Result<(ChildGuard, String), Box<dyn Error>> {
    let addr = free_loopback_addr()?;
    let log = fs::File::create(fixture.data_dir.join("monstd.stderr.log"))?;
    let child = Command::new(env!("CARGO_BIN_EXE_monstd"))
        .arg("--project")
        .arg(&fixture.repo)
        .arg("--sessions")
        .arg(&fixture.sessions_file)
        .arg("--data-dir")
        .arg(&fixture.data_dir)
        .arg("--listen")
        .arg(&addr)
        .env("MONST_REMOTE_BRIDGE_TOKEN_FILE", &fixture.token_file)
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()?;
    let mut guard = ChildGuard::new(child);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while tokio::net::TcpStream::connect(&addr).await.is_err() {
        if let Some(status) = guard.0.as_mut().ok_or("missing monstd child")?.try_wait()? {
            let stderr =
                fs::read_to_string(fixture.data_dir.join("monstd.stderr.log")).unwrap_or_default();
            return Err(format!("monstd exited early with {status}: {stderr}").into());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err("timed out waiting for monstd listener".into());
        }
        sleep(Duration::from_millis(30)).await;
    }
    Ok((guard, addr))
}

async fn start_remote(
    data_dir: &Path,
    udp_port: u16,
    bridge_url: Option<&str>,
    token_file: Option<&Path>,
) -> Result<ChildGuard, Box<dyn Error>> {
    let log = fs::File::create(data_dir.join("monstd-remote.stderr.log"))?;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_monstd-remote"));
    cmd.args(["serve", "--data-dir"])
        .arg(data_dir)
        .env("MONST_REMOTE_PORT", udp_port.to_string())
        .env("MONST_REMOTE_DIRECT_ONLY", "1")
        .stdout(Stdio::null())
        .stderr(log);
    if let (Some(url), Some(token)) = (bridge_url, token_file) {
        cmd.env("MONST_REMOTE_BRIDGE_URL", url)
            .env("MONST_REMOTE_BRIDGE_TOKEN_FILE", token);
    } else {
        cmd.env_remove("MONST_REMOTE_BRIDGE_URL")
            .env_remove("MONST_REMOTE_BRIDGE_TOKEN_FILE");
    }
    let mut guard = ChildGuard::new(cmd.spawn()?);
    let socket = data_dir.join("remote/control.sock");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while !socket.exists() {
        if let Some(status) = guard
            .0
            .as_mut()
            .ok_or("missing monstd-remote child")?
            .try_wait()?
        {
            let stderr =
                fs::read_to_string(data_dir.join("monstd-remote.stderr.log")).unwrap_or_default();
            return Err(format!("monstd-remote exited early with {status}: {stderr}").into());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err("timed out waiting for monstd-remote control socket".into());
        }
        sleep(Duration::from_millis(30)).await;
    }
    Ok(guard)
}

fn remote_ctl<T: DeserializeOwned>(data_dir: &Path, args: &[&str]) -> Result<T, Box<dyn Error>> {
    let out = Command::new(env!("CARGO_BIN_EXE_monstd-remote"))
        .args(args)
        .env("MONST_REMOTE_DATA_DIR", data_dir)
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "monstd-remote {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    let resp: Response<T> = serde_json::from_slice(&out.stdout)?;
    match resp {
        Response::Ok { data } => Ok(data),
        Response::Error { code, message } => {
            Err(format!("monstd-remote {args:?} error {code:?}: {message}").into())
        }
        _ => Err("unknown monstd-remote response".into()),
    }
}

async fn exchange<T: DeserializeOwned>(
    client: &Client,
    addr: &monst_net::EndpointAddr,
    value: Value,
) -> Result<Response<T>, Box<dyn Error>> {
    let bytes = client
        .request(addr.clone(), &serde_json::to_vec(&value)?)
        .await?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn unwrap_ok<T>(response: Response<T>) -> Result<T, Box<dyn Error>> {
    match response {
        Response::Ok { data } => Ok(data),
        Response::Error { code, message } => Err(format!("{code:?}: {message}").into()),
        _ => Err("unknown response".into()),
    }
}

async fn wait_for_session_status(
    client: &Client,
    addr: &monst_net::EndpointAddr,
    expected: &str,
) -> Result<Snapshot, Box<dyn Error>> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let snap = unwrap_ok(
            exchange::<Snapshot>(
                client,
                addr,
                json!({"op": "snapshot", "project_id": "local"}),
            )
            .await?,
        )?;
        if snap
            .sessions
            .first()
            .is_some_and(|session| session.status == expected)
        {
            return Ok(snap);
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!("timed out waiting for session status {expected}").into());
        }
        sleep(Duration::from_millis(40)).await;
    }
}

fn short_tempdir() -> Result<tempfile::TempDir, Box<dyn Error>> {
    let base = std::env::temp_dir();
    let dir = if base.as_os_str().len() > 48 && Path::new("/tmp").is_dir() {
        tempfile::Builder::new().prefix("mr-").tempdir_in("/tmp")?
    } else {
        tempfile::Builder::new().prefix("mr-").tempdir()?
    };
    Ok(dir)
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn monstd_and_monstd_remote_persist_sessions_receipts_and_access_across_restart() -> TestResult
{
    let temp = short_tempdir()?;
    let fixture = setup_fixture(temp.path())?;

    let trace_reconcile = Command::new(env!("CARGO_BIN_EXE_monstd"))
        .arg("--project")
        .arg(&fixture.repo)
        .arg("--data-dir")
        .arg(&fixture.data_dir)
        .args(["trace", "reconcile"])
        .output()?;
    assert!(
        trace_reconcile.status.success(),
        "trace reconcile failed: {}",
        String::from_utf8_lossy(&trace_reconcile.stderr)
    );
    assert!(fixture.data_dir.join("spec.sqlite").exists());
    assert!(fixture.data_dir.join("trace.sqlite").exists());

    let (mut monstd_child, listen_addr) = start_monstd(&fixture).await?;
    let bridge_url = format!("http://{listen_addr}/internal/v1/remote-sessions");
    let udp_port = free_udp_port()?;
    let mut remote_child = start_remote(
        &fixture.data_dir,
        udp_port,
        Some(&bridge_url),
        Some(&fixture.token_file),
    )
    .await?;

    let daemon_id: String = remote_ctl(&fixture.data_dir, &["identity"])?;
    let registered: Project = remote_ctl(
        &fixture.data_dir,
        &["register", "local", "Local demo project"],
    )?;
    assert_eq!(registered.id, ProjectId("local".to_owned()));
    let invite: Invitation = remote_ctl(&fixture.data_dir, &["invite", "300"])?;
    let parsed_invite: InvitationCode = invite.code.parse()?;
    assert_eq!(parsed_invite.daemon().id.to_string(), daemon_id);
    let addr = parsed_invite.daemon().clone();

    let admin = Client::with_key(SecretKey::from_bytes(&[11; 32]), RelayMode::Disabled).await?;
    let viewer = Client::with_key(SecretKey::from_bytes(&[12; 32]), RelayMode::Disabled).await?;

    let admin_pair = unwrap_ok(
        exchange::<Pairing>(
            &admin,
            &addr,
            json!({"op": "pair", "label": "Demo laptop", "invitation": invite.code}),
        )
        .await?,
    )?;
    assert_eq!(admin_pair.device.role, Role::Admin);
    let viewer_invite = unwrap_ok(
        exchange::<Invitation>(
            &admin,
            &addr,
            json!({"op": "issue_invitation", "role": "viewer", "ttl_seconds": 300}),
        )
        .await?,
    )?;
    let viewer_pair = unwrap_ok(
        exchange::<Pairing>(
            &viewer,
            &addr,
            json!({"op": "pair", "label": "Demo viewer", "invitation": viewer_invite.code}),
        )
        .await?,
    )?;
    assert_eq!(viewer_pair.device.role, Role::Viewer);

    // Viewer can read snapshots, but is denied mutations and receipt queries.
    let viewer_snap = unwrap_ok(
        exchange::<Snapshot>(
            &viewer,
            &addr,
            json!({"op": "snapshot", "project_id": "local"}),
        )
        .await?,
    )?;
    assert_eq!(viewer_snap.project_label, "Local demo project");
    assert_eq!(viewer_snap.tasks[0].status, "approved");
    assert!(matches!(
        exchange::<Value>(
            &viewer,
            &addr,
            json!({
                "op": "intent",
                "project_id": "local",
                "request_id": "viewer-try",
                "action": "start",
                "target": {"kind": "task", "id": "events-task"}
            })
        )
        .await?,
        Response::Error {
            code: ErrorCode::Forbidden,
            ..
        }
    ));

    // Admin starts task, observes checkpointed running session + detail, then pauses.
    let start_outcome = unwrap_ok(
        exchange::<Outcome>(
            &admin,
            &addr,
            json!({
                "op": "intent",
                "project_id": "local",
                "request_id": "demo-start-1",
                "action": "start",
                "target": {"kind": "task", "id": "events-task"}
            }),
        )
        .await?,
    )?;
    assert_eq!(start_outcome.state, OutcomeState::Applied);

    let running_snap = wait_for_session_status(&admin, &addr, "running").await?;
    let run_id = running_snap.sessions[0].id.clone();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let snap = unwrap_ok(
            exchange::<Snapshot>(
                &admin,
                &addr,
                json!({"op": "snapshot", "project_id": "local"}),
            )
            .await?,
        )?;
        if snap.sessions[0].checkpoint.is_some() {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "checkpoint never appeared in remote snapshot"
        );
        sleep(Duration::from_millis(40)).await;
    }

    let detail = unwrap_ok(
        exchange::<Detail>(
            &admin,
            &addr,
            json!({
                "op": "detail",
                "project_id": "local",
                "target": {"kind": "session", "id": run_id}
            }),
        )
        .await?,
    )?;
    assert_eq!(detail.target.kind, TargetKind::Session);
    assert_eq!(detail.status, "running");
    assert!(
        detail
            .lines
            .iter()
            .any(|line| line.contains("Write checkpointed file"))
    );

    // Pause returns Pending (or Applied if stopped fast), and reconciles to Applied + paused.
    let pause_outcome = unwrap_ok(
        exchange::<Outcome>(
            &admin,
            &addr,
            json!({
                "op": "intent",
                "project_id": "local",
                "request_id": "demo-pause-1",
                "action": "pause",
                "target": {"kind": "session", "id": run_id}
            }),
        )
        .await?,
    )?;
    assert!(matches!(
        pause_outcome.state,
        OutcomeState::Pending | OutcomeState::Applied
    ));
    wait_for_session_status(&admin, &addr, "paused").await?;

    // Conflicting reuse of request_id is rejected; identical replay returns Applied.
    let conflict = unwrap_ok(
        exchange::<Outcome>(
            &admin,
            &addr,
            json!({
                "op": "intent",
                "project_id": "local",
                "request_id": "demo-start-1",
                "action": "pause",
                "target": {"kind": "session", "id": run_id}
            }),
        )
        .await?,
    )?;
    assert_eq!(conflict.state, OutcomeState::Rejected);

    // Restart both daemons: verify bridge-down separation first, then full recovery.
    remote_child.terminate()?;
    monstd_child.terminate()?;

    let mut remote_only = start_remote(&fixture.data_dir, udp_port, None, None).await?;
    let projects =
        unwrap_ok(exchange::<Vec<Project>>(&admin, &addr, json!({"op": "projects"})).await?)?;
    assert_eq!(projects.len(), 1);
    assert!(matches!(
        exchange::<Value>(
            &admin,
            &addr,
            json!({"op": "snapshot", "project_id": "local"})
        )
        .await?,
        Response::Error {
            code: ErrorCode::BridgeUnavailable,
            ..
        }
    ));
    remote_only.terminate()?;

    let (mut monstd_restarted, restarted_addr) = start_monstd(&fixture).await?;
    let restarted_bridge = format!("http://{restarted_addr}/internal/v1/remote-sessions");
    let mut remote_restarted = start_remote(
        &fixture.data_dir,
        udp_port,
        Some(&restarted_bridge),
        Some(&fixture.token_file),
    )
    .await?;

    // Paired identity, paused session + checkpoint, and command receipts survive restart.
    let recovered = unwrap_ok(
        exchange::<Snapshot>(
            &admin,
            &addr,
            json!({"op": "snapshot", "project_id": "local"}),
        )
        .await?,
    )?;
    assert_eq!(recovered.sessions.len(), 1);
    assert_eq!(recovered.sessions[0].status, "paused");
    assert!(recovered.sessions[0].checkpoint.is_some());

    let recovered_receipt = unwrap_ok(
        exchange::<Outcome>(
            &admin,
            &addr,
            json!({"op": "outcome", "project_id": "local", "request_id": "demo-pause-1"}),
        )
        .await?,
    )?;
    assert_eq!(recovered_receipt.state, OutcomeState::Applied);

    assert!(matches!(
        exchange::<Value>(
            &viewer,
            &addr,
            json!({"op": "outcome", "project_id": "local", "request_id": "demo-pause-1"})
        )
        .await?,
        Response::Error {
            code: ErrorCode::Forbidden,
            ..
        }
    ));

    // Revoke viewer and resume session from durable checkpoint.
    unwrap_ok(
        exchange::<monst_net::remote::Device>(
            &admin,
            &addr,
            json!({"op": "revoke_device", "device_id": viewer_pair.device.id}),
        )
        .await?,
    )?;
    assert!(matches!(
        exchange::<Value>(
            &viewer,
            &addr,
            json!({"op": "snapshot", "project_id": "local"})
        )
        .await?,
        Response::Error {
            code: ErrorCode::Revoked,
            ..
        }
    ));

    let resume_outcome = unwrap_ok(
        exchange::<Outcome>(
            &admin,
            &addr,
            json!({
                "op": "intent",
                "project_id": "local",
                "request_id": "demo-resume-1",
                "action": "resume",
                "target": {"kind": "session", "id": run_id}
            }),
        )
        .await?,
    )?;
    assert_eq!(resume_outcome.state, OutcomeState::Applied);
    wait_for_session_status(&admin, &addr, "merge_queued").await?;

    admin.close().await;
    viewer.close().await;
    remote_restarted.terminate()?;
    monstd_restarted.terminate()?;
    Ok(())
}
