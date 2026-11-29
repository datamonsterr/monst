#![cfg(test)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use monst_proto::spec::SpecId;

fn spec(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_monst"))
        .args(["spec", "--project"])
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn failure(output: Output, phrase: &str) {
    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(phrase), "{stderr}");
}

#[test]
fn new_list_show_and_search_round_trip_all_node_kinds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let epic = success(spec(
        root,
        &[
            "new",
            "epic",
            "E12",
            "Test suite",
            "--body",
            "Project introduction",
        ],
    ));
    let epic_id = epic.split('\t').nth(1).unwrap();
    let tech = success(spec(
        root,
        &[
            "new",
            "tech",
            "E12.TS1",
            "CLI assertions",
            "--parent",
            epic_id,
        ],
    ));
    let tech_id = tech.split('\t').nth(1).unwrap();
    let task = success(spec(
        root,
        &[
            "new",
            "task",
            "E12.TS1.T1",
            "A task with [punctuation] #",
            "--parent",
            tech_id,
        ],
    ));
    let task_id = task.split('\t').nth(1).unwrap();
    success(spec(root, &["new", "task", "E12.TS1.T10", "A later task"]));
    let criterion = success(spec(
        root,
        &[
            "new",
            "criterion",
            "E12.TS1.T1.AC1",
            "A result",
            "--body",
            "A searchable quasar",
        ],
    ));
    let criterion_id = criterion.split('\t').nth(1).unwrap();
    let ids = [epic_id, tech_id, task_id, criterion_id].map(|id| id.parse::<SpecId>().unwrap());
    assert!(ids.windows(2).all(|pair| pair[0] != pair[1]));

    let epic_path = root.join("specs/E12-test-suite/spec.md");
    let tech_ref = "specs/E12-test-suite/TS1-cli-assertions.md";
    let tech_path = root.join(tech_ref);
    assert!(epic_path.is_file());
    assert!(tech_path.is_file());

    let list = success(spec(root, &["list"]));
    insta::assert_snapshot!(list, @r"
    E12 [epic] Test suite
      E12.TS1 [tech] CLI assertions
        E12.TS1.T1 [task] A task with [punctuation] #
          E12.TS1.T1.AC1 [criterion] A result
        E12.TS1.T10 [task] A later task
    ");
    assert_eq!(success(spec(root, &["list"])), list);
    let show = success(spec(root, &["show", criterion_id]));
    assert_eq!(success(spec(root, &["show", "E12.TS1.T1.AC1"])), show);
    assert!(
        show.contains("Status draft")
            && show.contains(tech_ref)
            && show.contains("A searchable quasar")
    );
    assert!(show.contains(&format!("Parent E12.TS1.T1 ({task_id})")));
    assert!(success(spec(root, &["show", "E12.TS1.T1"])).contains("Children\n  E12.TS1.T1.AC1"));
    failure(spec(root, &["show", "E15"]), "unknown spec");
    let hits = success(spec(root, &["search", "searchable quasar"]));
    assert_eq!(hits, format!("E12.TS1.T1.AC1\tA result\t{tech_ref}\n"));
    assert_eq!(success(spec(root, &["search", "missing string"])), "");
    failure(spec(root, &["search", "\"!!!"]), "enter a phrase");
}

#[test]
fn new_preserves_source_on_duplicate_handle_and_invalid_parent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(spec(root, &["new", "epic", "E12", "Test suite"]));
    success(spec(root, &["new", "tech", "E12.TS1", "CLI assertions"]));
    success(spec(root, &["new", "task", "E12.TS1.T1", "First task"]));
    let tech_path = root.join("specs/E12-test-suite/TS1-cli-assertions.md");
    let before = fs::read(&tech_path).unwrap();
    failure(
        spec(root, &["new", "task", "E12.TS1.T1", "A duplicate"]),
        "handle already exists",
    );
    failure(
        spec(
            root,
            &[
                "new",
                "task",
                "E12.TS2.T2",
                "Invalid parent",
                "--parent",
                "E12.TS1",
            ],
        ),
        "disagrees with expected",
    );
    failure(
        spec(root, &["new", "task", "E12.TS4.T1", "Missing parent"]),
        "does not exist",
    );
    assert_eq!(fs::read(&tech_path).unwrap(), before);
}

