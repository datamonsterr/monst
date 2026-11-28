use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
    fs,
    future::Future,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    pin::Pin,
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use monst_harness::{Harness, HarnessError, WorkerEvent, WorkerLaunch, WorkerOutcome};
use monst_orchestrator::{
    AccountConfig, AccountPolicy, ApprovedTask, Configuration, IntegrationCheck, LocalApproval,
    Orchestrator, ProjectConfig,
};
use monst_proto::sessions::{
    AccountAlias, Blocker, Claim, CommandRequest, CommitId, ProjectKey, RankedContext, RequestKey,
    RunKey, SessionCommand, SessionDecision, SessionEventKind, SessionRun, SessionSnapshot,
    SessionState, TaskContext, TaskKey, Usage,
};
use monst_proto::spec::{SpecHandle, SpecId};
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn Error>>;

const SPEC_DOC: &str = r#"---
id: "01M8HJAB27MRKA3P2GJX9A6245"
handle: E5.TS1
kind: tech
parent_id: "01M8HJAB27RHVGJ3G9YAXZ3VTT"
status: draft
---

# E5.TS1 Worktree scheduling

## E5.TS1.T1 Schedule approved work

**ID** `01M8HJAB278ACJV6XMX2ZMZZXC`

### E5.TS1.T1.AC1 Respect dependencies and conflicts

**ID** `01M8HJAB279H8706CGVS0QMHCK`

Schedule tasks cleanly.

## E5.TS1.T2 Queue completed work

**ID** `01M8HJAB27W7EJZSHEGWP4F2KH`

### E5.TS1.T2.AC1 Revalidate at integration time

**ID** `01M8HJAB27Y47QHX8Q6RMF9DCK`

Revalidate before merge.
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

fn seed_repo(root: &Path) -> Result<(PathBuf, CommitId), Box<dyn Error>> {
    let repo = root.join("repo");
    fs::create_dir_all(repo.join("specs/E5-monstrator"))?;
    fs::create_dir_all(repo.join("docs/adr"))?;
    git(&repo, &["init", "-q", "-b", "main"])?;
    git(&repo, &["config", "user.name", "Monst Test"])?;
    git(&repo, &["config", "user.email", "test@localhost"])?;
    fs::write(
        repo.join("specs/E5-monstrator/TS1-monstrator-scheduling.md"),
        SPEC_DOC,
    )?;
    fs::write(repo.join("docs/adr/001.md"), "# ADR 001\n")?;
    git(&repo, &["add", "."])?;
    git(&repo, &["commit", "-qm", "seed"])?;
    let rev: CommitId = git(&repo, &["rev-parse", "HEAD"])?.parse()?;
    Ok((repo, rev))
}

fn task_t1(
    rev: &CommitId,
    key: &str,
    traced: &[&str],
    deps: &[&str],
) -> Result<ApprovedTask, Box<dyn Error>> {
    let spec_id: SpecId = "01M8HJAB278ACJV6XMX2ZMZZXC".parse()?;
    let crit: SpecId = "01M8HJAB279H8706CGVS0QMHCK".parse()?;
    let handle: SpecHandle = "E5.TS1.T1".parse()?;
    Ok(ApprovedTask {
        context: TaskContext {
            task: key.parse()?,
            spec_id: spec_id.clone(),
            spec_path: PathBuf::from("specs/E5-monstrator/TS1-monstrator-scheduling.md"),
            handle,
            title: format!("Title {key}"),
            revision: rev.clone(),
            instruction: format!("Execute {key}"),
            criteria: vec![crit],
            ranked_context: vec![RankedContext {
                spec_id,
                source: "specs/E5-monstrator/TS1-monstrator-scheduling.md".to_owned(),
                text: "Ranked context snippet".to_owned(),
            }],
            adrs: vec![PathBuf::from("docs/adr/001.md")],
            traced_files: traced.iter().map(PathBuf::from).collect(),
            dependencies: deps
                .iter()
                .map(|dep| dep.parse())
                .collect::<Result<Vec<_>, _>>()?,
        },
        approval: LocalApproval {
            approved_by: "reviewer".to_owned(),
            approved_at_ms: 1_700_000_000_000,
        },
        tools: vec!["Read".to_owned(), "Edit(src/**)".to_owned()],
        checks: Vec::new(),
    })
}

