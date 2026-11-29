use std::{error::Error, path::PathBuf};

use monst_proto::{
    sessions::{
        AccountView, Blocker, Checkpoint, Claim, CommitId, Route, RunKey, SessionDecision,
        SessionEvent, SessionEventKind, SessionRun, SessionSnapshot, SessionState, TaskKey,
        TaskSummary, Usage,
    },
    spec::SpecId,
};
use monst_ui::work::{DecisionEntry, WorkPageData, WorkScreen, WorkView, render};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
#[allow(clippy::too_many_lines)]
fn renders_live_work_graph_list_and_run_detail_with_shell_contract() -> TestResult {
    let rev: CommitId = "0123456789abcdef0123456789abcdef01234567".parse()?;
    let spec_id: SpecId = "01M8HJAB27W7EJZSHEGWP4F2KH".parse()?;
    let crit_id: SpecId = "01M8HJAB27510ES03M2BDWW4KC".parse()?;
    let run_key: RunKey = "01M8HJAB27RUN0000000000001".parse()?;
    let task_key: TaskKey = "session-control".parse()?;

    let sample_event = SessionEvent {
        project: "local".parse()?,
        run: run_key.clone(),
        task: task_key.clone(),
        spec_id: spec_id.clone(),
        sequence: 4,
        timestamp_ms: 1_700_000_000_123,
        provenance: monst_proto::sessions::Provenance::Scheduler,
        kind: SessionEventKind::Output {
            text: "Saved durable snapshot".to_owned(),
        },
    };

    let run = SessionRun {
        run: run_key,
        task: task_key,
        spec_id: spec_id.clone(),
        title: "Session controls".to_owned(),
        revision: rev.clone(),
        state: SessionState::PausePending,
        blocker: None,
        route: Some(Route {
            account: "local-maple".parse()?,
            model: "claude-sonnet-4-6".to_owned(),
        }),
        usage: Usage {
            input_tokens: 500,
            output_tokens: 120,
            cost_microusd: 12_500,
        },
        checkpoints: vec![Checkpoint {
            step: "Persist checkpoint".to_owned(),
            criteria: vec![crit_id.clone()],
            claim: Claim::Complete,
            snapshot: rev.clone(),
            sequence: 3,
        }],
        verified_criteria: None,
        events: vec![sample_event.clone()],
        worktree_commit: Some(rev.clone()),
    };

    let blocked_run = SessionRun {
        run: "01M8HJAB27RUN0000000000002".parse()?,
        task: "queue-revalidation".parse()?,
        spec_id: "01M8HJAB278ACJV6XMX2ZMZZXC".parse()?,
        title: "Queue revalidation".to_owned(),
        revision: rev.clone(),
        state: SessionState::Queued,
        blocker: Some(Blocker::TracedFiles {
            runs: vec![run.run.clone()],
            files: vec![PathBuf::from("src/control.txt")],
        }),
        route: None,
        usage: Usage::default(),
        checkpoints: vec![],
        verified_criteria: None,
        events: vec![],
        worktree_commit: None,
    };

    let snapshot = SessionSnapshot {
        project: "local".parse()?,
        sequence: 5,
        timestamp_ms: 1_700_000_000_000,
        tasks: vec![
            TaskSummary {
                task: "session-control".parse()?,
                spec_id: spec_id.clone(),
                title: "Session controls".to_owned(),
                revision: rev.clone(),
                dependencies: vec![],
                conflicts: vec!["queue-revalidation".parse()?],
            },
            TaskSummary {
                task: "queue-revalidation".parse()?,
                spec_id: "01M8HJAB278ACJV6XMX2ZMZZXC".parse()?,
                title: "Queue revalidation".to_owned(),
                revision: rev.clone(),
                dependencies: vec![],
                conflicts: vec!["session-control".parse()?],
            },
        ],
        runs: vec![run.clone(), blocked_run],
        accounts: vec![AccountView {
            account: "local-maple".parse()?,
            available: true,
            limited_until_ms: None,
            active: 1,
            usage: Usage {
                input_tokens: 500,
                output_tokens: 120,
                cost_microusd: 12_500,
            },
        }],
    };

    let graph_html = render(WorkPageData {
        project_id: "local".to_owned(),
        project_name: "Monst".to_owned(),
        online: true,
        snapshot: snapshot.clone(),
        screen: WorkScreen::Live {
            view: WorkView::Graph,
            focus_task: None,
            inspect_run: Some(run.run.to_string()),
        },
    });
    for expected in [
        "app-shell",
        "app-topbar",
        "project-rail",
        "workspace-main",
        "context-inspector",
        "view-switcher",
        "Pause pending",
        "Verification unavailable",
        "local-maple",
        "$0.0125",
        "/projects/local/specs/01M8HJAB27W7EJZSHEGWP4F2KH",
        "Traced-file conflict",
    ] {
        assert!(graph_html.contains(expected), "missing {expected}");
    }

    let session_html = render(WorkPageData {
        project_id: "local".to_owned(),
        project_name: "Monst".to_owned(),
        online: true,
        snapshot: snapshot.clone(),
        screen: WorkScreen::Live {
            view: WorkView::default(),
            focus_task: None,
            inspect_run: Some(run.run.to_string()),
        },
    });
    for expected in [
        "data-sidebar-toggle=\"true\"",
        "class=\"mobile-nav\"",
        "data-project-menu-open=\"true\"",
        "id=\"project-menu\"",
        "project-session-group",
        "feature-nav-link",
        "work-workbench",
        "data-conversation-scroll=\"true\"",
        "data-work-composer=\"true\"",
        "Approved commands only",
        "/cancel",
        "Saved durable snapshot",
        "data-inspector-toggle=\"true\"",
        "data-inspector-disclosure=\"true\"",
        "Run context",
    ] {
        assert!(session_html.contains(expected), "missing {expected}");
    }

    let offline_html = render(WorkPageData {
        project_id: "local".to_owned(),
        project_name: "Monst".to_owned(),
        online: false,
        snapshot: snapshot.clone(),
        screen: WorkScreen::Live {
            view: WorkView::Session,
            focus_task: None,
            inspect_run: Some(run.run.to_string()),
        },
    });
    for expected in [
        "app-shell",
        "project-rail",
        "Daemon unavailable — frozen at last confirmed state",
        "Daemon offline — commands paused",
        "disabled",
    ] {
        assert!(
            offline_html.contains(expected),
            "missing offline {expected}"
        );
    }

    let detail_html = render(WorkPageData {
        project_id: "local".to_owned(),
        project_name: "Monst".to_owned(),
        online: true,
        snapshot,
        screen: WorkScreen::RunDetail {
            run: Box::new(run.clone()),
            events: vec![sample_event],
            decisions: vec![DecisionEntry {
                sequence: 3,
                timestamp_ms: 1_700_000_000_100,
                task: "session-control".parse()?,
                run_id: run.run.to_string(),
                decision: SessionDecision {
                    scope: "Event ledger".to_owned(),
                    summary: "Publish after fsync".to_owned(),
                    adr: Some(PathBuf::from("docs/adr/001.md")),
                },
            }],
        },
    });
    assert!(detail_html.contains("Decisions ledger"));
    assert!(detail_html.contains("Publish after fsync"));
    assert!(detail_html.contains(&crit_id.to_string()));
    assert!(detail_html.contains("Saved durable snapshot"));
    Ok(())
}
