use std::{
    error::Error,
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    time::Duration,
};

use monst_harness::{Claude, Harness, WorkerEvent, WorkerLaunch, WorkerOutcome};
use monst_proto::{
    sessions::{Claim, Usage},
    spec::SpecId,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn Error>>;

fn write_script(dir: &Path, name: &str, body: &str) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join(name);
    fs::write(&path, format!("#!/usr/bin/env python3\n{body}"))?;
    let mut perms = fs::metadata(&path)?.permissions();
    perms.set_mode(0o700);
    fs::set_permissions(&path, perms)?;
    Ok(path)
}

fn launch(worktree: PathBuf, account_directory: PathBuf) -> WorkerLaunch {
    WorkerLaunch {
        worktree,
        account_directory,
        model: "claude-sonnet-4-6".to_owned(),
        tools: vec!["Read".to_owned(), "Edit(src/**)".to_owned()],
        prompt: "Implement approved task".to_owned(),
    }
}

#[tokio::test]
async fn claude_streams_events_redacts_secrets_and_sums_cache_tokens() -> TestResult {
    let temp = tempfile::tempdir()?;
    let worktree = temp.path().join("worktree");
    let account = temp.path().join("account-cedar");
    fs::create_dir_all(&worktree)?;
    fs::create_dir_all(&account)?;

    let criterion: SpecId = "01M8HJAB27510ES03M2BDWW4KC".parse()?;
    let script = write_script(
        temp.path(),
        "fake-claude.py",
        r#"
import json, os, sys
req = json.loads(sys.stdin.readline())
assert req["message"]["content"][0]["text"] == "Implement approved task"
assert "ANTHROPIC_API_KEY" not in os.environ
acct = os.environ["CLAUDE_CONFIG_DIR"]
print(json.dumps({"type": "system", "subtype": "init", "session_id": "s1"}), flush=True)
print(json.dumps({"type": "assistant", "message": {"content": [{"type": "text", "text":
    f"Using {acct} with Bearer secret-token-123 and sk-ant-abc123\n"
    + "MONST " + json.dumps({"operation": "plan.step", "step": "Update module", "criteria": ["01M8HJAB27510ES03M2BDWW4KC"], "claim": "complete"}) + "\n"
    + "MONST " + json.dumps({"operation": "decision.record", "scope": "API", "summary": "Use typed DTO in " + acct, "adr": "docs/adr/001.md"})
}]}}), flush=True)
print(json.dumps({
    "type": "result",
    "subtype": "success",
    "is_error": False,
    "result": "Done with ghp_secretvalue",
    "usage": {"input_tokens": 100, "cache_creation_input_tokens": 20, "cache_read_input_tokens": 30, "output_tokens": 45},
    "total_cost_usd": 0.015
}), flush=True)
"#,
    )?;

    let adapter = Claude::new(script, Duration::from_secs(10));
    let (tx, mut rx) = mpsc::channel(16);
    let stop = CancellationToken::new();
    let outcome = adapter.execute(launch(worktree, account), tx, stop).await?;
    assert!(matches!(outcome, WorkerOutcome::Complete));

    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    assert!(matches!(events.first(), Some(WorkerEvent::Ready)));
    let output_texts: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            WorkerEvent::Output(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(output_texts.iter().any(|text| {
        text.contains("[account directory]")
            && text.contains("[redacted]")
            && !text.contains("secret-token-123")
            && !text.contains("sk-ant-abc123")
            && !text.contains("ghp_secretvalue")
    }));
    assert!(events.iter().any(|event| matches!(
        event,
        WorkerEvent::Checkpoint { step, criteria, claim }
        if step == "Update module" && criteria == &vec![criterion.clone()] && *claim == Claim::Complete
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        WorkerEvent::Decision(decision)
        if decision.scope == "API" && decision.summary.contains("[account directory]")
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        WorkerEvent::Usage(Usage {
            input_tokens: 150,
            output_tokens: 45,
            cost_microusd: 15_000
        })
    )));
    Ok(())
}

#[tokio::test]
async fn claude_maps_rate_limit_and_quota_errors() -> TestResult {
    let temp = tempfile::tempdir()?;
    let worktree = temp.path().join("worktree");
    let account = temp.path().join("account-maple");
    fs::create_dir_all(&worktree)?;
    fs::create_dir_all(&account)?;

    let rate_script = write_script(
        temp.path(),
        "rate-limit.py",
        r#"
import json, sys
sys.stdin.readline()
print(json.dumps({"type": "system", "subtype": "init"}), flush=True)
print(json.dumps({"type": "rate_limit_event", "rate_limit_info": {"status": "rejected", "resetsAt": 1800000000}}), flush=True)
"#,
    )?;
    let adapter = Claude::new(rate_script, Duration::from_secs(10));
    let (tx, _rx) = mpsc::channel(8);
    let outcome = adapter
        .execute(
            launch(worktree.clone(), account.clone()),
            tx,
            CancellationToken::new(),
        )
        .await?;
    assert!(matches!(
        outcome,
        WorkerOutcome::RateLimited {
            until_ms: Some(1_800_000_000_000),
            ..
        }
    ));

    let error_script = write_script(
        temp.path(),
        "quota-error.py",
        r#"
import json, sys
sys.stdin.readline()
print(json.dumps({"type": "result", "subtype": "error_during_execution", "is_error": True, "errors": ["HTTP 429 Too many requests"]}), flush=True)
"#,
    )?;
    let adapter = Claude::new(error_script, Duration::from_secs(10));
    let (tx, _rx) = mpsc::channel(8);
    let outcome = adapter
        .execute(launch(worktree, account), tx, CancellationToken::new())
        .await?;
    assert!(matches!(
        outcome,
        WorkerOutcome::RateLimited { until_ms: None, .. }
    ));
    Ok(())
}

#[tokio::test]
async fn claude_cancellation_stops_process_group_before_resolving() -> TestResult {
    let temp = tempfile::tempdir()?;
    let worktree = temp.path().join("worktree");
    let account = temp.path().join("account-cedar");
    let pid_file = temp.path().join("worker.pid");
    fs::create_dir_all(&worktree)?;
    fs::create_dir_all(&account)?;

    let script = write_script(
        temp.path(),
        "slow.py",
        &format!(
            r#"
import json, os, sys, time
sys.stdin.readline()
with open({pid_file:?}, "w") as f:
    f.write(str(os.getpid()))
print(json.dumps({{"type": "system", "subtype": "init"}}), flush=True)
time.sleep(30)
"#,
        ),
    )?;

    let adapter = Claude::new(script, Duration::from_secs(30));
    let (tx, mut rx) = mpsc::channel(8);
    let stop = CancellationToken::new();
    let stop_clone = stop.clone();
    let handle = tokio::spawn(async move {
        adapter
            .execute(launch(worktree, account), tx, stop_clone)
            .await
    });

    let first = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await?;
    assert!(matches!(first, Some(WorkerEvent::Ready)));
    let pid: i32 = fs::read_to_string(&pid_file)?.trim().parse()?;

    stop.cancel();
    let outcome = tokio::time::timeout(Duration::from_secs(5), handle).await???;
    assert!(matches!(outcome, WorkerOutcome::Stopped));

    let alive = std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()?
        .success();
    assert!(!alive, "worker process should already be stopped");
    Ok(())
}

#[tokio::test]
async fn claude_rejects_flag_like_model_without_spawning() -> TestResult {
    let temp = tempfile::tempdir()?;
    let marker = temp.path().join("spawned");
    let script = write_script(
        temp.path(),
        "should-not-run.py",
        &format!("open({marker:?}, 'w').write('ran')\n"),
    )?;
    let mut spec = launch(temp.path().to_path_buf(), temp.path().to_path_buf());
    spec.model = "--help".to_owned();
    let adapter = Claude::new(script, Duration::from_secs(5));
    let (tx, _rx) = mpsc::channel(4);
    let result = adapter.execute(spec, tx, CancellationToken::new()).await;
    assert!(result.is_err());
    assert!(!marker.exists());
    Ok(())
}
