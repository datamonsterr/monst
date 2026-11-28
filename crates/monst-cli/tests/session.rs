use std::{
    collections::BTreeMap,
    error::Error,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::{SocketAddr, TcpListener, TcpStream},
    process::{Command, Output},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use monst_proto::sessions::{
    AccountAlias, AccountView, CommandReceipt, CommandRequest, CommitId, ProjectKey, Provenance,
    RequestKey, Route, RunKey, SessionCommand, SessionEvent, SessionEventKind, SessionFrame,
    SessionSnapshot, SessionState, TaskKey, Usage,
};
use monst_proto::spec::SpecId;
use serde_json::json;
use tokio_tungstenite::tungstenite::{Message, accept};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const TEST_SPEC_ID: &str = "01M8HJAB277M02RCZ7CGRZQSXE";
const TEST_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[derive(Default)]
struct ServerState {
    sequence: u64,
    receipts: BTreeMap<String, (CommandRequest, CommandReceipt)>,
    commands_seen: Vec<CommandRequest>,
}

struct MockServer {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    state: Arc<Mutex<ServerState>>,
}

impl MockServer {
    fn start(frames: Vec<Message>) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let state = Arc::new(Mutex::new(ServerState::default()));
        let state_thread = Arc::clone(&state);

        let handle = thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = Arc::clone(&state_thread);
                        let frames = frames.clone();
                        thread::spawn(move || {
                            let _ = handle_connection(stream, &state, frames);
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            addr,
            stop,
            handle: Some(handle),
            state,
        })
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn sample_snapshot(sequence: u64) -> TestResult<SessionSnapshot> {
    let project: ProjectKey = "local".parse()?;
    let account: AccountAlias = "local-cedar".parse()?;
    Ok(SessionSnapshot {
        project,
        sequence,
        timestamp_ms: 1_700_000_000_000,
        tasks: Vec::new(),
        runs: Vec::new(),
        accounts: vec![AccountView {
            account,
            available: true,
            limited_until_ms: None,
            active: 0,
            usage: Usage::default(),
        }],
    })
}

fn sample_event(sequence: u64) -> TestResult<SessionEvent> {
    let project: ProjectKey = "local".parse()?;
    let run: RunKey = "run-1".parse()?;
    let task: TaskKey = "session-control".parse()?;
    let spec_id: SpecId = TEST_SPEC_ID.parse()?;
    let account: AccountAlias = "local-cedar".parse()?;
    let commit: CommitId = TEST_COMMIT.parse()?;
    Ok(SessionEvent {
        project,
        run,
        task,
        spec_id,
        sequence,
        timestamp_ms: 1_700_000_000_123,
        provenance: Provenance::Scheduler,
        kind: SessionEventKind::Routed {
            previous: None,
            route: Route {
                account,
                model: "fixture-sonnet".to_owned(),
            },
            snapshot: Some(commit),
        },
    })
}

fn handle_connection(
    stream: TcpStream,
    state: &Arc<Mutex<ServerState>>,
    frames: Vec<Message>,
) -> TestResult {
    stream.set_nonblocking(false)?;
    let mut peek = [0u8; 256];
    let peeked = stream.peek(&mut peek)?;
    let first_line = String::from_utf8_lossy(&peek[..peeked]);
    if first_line.starts_with("GET /api/projects/local/sessions/events ") {
        let mut ws = accept(stream)?;
        for frame in frames {
            ws.send(frame)?;
        }
        return Ok(());
    }

    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();

    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if line == "\r\n" || line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            content_length = value.trim().parse()?;
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }

    let (status, payload) = dispatch(method, path, &body, state)?;
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    );
    let mut writer = stream;
    writer.write_all(response.as_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

fn dispatch(
    method: &str,
    path: &str,
    body: &[u8],
    state: &Arc<Mutex<ServerState>>,
) -> TestResult<(&'static str, Vec<u8>)> {
    if method == "GET" && path == "/api/projects/local/sessions" {
        let seq = state.lock().map_err(|_| "poisoned")?.sequence;
        return Ok(("200 OK", serde_json::to_vec(&sample_snapshot(seq)?)?));
    }

    if method == "POST" && path == "/api/projects/local/sessions/commands" {
        let request: CommandRequest = serde_json::from_slice(body)?;
        let mut guard = state.lock().map_err(|_| "poisoned")?;
        if let Some((prior_req, prior_receipt)) = guard.receipts.get(request.request_id.as_str()) {
            if prior_req == &request {
                return Ok(("200 OK", serde_json::to_vec(prior_receipt)?));
            }
            return Ok((
                "409 Conflict",
                serde_json::to_vec(&json!({
                    "code": "conflict",
                    "message": "request_id reused for a different command"
                }))?,
            ));
        }

        guard.sequence += 1;
        let (run, session_state) = match &request.command {
            SessionCommand::Start { .. } => ("run-1".parse()?, SessionState::Queued),
            SessionCommand::Pause { run } => (run.clone(), SessionState::PausePending),
            SessionCommand::Resume { run } => (run.clone(), SessionState::Queued),
            SessionCommand::Cancel { run } => (run.clone(), SessionState::CancelPending),
            SessionCommand::Integrate { run } => (run.clone(), SessionState::Integrating),
            _ => unreachable!("unexpected command variant"),
        };
        let receipt = CommandReceipt {
            request_id: request.request_id.clone(),
            run,
            state: session_state,
            sequence: guard.sequence,
        };
        guard.receipts.insert(
            request.request_id.to_string(),
            (request.clone(), receipt.clone()),
        );
        guard.commands_seen.push(request);
        return Ok(("200 OK", serde_json::to_vec(&receipt)?));
    }

    if method == "GET"
        && let Some(req_id) = path.strip_prefix("/api/projects/local/sessions/commands/")
    {
        let guard = state.lock().map_err(|_| "poisoned")?;
        if let Some((_, receipt)) = guard.receipts.get(req_id) {
            return Ok(("200 OK", serde_json::to_vec(receipt)?));
        }
        return Ok((
            "404 Not Found",
            serde_json::to_vec(&json!({
                "code": "not_found",
                "message": "session resource not found"
            }))?,
        ));
    }

    Ok((
        "404 Not Found",
        serde_json::to_vec(&json!({
            "code": "not_found",
            "message": "unknown route"
        }))?,
    ))
}

fn run_session(daemon: &str, args: &[&str]) -> TestResult<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_monst"))
        .args(["session", "--daemon", daemon, "--project", "local"])
        .args(args)
        .output()?)
}