fn task_t2(
    rev: &CommitId,
    key: &str,
    traced: &[&str],
    deps: &[&str],
) -> Result<ApprovedTask, Box<dyn Error>> {
    let spec_id: SpecId = "01M8HJAB27W7EJZSHEGWP4F2KH".parse()?;
    let crit: SpecId = "01M8HJAB27Y47QHX8Q6RMF9DCK".parse()?;
    let handle: SpecHandle = "E5.TS1.T2".parse()?;
    Ok(ApprovedTask {
        context: TaskContext {
            task: key.parse()?,
            spec_id: spec_id.clone(),
            spec_path: PathBuf::from("specs/E5-monstrator/TS1-monstrator-scheduling.md"),
            handle,
            title: format!("Title {key}"),
            revision: rev.clone(),
            instruction: format!("Execute {key}"),
            criteria: vec![crit],
            ranked_context: Vec::new(),
            adrs: vec![PathBuf::from("docs/adr/001.md")],
            traced_files: traced.iter().map(PathBuf::from).collect(),
            dependencies: deps
                .iter()
                .map(|dep| dep.parse())
                .collect::<Result<Vec<_>, _>>()?,
        },
        approval: LocalApproval {
            approved_by: "reviewer".to_owned(),
            approved_at_ms: 1_700_000_000_000,
        },
        tools: vec!["Read".to_owned()],
        checks: Vec::new(),
    })
}

fn account(
    root: &Path,
    alias: &str,
    priority: i32,
    capacity: usize,
) -> Result<AccountConfig, Box<dyn Error>> {
    let dir = root.join(alias);
    fs::create_dir_all(&dir)?;
    let mut projects = BTreeSet::new();
    projects.insert("local".parse()?);
    Ok(AccountConfig {
        alias: alias.parse()?,
        directory: dir,
        model: "claude-sonnet-4-6".to_owned(),
        projects,
        available: true,
        capacity,
        priority,
        headroom_percent: Some(80),
    })
}

type ScriptAction = Box<
    dyn FnOnce(
            WorkerLaunch,
            mpsc::Sender<WorkerEvent>,
            CancellationToken,
        ) -> Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send>>
        + Send,
>;

#[derive(Default)]
struct FakeHarness {
    actions: Mutex<VecDeque<ScriptAction>>,
    launches: Mutex<Vec<(String, PathBuf, String)>>,
}

impl FakeHarness {
    fn push(
        &self,
        action: impl FnOnce(
            WorkerLaunch,
            mpsc::Sender<WorkerEvent>,
            CancellationToken,
        )
            -> Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send>>
        + Send
        + 'static,
    ) {
        if let Ok(mut guard) = self.actions.lock() {
            guard.push_back(Box::new(action));
        }
    }

    fn recorded_launches(&self) -> Vec<(String, PathBuf, String)> {
        self.launches.lock().map_or_default(|guard| guard.clone())
    }
}

impl Harness for FakeHarness {
    fn execute(
        &self,
        launch: WorkerLaunch,
        events: mpsc::Sender<WorkerEvent>,
        stop: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send + '_>> {
        let account_name = launch
            .account_directory
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        if let Ok(mut guard) = self.launches.lock() {
            guard.push((account_name, launch.worktree.clone(), launch.prompt.clone()));
        }
        let next = self
            .actions
            .lock()
            .ok()
            .and_then(|mut guard| guard.pop_front());
        match next {
            Some(action) => action(launch, events, stop),
            None => Box::pin(async move {
                let _ = events.send(WorkerEvent::Ready).await;
                Ok(WorkerOutcome::Complete)
            }),
        }
    }
}

