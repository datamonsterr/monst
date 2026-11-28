use std::{error::Error, fs, path::Path, process::Command};

use monst_trace::{GitRepository, Source, SpecId, Target, TraceStore, TrailerProblem};
use tempfile::tempdir;

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git").arg("-C").arg(root).args(args).output();
    assert!(output.is_ok(), "{args:?}");
    let Some(output) = output.ok() else {
        return String::new();
    };
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn resolve(value: &str) -> Option<SpecId> {
    match value {
        "E2.TS1.T1" => "01M8HGQKDHV18Z6J0ERZYAVK7J".parse().ok(),
        "E2.TS1.T2" => "01M8HGQKDHRHXB1NXH05G28TP0".parse().ok(),
        "E2.TS1.T3" => "01M8HGQKDHFZD9SK6NADF33ZW8".parse().ok(),
        _ => None,
    }
}

fn initialize(root: &Path) {
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Monst trace test"]);
    git(
        root,
        &["config", "user.email", "trace-test@example.invalid"],
    );
    git(
        root,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "--allow-empty",
            "-qm",
            "Activation boundary",
        ],
    );
}

fn commit(root: &Path, message: &str) -> String {
    git(root, &["add", "--all"]);
    git(
        root,
        &["-c", "core.hooksPath=/dev/null", "commit", "-qm", message],
    );
    git(root, &["rev-parse", "HEAD"])
}

#[test]
fn checks_terminal_trailers_and_every_reachable_commit() -> Result<(), Box<dyn Error>> {
    let temp = tempdir()?;
    let root = temp.path();
    initialize(root);
    let repo = GitRepository::open(root)?;
    let base = git(root, &["rev-parse", "HEAD"]);
    let valid = b"Initial trace\n\nSpec: E2.TS1.T1\nSpec: E2.TS1.T2\n";
    assert_eq!(repo.validate_message(valid, resolve)?.trailers.len(), 2);
    assert_eq!(
        repo.validate_message(
            b"Body only\n\nSpec: E2.TS1.T1\n\nSome other paragraph.\n",
            resolve
        )?
        .problems,
        [TrailerProblem::Missing]
    );
    assert_eq!(
        repo.validate_message(
            b"Invalid\n\nSpec: E2.TS1.T9\nSpec: E2.TS1.T1,E2.TS1.T2\n",
            resolve
        )?
        .problems,
        [
            TrailerProblem::Malformed("E2.TS1.T1,E2.TS1.T2".to_owned()),
            TrailerProblem::Unknown("E2.TS1.T9".to_owned())
        ],
    );
    git(root, &["checkout", "-qb", "side"]);
    fs::write(root.join("side.txt"), "one")?;
    let side = commit(root, "Missing trailer");
    git(root, &["checkout", "-q", "main"]);
    fs::write(root.join("main.txt"), "two")?;
    let delivery = commit(root, std::str::from_utf8(valid)?);
    git(
        root,
        &[
            "-c",
            "core.hooksPath=/dev/null",
            "merge",
            "--no-ff",
            "side",
            "-m",
            "Merge trace changes\n\nSpec: E2.TS1.T1",
        ],
    );
    fs::write(root.join("main.txt"), "three")?;
    let bypass = commit(root, "Bad trailer\n\nSpec: E2.TS1.T9");
    let range = repo.validate_range(&base, resolve)?;
    assert_eq!(range.boundary, base);
    assert_eq!(range.head, bypass);
    let reports = range.commits;
    let failures = reports
        .iter()
        .filter(|commit| !commit.report.problems.is_empty())
        .map(|commit| &commit.id)
        .collect::<Vec<_>>();
    assert_eq!(reports.len(), 4);
    assert!(reports.iter().any(|commit| commit.id == delivery));
    assert_eq!(failures, [&bypass, &side]);
    Ok(())
}

#[tokio::test]
async fn replaces_current_symbols_and_preserves_the_historical_commit_link()
-> Result<(), Box<dyn Error>> {
    let temp = tempdir()?;
    let root = temp.path();
    initialize(root);
    let rust = root.join("trace.rs");
    fs::write(
        &rust,
        r#"//! @spec E2.TS1.T3
/// @spec E2.TS1.T1 @spec E2.TS1.T2
#[allow(dead_code)]
fn tagged() {
    let _example = "@spec E2.TS1.T3";
}

// @spec E2.TS1.T9
struct Unresolved;

fn untagged() {}
"#,
    )?;
    fs::write(root.join("unsupported.txt"), "// @spec E2.TS1.T3")?;
    let revision = commit(
        root,
        "Deliver static trace\n\nSpec: E2.TS1.T1\nSpec: E2.TS1.T9",
    );
    let repo = GitRepository::open(root)?;
    let path = "trace.rs".parse()?;
    let spec = "01M8HGQKDHV18Z6J0ERZYAVK7J".parse()?;
    let second = "01M8HGQKDHRHXB1NXH05G28TP0".parse()?;
    let empty = "01M8HGQKDHFZD9SK6NADF33ZW8".parse()?;
    let database = root.join(".git/trace.sqlite");
    let store = TraceStore::open(&database).await?;
    for _ in 0..2 {
        store.reconcile(repo.clone(), resolve).await?;
    }
    let symbols = store.symbols_in(&path).await?;
    assert_eq!(
        symbols
            .iter()
            .map(|symbol| symbol.name.as_str())
            .collect::<Vec<_>>(),
        ["tagged", "Unresolved", "untagged"]
    );
    assert_eq!((symbols[0].start_line, symbols[0].end_line), (4, 6));
    assert_eq!(symbols[0].content_hash.len(), 64);
    assert_eq!(store.links_for(&spec).await?.len(), 5);
    assert_eq!(store.links_for(&second).await?.len(), 2);
    assert_eq!(store.links_for(&empty).await?, []);
    assert_eq!(store.diagnostics().await?.len(), 2);
    fs::write(&rust, "fn current() {}")?;
    store.reconcile(repo.clone(), resolve).await?;
    assert_eq!(store.symbols_in(&path).await?[0].name, "current");
    fs::remove_file(rust)?;
    store.reconcile(repo, resolve).await?;
    drop(store);
    let store = TraceStore::open(&database).await?;
    assert_eq!(store.symbols_in(&path).await?, []);
    assert_eq!(store.links_for(&second).await?, []);
    let links = store.links_for(&spec).await?;
    assert_eq!(links.len(), 3);
    assert!(
        links.iter().all(|link| link.source == Source::CommitTrailer
            && link.revision.as_deref() == Some(&revision))
    );
    assert!(
        links
            .iter()
            .any(|link| matches!(&link.target, Target::File { path: linked } if linked == &path))
    );
    assert!(
        links
            .iter()
            .any(|link| matches!(&link.target, Target::Commit { commit } if commit.id == revision))
    );
    assert_eq!(store.diagnostics().await?.len(), 1);
    Ok(())
}