fn success_stdout(output: Output) -> TestResult<String> {
    if !output.status.success() {
        return Err(format!(
            "command failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[test]
fn session_rejects_non_loopback_daemon() -> TestResult {
    let output = run_session("192.0.2.1:7824", &["list"])?;
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("loopback"), "{stderr}");
    Ok(())
}

#[test]
fn session_list_commands_and_receipt_round_trip() -> TestResult {
    let server = MockServer::start(Vec::new())?;
    let daemon = server.addr.to_string();

    let snapshot: SessionSnapshot =
        serde_json::from_str(&success_stdout(run_session(&daemon, &["list"])?)?)?;
    assert_eq!(snapshot.project.as_str(), "local");
    assert_eq!(snapshot.accounts.len(), 1);
    assert_eq!(snapshot.sequence, 0);

    let start: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["start", "session-control", "--request-id", "req-start"],
    )?)?)?;
    assert_eq!(start.run.as_str(), "run-1");
    assert_eq!(start.state, SessionState::Queued);
    assert_eq!(start.sequence, 1);

    let retry: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["start", "session-control", "--request-id", "req-start"],
    )?)?)?;
    assert_eq!(retry, start);

    let conflict = run_session(
        &daemon,
        &["start", "other-task", "--request-id", "req-start"],
    )?;
    assert!(!conflict.status.success());
    let conflict_err = String::from_utf8(conflict.stderr)?;
    assert!(conflict_err.contains("409 Conflict"), "{conflict_err}");

    let pause: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["pause", "run-1", "--request-id", "req-pause"],
    )?)?)?;
    assert_eq!(pause.state, SessionState::PausePending);

    let resume: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["resume", "run-1", "--request-id", "req-resume"],
    )?)?)?;
    assert_eq!(resume.state, SessionState::Queued);

    let cancel: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["cancel", "run-1", "--request-id", "req-cancel"],
    )?)?)?;
    assert_eq!(cancel.state, SessionState::CancelPending);

    let integrate: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["integrate", "run-1", "--request-id", "req-integrate"],
    )?)?)?;
    assert_eq!(integrate.state, SessionState::Integrating);

    let receipt: CommandReceipt = serde_json::from_str(&success_stdout(run_session(
        &daemon,
        &["receipt", "req-pause"],
    )?)?)?;
    assert_eq!(receipt, pause);

    let missing = run_session(&daemon, &["receipt", "req-missing"])?;
    assert!(!missing.status.success());
    let missing_err = String::from_utf8(missing.stderr)?;
    assert!(missing_err.contains("404 Not Found"), "{missing_err}");

    let seen = &server.state.lock().map_err(|_| "poisoned")?.commands_seen;
    let req_ids: Vec<&str> = seen.iter().map(|c| c.request_id.as_str()).collect();
    assert_eq!(
        req_ids,
        vec![
            "req-start",
            "req-pause",
            "req-resume",
            "req-cancel",
            "req-integrate"
        ]
    );
    let expected_req: RequestKey = "req-start".parse()?;
    assert_eq!(seen[0].request_id, expected_req);

    Ok(())
}

#[test]
fn session_watch_streams_snapshot_and_events_as_ndjson() -> TestResult {
    let snapshot_frame = SessionFrame::Snapshot {
        snapshot: sample_snapshot(3)?,
    };
    let event_frame = SessionFrame::Event {
        event: sample_event(4)?,
    };
    let frames = vec![
        Message::Text(serde_json::to_string(&snapshot_frame)?.into()),
        Message::Ping(Vec::new().into()),
        Message::Text(serde_json::to_string(&event_frame)?.into()),
        Message::Close(None),
    ];

    let server = MockServer::start(frames)?;
    let daemon = server.addr.to_string();
    let stdout = success_stdout(run_session(&daemon, &["watch"])?)?;
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{stdout}");

    let first: SessionFrame = serde_json::from_str(lines[0])?;
    let second: SessionFrame = serde_json::from_str(lines[1])?;
    assert_eq!(first, snapshot_frame);
    assert_eq!(second, event_frame);
    Ok(())
}