async fn wait_for(
    orch: &Orchestrator,
    project: &ProjectKey,
    mut pred: impl FnMut(&SessionSnapshot) -> bool,
) -> Result<SessionSnapshot, Box<dyn Error>> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let snap = orch.snapshot(project.clone()).await?;
        if pred(&snap) {
            return Ok(snap);
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for snapshot condition; runs: {:?}",
                snap.runs
                    .iter()
                    .map(|r| (&r.task, r.state, &r.blocker))
                    .collect::<Vec<_>>()
            )
            .into());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

fn find_run<'a>(snap: &'a SessionSnapshot, task: &str) -> Result<&'a SessionRun, Box<dyn Error>> {
    snap.runs
        .iter()
        .find(|run| run.task.as_str() == task)
        .ok_or_else(|| format!("missing run for {task}").into())
}

fn cmd(id: &str, command: SessionCommand) -> Result<CommandRequest, Box<dyn Error>> {
    Ok(CommandRequest {
        request_id: id.parse()?,
        command,
    })
}

#[tokio::test]
async fn approval_validates_immutable_git_revision_and_ignores_dirty_checkout() -> TestResult {
    let temp = tempfile::tempdir()?;
    let (repo, rev) = seed_repo(temp.path())?;
    // Corrupt working tree without committing: approval validation MUST inspect Git revision, not dirty checkout.
    fs::write(
        repo.join("specs/E5-monstrator/TS1-monstrator-scheduling.md"),
        "corrupted dirty checkout",
    )?;

    let valid_task = task_t1(&rev, "t1", &["src/a.rs"], &[])?;
    let config = Configuration {
        state_directory: temp.path().join("state-ok"),
        worktree_directory: temp.path().join("wt-ok"),
        projects: vec![ProjectConfig {
            project: "local".parse()?,
            repository: repo.clone(),
            target: "main".to_owned(),
            tasks: vec![valid_task.clone()],
        }],
        accounts: vec![account(temp.path(), "cedar", 1, 2)?],
        parallelism: 2,
    };
    let (orch, task) = Orchestrator::open(config, Arc::new(FakeHarness::default())).await?;
    orch.shutdown().await;
    task.await?;

    // Mismatched handle for the same spec_id must be rejected.
    let mut bad_handle = valid_task.clone();
    bad_handle.context.handle = "E5.TS1.T2".parse()?;
    let bad_config = Configuration {
        state_directory: temp.path().join("state-bad"),
        worktree_directory: temp.path().join("wt-bad"),
        projects: vec![ProjectConfig {
            project: "local".parse()?,
            repository: repo.clone(),
            target: "main".to_owned(),
            tasks: vec![bad_handle],
        }],
        accounts: vec![account(temp.path(), "cedar2", 1, 2)?],
        parallelism: 2,
    };
    let err = match Orchestrator::open(bad_config, Arc::new(FakeHarness::default())).await {
        Ok((o, t)) => {
            o.shutdown().await;
            let _ = t.await;
            return Err("expected mismatched handle to be rejected".into());
        }
        Err(err) => err,
    };
    assert!(err.to_string().contains("does not match"));

    // Criterion belonging to a different task must be rejected.
    let mut bad_crit = valid_task;
    bad_crit.context.criteria = vec!["01M8HJAB27Y47QHX8Q6RMF9DCK".parse()?];
    let bad_crit_config = Configuration {
        state_directory: temp.path().join("state-bad-crit"),
        worktree_directory: temp.path().join("wt-bad-crit"),
        projects: vec![ProjectConfig {
            project: "local".parse()?,
            repository: repo,
            target: "main".to_owned(),
            tasks: vec![bad_crit],
        }],
        accounts: vec![account(temp.path(), "cedar3", 1, 2)?],
        parallelism: 2,
    };
    assert!(
        Orchestrator::open(bad_crit_config, Arc::new(FakeHarness::default()))
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn scheduler_serializes_dependencies_and_traced_file_overlaps_distinctly() -> TestResult {
    let temp = tempfile::tempdir()?;
    let (repo, rev) = seed_repo(temp.path())?;
    let project: ProjectKey = "local".parse()?;

    let t_alpha = task_t1(&rev, "alpha", &["src/shared.rs"], &[])?;
    let t_beta = task_t2(&rev, "beta", &["src/other.rs"], &[])?;
    let t_conflict = task_t1(&rev, "conflict", &["src/shared.rs"], &[])?;
    let t_dep = task_t2(&rev, "dependent", &["src/dep.rs"], &["alpha"])?;

    let gate = Arc::new(Notify::new());
    let harness = Arc::new(FakeHarness::default());
    for (filename, content, wait_gate) in [
        ("src/shared.rs", "alpha\n", true),
        ("src/other.rs", "beta\n", true),
        ("src/shared.rs", "conflict\n", false),
        ("src/dep.rs", "dep\n", false),
    ] {
        let gate = Arc::clone(&gate);
        harness.push(move |launch, events, _stop| {
            Box::pin(async move {
                let _ = events.send(WorkerEvent::Ready).await;
                let file = launch.worktree.join(filename);
                if let Some(parent) = file.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&file, content);
                if wait_gate {
                    gate.notified().await;
                }
                Ok(WorkerOutcome::Complete)
            })
        });
    }

    let config = Configuration {
        state_directory: temp.path().join("state"),
        worktree_directory: temp.path().join("worktrees"),
        projects: vec![ProjectConfig {
            project: project.clone(),
            repository: repo,
            target: "main".to_owned(),
            tasks: vec![t_alpha, t_beta, t_conflict, t_dep],
        }],
        accounts: vec![account(temp.path(), "cedar", 1, 4)?],
        parallelism: 4,
    };
    let (orch, actor) = Orchestrator::open(config, harness.clone()).await?;

    for task in ["alpha", "beta", "conflict", "dependent"] {
        orch.command(
            project.clone(),
            cmd(
                &format!("start-{task}"),
                SessionCommand::Start {
                    task: task.parse()?,
                },
            )?,
        )
        .await?;
    }

    let snap = wait_for(&orch, &project, |s| {
        let Ok(a) = find_run(s, "alpha") else {
            return false;
        };
        let Ok(b) = find_run(s, "beta") else {
            return false;
        };
        let Ok(c) = find_run(s, "conflict") else {
            return false;
        };
        let Ok(d) = find_run(s, "dependent") else {
            return false;
        };
        a.state == SessionState::Running
            && b.state == SessionState::Running
            && matches!(c.blocker, Some(Blocker::TracedFiles { .. }))
            && matches!(d.blocker, Some(Blocker::Dependencies { .. }))
    })
    .await?;

    let alpha_run = find_run(&snap, "alpha")?.run.clone();
    let beta_run = find_run(&snap, "beta")?.run.clone();
    assert_ne!(alpha_run, beta_run);
    assert!(matches!(
        find_run(&snap, "conflict")?.blocker,
        Some(Blocker::TracedFiles { ref files, .. }) if files == &vec![PathBuf::from("src/shared.rs")]
    ));
    assert!(matches!(
        find_run(&snap, "dependent")?.blocker,
        Some(Blocker::Dependencies { ref tasks }) if tasks == &vec!["alpha".parse::<TaskKey>()?]
    ));
    assert_eq!(harness.recorded_launches().len(), 2);

    // Let alpha and beta finish.
    gate.notify_waiters();
    wait_for(&orch, &project, |s| {
        find_run(s, "alpha").is_ok_and(|r| r.state == SessionState::MergeQueued)
            && find_run(s, "beta").is_ok_and(|r| r.state == SessionState::MergeQueued)
    })
    .await?;

    // Integrate alpha -> unblocks conflict AND dependent!
    orch.command(
        project.clone(),
        cmd("int-alpha", SessionCommand::Integrate { run: alpha_run })?,
    )
    .await?;

    wait_for(&orch, &project, |s| {
        find_run(s, "alpha").is_ok_and(|r| r.state == SessionState::Integrated)
            && find_run(s, "conflict").is_ok_and(|r| r.state == SessionState::MergeQueued)
            && find_run(s, "dependent").is_ok_and(|r| r.state == SessionState::MergeQueued)
    })
    .await?;

    orch.shutdown().await;
    actor.await?;
    Ok(())
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn rate_limit_failover_resumes_from_checkpoint_and_loads_decisions() -> TestResult {
    let temp = tempfile::tempdir()?;
    let (repo, rev) = seed_repo(temp.path())?;
    let project: ProjectKey = "local".parse()?;
    let task = task_t1(&rev, "failover-task", &["src/f.rs"], &[])?;
    let crit: SpecId = "01M8HJAB279H8706CGVS0QMHCK".parse()?;

    let harness = Arc::new(FakeHarness::default());
    // Attempt 1 on cedar: writes file, emits invalid checkpoint (rejected), valid checkpoint, decision, then hits rate limit.
    let crit_clone = crit.clone();
    harness.push(move |launch, events, _stop| {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            let file = launch.worktree.join("src/f.rs");
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&file, "checkpoint-data\n");
            // Invalid checkpoint (empty step) should be rejected cleanly.
            let _ = events
                .send(WorkerEvent::Checkpoint {
                    step: "   ".to_owned(),
                    criteria: vec![],
                    claim: Claim::Complete,
                })
                .await;
            // Valid checkpoint should create durable commit.
            let _ = events
                .send(WorkerEvent::Checkpoint {
                    step: "Saved checkpoint".to_owned(),
                    criteria: vec![crit_clone],
                    claim: Claim::Complete,
                })
                .await;
            let _ = events
                .send(WorkerEvent::Decision(SessionDecision {
                    scope: "Scheduler".to_owned(),
                    summary: "Use durable snapshot commit for failover".to_owned(),
                    adr: Some(PathBuf::from("docs/adr/001.md")),
                }))
                .await;
            let _ = events
                .send(WorkerEvent::Usage(Usage {
                    input_tokens: 100,
                    output_tokens: 50,
                    cost_microusd: 500,
                }))
                .await;
            Ok(WorkerOutcome::RateLimited {
                reason: "quota exceeded".to_owned(),
                until_ms: None,
            })
        })
    });
    // Attempt 2 on maple: verifies worktree has checkpoint-data and prompt includes prior decision!
    harness.push(move |launch, events, _stop| {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            let existing = fs::read_to_string(launch.worktree.join("src/f.rs")).unwrap_or_default();
            if !existing.contains("checkpoint-data")
                || !launch
                    .prompt
                    .contains("Use durable snapshot commit for failover")
            {
                return Ok(WorkerOutcome::Failed(
                    "missing checkpoint or prior decision on failover".to_owned(),
                ));
            }
            let _ = events
                .send(WorkerEvent::Usage(Usage {
                    input_tokens: 40,
                    output_tokens: 20,
                    cost_microusd: 200,
                }))
                .await;
            Ok(WorkerOutcome::Complete)
        })
    });

    let config = Configuration {
        state_directory: temp.path().join("state"),
        worktree_directory: temp.path().join("worktrees"),
        projects: vec![ProjectConfig {
            project: project.clone(),
            repository: repo,
            target: "main".to_owned(),
            tasks: vec![task],
        }],
        accounts: vec![
            account(temp.path(), "cedar", 10, 1)?,
            account(temp.path(), "maple", 5, 1)?,
        ],
        parallelism: 2,
    };
    let (orch, actor) = Orchestrator::open(config, harness.clone()).await?;
    let receipt = orch
        .command(
            project.clone(),
            cmd(
                "start-fo",
                SessionCommand::Start {
                    task: "failover-task".parse()?,
                },
            )?,
        )
        .await?;

    let snap = wait_for(&orch, &project, |s| {
        find_run(s, "failover-task").is_ok_and(|r| r.state == SessionState::MergeQueued)
    })
    .await?;
    let run = find_run(&snap, "failover-task")?;
    assert_eq!(
        run.route.as_ref().map(|r| r.account.as_str()),
        Some("maple")
    );
    assert_eq!(run.checkpoints.len(), 1);
    assert_eq!(run.verified_criteria, None);
    assert_eq!(run.usage.cost_microusd, 700);

    let history = orch
        .history(project.clone(), receipt.run, None, 100)
        .await?;
    assert!(
        history
            .iter()
            .any(|ev| matches!(&ev.kind, SessionEventKind::CheckpointRejected { .. }))
    );
    assert!(history.iter().any(|ev| matches!(
        &ev.kind,
        SessionEventKind::Routed { previous: Some(prev), route, snapshot: Some(_) }
        if prev.account.as_str() == "cedar" && route.account.as_str() == "maple"
    )));
    assert!(history.iter().any(|ev| matches!(
        &ev.kind,
        SessionEventKind::Decision { decision } if decision.scope == "Scheduler"
    )));

    // Account views must expose aliases & rate limits without paths.
    let cedar_view = snap
        .accounts
        .iter()
        .find(|a| a.account.as_str() == "cedar")
        .ok_or("missing cedar account view")?;
    assert!(cedar_view.limited_until_ms.is_some());

    // Account policy update removes maple from project eligibility.
    let maple_alias: AccountAlias = "maple".parse()?;
    orch.account_policy(
        maple_alias,
        AccountPolicy {
            available: false,
            projects: BTreeSet::new(),
        },
    )
    .await?;
    let after_policy = orch.snapshot(project).await?;
    assert!(
        !after_policy
            .accounts
            .iter()
            .any(|a| a.account.as_str() == "maple")
    );

    orch.shutdown().await;
    actor.await?;
    Ok(())
}

