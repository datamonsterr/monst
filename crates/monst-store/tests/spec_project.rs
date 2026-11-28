#![cfg(test)]

use std::fs;
use std::path::Path;

use monst_proto::spec::{NewSpec, SpecKind};
use monst_store::{SpecProject, SqliteSpecStore, StoreError, parse_document, parse_documents};

const EPIC: &str = include_str!("fixtures/epic.md");
const TECH: &str = include_str!("fixtures/tech.md");
const EPIC_PATH: &str = "specs/E1-fixture/spec.md";
const TECH_PATH: &str = "specs/E1-fixture/TS7-fixture.md";
const CRITERION_ID: &str = "01M8HGQKDHX8GKSM0EJ9ECAYWN";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("specs/E1-fixture")).unwrap();
    fs::write(dir.path().join(EPIC_PATH), EPIC).unwrap();
    fs::write(dir.path().join(TECH_PATH), TECH).unwrap();
    dir
}

#[test]
fn canonical_input_preserves_markdown_hierarchy_and_authored_metadata() {
    let graph = parse_documents([
        (Path::new(EPIC_PATH), EPIC.as_bytes()),
        (Path::new(TECH_PATH), TECH.as_bytes()),
    ])
    .unwrap();
    let epic = graph.resolve("E1").unwrap();
    let tech = graph.resolve("E1.TS7").unwrap();
    let task = graph.resolve("E1.TS7.T3").unwrap();
    let criterion = graph.resolve(CRITERION_ID).unwrap();
    assert_eq!(graph.nodes().len(), 6);
    assert_eq!(epic.status.as_str(), "accepted");
    assert_eq!(tech.parent_id.as_ref(), Some(&epic.id));
    assert_eq!(task.parent_id.as_ref(), Some(&tech.id));
    assert_eq!(task.body, "Task background.");
    assert_eq!(criterion.parent_id.as_ref(), Some(&task.id));
    assert_eq!(criterion.kind, SpecKind::Criterion);
    assert_eq!(criterion.title, "Credentialtitle");
    assert_eq!(
        criterion.body,
        "The bödyneedle phrase and «こんにちは» live here."
    );
    assert_eq!(criterion.path, Path::new(TECH_PATH));
    assert_eq!(criterion.status, tech.status);
}

#[test]
fn reads_only_structural_headings_in_document_context() {
    let examples = r"
```markdown
## E1.TS7.T99 Fenced backtick example

### E1.TS7.T99.AC1 Another example
```

~~~~
## E1.TS7.T98 Fenced tilde example
~~~~

    ## E1.TS7.T97 Indented code

> ## E1.TS7.T96 Quoted heading

- ## E1.TS7.T95 A list item's heading

<!--
## E1.TS7.T94 Comment heading
-->

A sentence about `## E1.TS7.T93`.

## Unrelated heading with E1.TS7.T92 after the title
";
    let text = TECH.replace(
        "Technical overview.",
        &format!("Technical overview.\n{examples}"),
    );
    let parser = |text: &str| parse_document(Path::new(TECH_PATH), text.as_bytes()).unwrap();
    let baseline = parser(TECH);
    let actual = parser(&text);
    assert_eq!(actual.len(), baseline.len());
    assert_eq!(&actual[1..], &baseline[1..]);
    assert!(actual[0].body.contains("Fenced backtick example"));
    let with_crlf = text.replace('\n', "\r\n");
    let crlf = parser(&with_crlf);
    assert_eq!(
        crlf.iter().map(|node| &node.id).collect::<Vec<_>>(),
        actual.iter().map(|node| &node.id).collect::<Vec<_>>()
    );
}

#[test]
fn reports_malformed_metadata_and_hierarchy_in_source() {
    for (malformed, reason) in [
        (TECH.replacen("status: draft\n", "", 1), "status"),
        (TECH.replacen("parent_id:", "wrong_field:", 1), "parent_id"),
        (
            TECH.replacen("01M8HGQKDHAFF4W7TEC2R1SDW1", "invalid", 1),
            "id",
        ),
        (TECH.replacen("**ID**", "**Identity**", 1), "E1.TS7.T3"),
        (TECH.replacen("**ID**", "> **ID**", 1), "E1.TS7.T3"),
        (
            TECH.replacen(CRITERION_ID, "invalid", 1),
            "E1.TS7.T3.AC4 id",
        ),
        (
            TECH.replacen(CRITERION_ID, "01M8HGQKDHWYYG9SEJAV8JCQBB", 1),
            "duplicate id",
        ),
        (
            TECH.replacen("E1.TS7.T3.AC5", "E1.TS7.T3.AC4", 1),
            "duplicate handle",
        ),
        (
            TECH.replacen("E1.TS7.T3.AC4", "E1.TS7.T4.AC4", 1),
            "disagrees with parent E1.TS7.T3",
        ),
        (
            TECH.replacen(
                "01M8HGQKDHVPDDMDDBX224BJ9Q",
                "01M8HGQKDHVPDDMDDBX224BJ9P",
                1,
            ),
            "unknown parent_id",
        ),
    ] {
        let error = parse_documents([
            (Path::new(EPIC_PATH), EPIC.as_bytes()),
            (Path::new(TECH_PATH), malformed.as_bytes()),
        ])
        .unwrap_err()
        .to_string();
        assert!(
            error.contains(TECH_PATH) && error.contains(reason),
            "{error}"
        );
    }
    let error = parse_document(Path::new(TECH_PATH), &[0xff])
        .unwrap_err()
        .to_string();
    assert!(error.contains(TECH_PATH) && error.contains("UTF-8"));
}

