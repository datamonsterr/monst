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