#[tokio::test]
async fn rate_limit_before_checkpoint_requires_recovery_and_preserves_worktree() -> TestResult {
    let temp = tempfile::tempdir()?;
    let (repo, rev) = seed_repo(temp.path())?;
    let project: ProjectKey = "local".parse()?;
    let task = task_t1(&rev, "no-cp", &["src/x.rs"], &[])?;

    let harness = Arc::new(FakeHarness::default());
    harness.push(|_launch, events, _stop| {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            Ok(WorkerOutcome::RateLimited {
                reason: "rate limit hit early".to_owned(),
                until_ms: None,
            })
        })
    });

    let config = Configuration {
        state_directory: temp.path().join("state"),
        worktree_directory: temp.path().join("worktrees"),
        projects: vec![ProjectConfig {
            project: project.clone(),
            repository: repo,
            target: "main".to_owned(),
            tasks: vec![task],
        }],
        accounts: vec![
            account(temp.path(), "cedar", 10, 1)?,
            account(temp.path(), "maple", 5, 1)?,
        ],
        parallelism: 2,
    };
    let (orch, actor) = Orchestrator::open(config, harness).await?;
    orch.command(
        project.clone(),
        cmd(
            "s1",
            SessionCommand::Start {
                task: "no-cp".parse()?,
            },
        )?,
    )
    .await?;

    let snap = wait_for(&orch, &project, |s| {
        find_run(s, "no-cp").is_ok_and(|r| r.state == SessionState::RecoveryRequired)
    })
    .await?;
    let run = find_run(&snap, "no-cp")?;
    assert!(matches!(run.blocker, Some(Blocker::Recovery { .. })));

    orch.shutdown().await;
    actor.await?;
    Ok(())
}