#[tokio::test]
async fn refresh_keeps_identity_across_handle_title_path_edits_and_rebuilds_search() {
    let dir = fixture();
    let project = SpecProject::open(dir.path()).await.unwrap();
    let before = project.list().await.unwrap();
    let hits = project.search("bödyneedle phrase").await.unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(project.list().await.unwrap(), before);
    assert_eq!(project.search("bödyneedle phrase").await.unwrap(), hits);

    let edited = TECH.replace("E1.TS7", "E1.TS8")
        .replace("Credentialtitle", "Replacementtitle")
        .replace(
            "### E1.TS8.T3.AC5 More output\n\n**ID** `01M8HGQKDH32K48NXYWCS85SJ2`\n\nThe bödyneedle phrase is repeated.\n\n",
            "",
        );
    let moved = "specs/E1-fixture/TS8-renamed.md";
    fs::remove_file(dir.path().join(TECH_PATH)).unwrap();
    fs::write(dir.path().join(moved), edited).unwrap();
    project.refresh().await.unwrap();

    let changed = project.show("E1.TS8.T3.AC4").await.unwrap();
    assert_eq!(project.show(CRITERION_ID).await.unwrap(), changed);
    assert_eq!(changed.node.id.as_str(), CRITERION_ID);
    assert_eq!(changed.node.path, Path::new(moved));
    assert_eq!(changed.node.title, "Replacementtitle");
    assert_eq!(changed.node.parent_id, Some(before[2].id.clone()));
    assert!(matches!(
        project.show("E1.TS7.T3.AC4").await,
        Err(StoreError::UnknownIdentity(_))
    ));
    assert_eq!(project.search("Credentialtitle").await.unwrap(), []);
    assert_eq!(
        project.search("bödyneedle phrase").await.unwrap(),
        [changed.node]
    );
    let graph = project.list().await.unwrap();
    let hits = project.search("Replacementtitle").await.unwrap();

    drop(project);
    let reopened = SqliteSpecStore::open(dir.path().join(".monst/spec.sqlite"))
        .await
        .unwrap();
    assert_eq!(reopened.list().await.unwrap(), graph);
    assert_eq!(reopened.search("Replacementtitle").await.unwrap(), hits);
    let rebuilt = SpecProject::open_with_database(dir.path(), "fresh.sqlite")
        .await
        .unwrap();
    assert_eq!(rebuilt.list().await.unwrap(), graph);
    assert_eq!(rebuilt.search("Replacementtitle").await.unwrap(), hits);
}

#[tokio::test]
async fn invalid_source_leaves_the_previous_snapshot_and_fts_readable() {
    let dir = fixture();
    let project = SpecProject::open(dir.path()).await.unwrap();
    let graph = project.list().await.unwrap();
    let hits = project.search("Credentialtitle").await.unwrap();
    let broken = TECH
        .replace("Credentialtitle", "Unsavedtitle")
        .replace(CRITERION_ID, "BADID");
    fs::write(dir.path().join(TECH_PATH), broken).unwrap();
    assert!(project.refresh().await.is_err());
    assert!(project.list().await.is_err());
    assert_eq!(project.store().list().await.unwrap(), graph);
    assert_eq!(
        project.store().search("Credentialtitle").await.unwrap(),
        hits
    );
    assert_eq!(project.store().search("Unsavedtitle").await.unwrap(), []);
}

#[tokio::test]
async fn searches_literal_handle_title_and_body_with_stable_order_and_errors() {
    let dir = fixture();
    let project = SpecProject::open(dir.path()).await.unwrap();
    for query in ["E1.TS7.T3.AC4", "Credentialtitle", "«こんにちは»"] {
        let result = project.search(query).await.unwrap();
        assert_eq!(result.len(), 1, "{query}");
        assert_eq!(result[0].id.as_str(), CRITERION_ID);
        assert_eq!(result[0].handle.as_str(), "E1.TS7.T3.AC4");
        assert_eq!(result[0].title, "Credentialtitle");
        assert_eq!(result[0].kind, SpecKind::Criterion);
        assert_eq!(result[0].path, Path::new(TECH_PATH));
    }
    let query = "\"BÖDYNEEDLE\" (phrase!)";
    let hits = project.search(query).await.unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(project.search(query).await.unwrap(), hits);
    for query in ["", " \t\n", "\"?_-", "title\0"] {
        assert!(
            matches!(project.search(query).await, Err(StoreError::Query(_))),
            "{query:?}"
        );
    }
    for query in [
        "absent",
        "bödyneedle OR Credentialtitle",
        "NEAR(bödyneedle Credentialtitle)",
    ] {
        assert!(project.search(query).await.unwrap().is_empty(), "{query}");
    }
    assert_eq!(project.search(query).await.unwrap(), hits);
}

#[tokio::test]
async fn concurrent_creation_cannot_overwrite_a_committed_source() {
    let dir = fixture();
    let first = SpecProject::open(dir.path()).await.unwrap();
    let second = SpecProject::open(dir.path()).await.unwrap();
    let draft = NewSpec {
        kind: SpecKind::Task,
        handle: "E1.TS7.T8".parse().unwrap(),
        title: "New task".into(),
        parent: None,
        body: "Body".into(),
    };
    let (one, two) = tokio::join!(first.create(draft.clone()), second.create(draft));
    let (created, conflict) = if one.is_ok() { (one, two) } else { (two, one) };
    let created = created.unwrap();
    assert!(matches!(conflict, Err(StoreError::Create(_))));
    assert_eq!(first.show("E1.TS7.T8").await.unwrap().node, created);
    assert_eq!(second.list().await.unwrap().len(), 7);
}