#[test]
fn new_does_not_clobber_an_existing_target_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(spec(root, &["new", "epic", "E12", "Occupied destination"]));
    let file = root.join("specs/E12-occupied-destination/spec.md");
    let source = fs::read_to_string(&file).unwrap().replace("E12", "E13");
    fs::write(&file, &source).unwrap();
    failure(
        spec(root, &["new", "epic", "E12", "Occupied destination"]),
        "target already exists",
    );
    assert_eq!(fs::read_to_string(file).unwrap(), source);
}

#[cfg(unix)]
#[test]
fn new_refuses_a_symbolic_link_outside_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("specs")).unwrap();
    failure(
        spec(dir.path(), &["new", "epic", "E12", "Outside project"]),
        "symbolic links",
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn new_task_diagnoses_open_fence_and_preserves_authored_markdown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(spec(root, &["new", "epic", "E12", "Test suite"]));
    success(spec(
        root,
        &[
            "new",
            "tech",
            "E12.TS1",
            "Open fence",
            "--body",
            "Overview\n\n```rust\nlet x = 1;",
        ],
    ));
    let tech_ref = "specs/E12-test-suite/TS1-open-fence.md";
    let tech_path = root.join(tech_ref);
    let authored = fs::read_to_string(&tech_path).unwrap();
    assert!(success(spec(root, &["list"])).contains("E12.TS1 [tech] Open fence"));

    let output = spec(root, &["new", "task", "E12.TS1.T1", "Inside fence"]);
    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains(tech_ref) && stderr.contains("unclosed fenced code block"),
        "{stderr}"
    );
    assert_eq!(fs::read_to_string(&tech_path).unwrap(), authored);

    fs::write(&tech_path, format!("{authored}\n```")).unwrap();
    success(spec(root, &["new", "task", "E12.TS1.T1", "Normal task"]));
    assert!(success(spec(root, &["list"])).contains("E12.TS1.T1 [task] Normal task"));
}

#[test]
fn publish_failure_across_processes_keeps_committed_db_and_recovers_on_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(spec(root, &["new", "epic", "E12", "Test suite"]));
    success(spec(root, &["new", "tech", "E12.TS1", "CLI assertions"]));

    let db_path = root.join(".monst/spec.sqlite");
    let run_sqlite = |sql: &str| {
        let status = Command::new("python3")
            .args([
                "-c",
                "import sqlite3, sys; conn = sqlite3.connect(sys.argv[1]); conn.executescript(sys.argv[2]); conn.close()",
            ])
            .arg(&db_path)
            .arg(sql)
            .status()
            .unwrap();
        assert!(status.success());
    };

    run_sqlite(
        "CREATE TRIGGER reject_task_publish BEFORE INSERT ON spec_nodes
         WHEN new.handle = 'E12.TS1.T1'
         BEGIN SELECT RAISE(ABORT, 'forced publish failure'); END;",
    );

    let output = spec(
        root,
        &[
            "new",
            "task",
            "E12.TS1.T1",
            "Saved draft",
            "--body",
            "Recoverable CLI body",
        ],
    );
    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let tech_ref = "specs/E12-test-suite/TS1-cli-assertions.md";
    assert!(
        stderr.contains("saved")
            && stderr.contains("E12.TS1.T1")
            && stderr.contains(tech_ref)
            && stderr.contains("refresh"),
        "{stderr}"
    );

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let committed_handles: Vec<String> = runtime.block_on(async {
        let store = monst_store::SqliteSpecStore::open(&db_path).await.unwrap();
        store
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|node| node.handle.to_string())
            .collect()
    });
    assert_eq!(committed_handles, vec!["E12", "E12.TS1"]);

    run_sqlite("DROP TRIGGER reject_task_publish;");

    let list = success(spec(root, &["list"]));
    assert!(list.contains("E12.TS1.T1 [task] Saved draft"), "{list}");
    let show = success(spec(root, &["show", "E12.TS1.T1"]));
    assert!(show.contains("Recoverable CLI body"), "{show}");
    let id_line = show
        .lines()
        .find_map(|line| line.strip_prefix("ID "))
        .unwrap();
    assert!(
        stderr.contains(id_line),
        "expected saved ULID {id_line} in failure stderr: {stderr}"
    );
    let search = success(spec(root, &["search", "Recoverable CLI body"]));
    assert_eq!(search, format!("E12.TS1.T1\tSaved draft\t{tech_ref}\n"));
}