#[tokio::test]
async fn merge_queue_parks_on_failed_check_and_fast_forwards_when_passing() -> TestResult {
    let temp = tempfile::tempdir()?;
    let (repo, rev) = seed_repo(temp.path())?;
    let project: ProjectKey = "local".parse()?;

    let marker = temp.path().join("allow-check");
    let check_script = temp.path().join("check.py");
    fs::write(
        &check_script,
        format!(
            "#!/usr/bin/env python3\nimport os, sys\nsys.exit(0 if os.path.exists({marker:?}) else 1)\n",
        ),
    )?;
    let mut perms = fs::metadata(&check_script)?.permissions();
    perms.set_mode(0o700);
    fs::set_permissions(&check_script, perms)?;

    let mut task = task_t1(&rev, "checked", &["src/ok.rs"], &[])?;
    task.checks.push(IntegrationCheck {
        label: "gate-check".to_owned(),
        executable: check_script,
        args: vec![],
    });

    let harness = Arc::new(FakeHarness::default());
    harness.push(|launch, events, _stop| {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            let file = launch.worktree.join("src/ok.rs");
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&file, "hello integration\n");
            Ok(WorkerOutcome::Complete)
        })
    });

    let config = Configuration {
        state_directory: temp.path().join("state"),
        worktree_directory: temp.path().join("worktrees"),
        projects: vec![ProjectConfig {
            project: project.clone(),
            repository: repo.clone(),
            target: "main".to_owned(),
            tasks: vec![task],
        }],
        accounts: vec![account(temp.path(), "cedar", 1, 1)?],
        parallelism: 1,
    };
    let (orch, actor) = Orchestrator::open(config, harness).await?;
    let receipt = orch
        .command(
            project.clone(),
            cmd(
                "s-chk",
                SessionCommand::Start {
                    task: "checked".parse()?,
                },
            )?,
        )
        .await?;

    wait_for(&orch, &project, |s| {
        find_run(s, "checked").is_ok_and(|r| r.state == SessionState::MergeQueued)
    })
    .await?;

    orch.command(
        project.clone(),
        cmd(
            "int-fail",
            SessionCommand::Integrate {
                run: receipt.run.clone(),
            },
        )?,
    )
    .await?;
    let parked = wait_for(&orch, &project, |s| {
        find_run(s, "checked").is_ok_and(|r| r.state == SessionState::Parked)
    })
    .await?;
    assert!(matches!(
        find_run(&parked, "checked")?.blocker,
        Some(Blocker::Integration { ref reason }) if reason.contains("gate-check")
    ));

    // Allow check to pass and retry integration.
    fs::write(&marker, "ok")?;
    orch.command(
        project.clone(),
        cmd("int-pass", SessionCommand::Integrate { run: receipt.run })?,
    )
    .await?;
    wait_for(&orch, &project, |s| {
        find_run(s, "checked").is_ok_and(|r| r.state == SessionState::Integrated)
    })
    .await?;
    assert_eq!(
        fs::read_to_string(repo.join("src/ok.rs"))?,
        "hello integration\n"
    );

    orch.shutdown().await;
    actor.await?;
    Ok(())
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn pause_resume_cancel_and_idempotency_reconciliation() -> TestResult {
    let temp = tempfile::tempdir()?;
    let (repo, rev) = seed_repo(temp.path())?;
    let project: ProjectKey = "local".parse()?;
    let task = task_t1(&rev, "ctrl", &["src/c.rs"], &[])?;

    let started = Arc::new(Notify::new());
    let release_pause = Arc::new(Notify::new());
    let harness = Arc::new(FakeHarness::default());
    // Attempt 1: emits a durable checkpoint, waits for pause cancellation, then yields Stopped only after release_pause.
    let s1 = Arc::clone(&started);
    let r1 = Arc::clone(&release_pause);
    harness.push(move |launch, events, stop| {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            let file = launch.worktree.join("src/c.rs");
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&file, "paused-checkpoint\n");
            let _ = events
                .send(WorkerEvent::Checkpoint {
                    step: "Before pause".to_owned(),
                    criteria: vec![],
                    claim: Claim::InProgress,
                })
                .await;
            s1.notify_one();
            stop.cancelled().await;
            r1.notified().await;
            Ok(WorkerOutcome::Stopped)
        })
    });
    // Attempt 2 after resume: verifies checkpoint file persisted and finishes cleanly.
    harness.push(|launch, events, _stop| {
        Box::pin(async move {
            let _ = events.send(WorkerEvent::Ready).await;
            let saved = fs::read_to_string(launch.worktree.join("src/c.rs")).unwrap_or_default();
            if !saved.contains("paused-checkpoint") {
                return Ok(WorkerOutcome::Failed(
                    "missing checkpoint after resume".to_owned(),
                ));
            }
            Ok(WorkerOutcome::Complete)
        })
    });

    let config = Configuration {
        state_directory: temp.path().join("state"),
        worktree_directory: temp.path().join("worktrees"),
        projects: vec![ProjectConfig {
            project: project.clone(),
            repository: repo,
            target: "main".to_owned(),
            tasks: vec![task],
        }],
        accounts: vec![account(temp.path(), "cedar", 1, 1)?],
        parallelism: 1,
    };
    let (orch, actor) = Orchestrator::open(config, harness).await?;
    let req_key: RequestKey = "req-start-1".parse()?;
    let start_cmd = SessionCommand::Start {
        task: "ctrl".parse()?,
    };
    let r_first = orch
        .command(
            project.clone(),
            CommandRequest {
                request_id: req_key.clone(),
                command: start_cmd.clone(),
            },
        )
        .await?;
    // Identical retry returns same receipt without error.
    let r_retry = orch
        .command(
            project.clone(),
            CommandRequest {
                request_id: req_key.clone(),
                command: start_cmd,
            },
        )
        .await?;
    assert_eq!(r_first.run, r_retry.run);
    let looked_up = orch.receipt(project.clone(), req_key.clone()).await?;
    assert_eq!(looked_up.run, r_first.run);
    // Reusing request_id with a different command must conflict.
    let conflict = orch
        .command(
            project.clone(),
            CommandRequest {
                request_id: req_key,
                command: SessionCommand::Pause {
                    run: r_first.run.clone(),
                },
            },
        )
        .await;
    assert!(conflict.is_err());

    started.notified().await;
    wait_for(&orch, &project, |s| {
        find_run(s, "ctrl")
            .is_ok_and(|r| r.state == SessionState::Running && !r.checkpoints.is_empty())
    })
    .await?;

    // Pause transitions to PausePending while worker is stopping.
    let pause_receipt = orch
        .command(
            project.clone(),
            cmd(
                "req-pause",
                SessionCommand::Pause {
                    run: r_first.run.clone(),
                },
            )?,
        )
        .await?;
    assert_eq!(pause_receipt.state, SessionState::PausePending);

    release_pause.notify_one();
    wait_for(&orch, &project, |s| {
        find_run(s, "ctrl").is_ok_and(|r| r.state == SessionState::Paused)
    })
    .await?;

    // Resume runs attempt 2 -> MergeQueued -> Cancel rejected? Actually MergeQueued CAN be cancelled.
    orch.command(
        project.clone(),
        cmd(
            "req-resume",
            SessionCommand::Resume {
                run: r_first.run.clone(),
            },
        )?,
    )
    .await?;
    wait_for(&orch, &project, |s| {
        find_run(s, "ctrl").is_ok_and(|r| r.state == SessionState::MergeQueued)
    })
    .await?;

    orch.command(
        project.clone(),
        cmd("req-cancel", SessionCommand::Cancel { run: r_first.run })?,
    )
    .await?;
    wait_for(&orch, &project, |s| {
        find_run(s, "ctrl").is_ok_and(|r| r.state == SessionState::Cancelled)
    })
    .await?;

    orch.shutdown().await;
    actor.await?;
    Ok(())
}

#[allow(dead_code)]
fn _assert_types(_: BTreeMap<RunKey, SessionRun>) {}
