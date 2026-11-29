use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use monst_domain::spec::SpecGraph;
use monst_proto::spec::{NewSpec, SpecDetail, SpecId, SpecKind, SpecNode, SpecStatus};
use tempfile::NamedTempFile;

use crate::markdown::{authored_body, ends_with_open_fence, read_document};
use crate::{SqliteSpecStore, StoreError, io_error, parse_documents, source_error};

const LOCAL_DATABASE: &str = ".monst/spec.sqlite";
const LOCAL_LOCK: &str = ".monst/spec.lock";

/// Shared authoring and query operations for a repository's spec project.
#[derive(Clone, Debug)]
pub struct SpecProject {
    root: PathBuf,
    store: SqliteSpecStore,
}

impl SpecProject {
    /// Open a project with its local SQLite index in `.monst/spec.sqlite`.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling can leave the local directory or an initialized database file.
    /// The next open resumes initialization.
    ///
    /// # Errors
    ///
    /// Returns a filesystem or database error if the local index cannot be opened.
    pub async fn open(root: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::open_with_database(root, LOCAL_DATABASE).await
    }

    /// Open a project with an explicit SQLite file path. Relative paths start at the project root.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling can leave the local directory or an initialized database file.
    /// The next open resumes initialization.
    ///
    /// # Errors
    ///
    /// Returns a filesystem or database error if the local index cannot be opened.
    pub async fn open_with_database(
        root: impl AsRef<Path>,
        database: impl AsRef<Path>,
    ) -> Result<Self, StoreError> {
        let root = root.as_ref().to_owned();
        let database = database.as_ref().to_owned();
        let (root, database, lock) = tokio::task::spawn_blocking(move || {
            let root = root
                .canonicalize()
                .map_err(|error| io_error(&root, error))?;
            create_dir(&root.join(".monst"))?;
            let lock = project_lock(&root)?;
            let database = root.join(database);
            inspect(&database)?;
            Ok::<_, StoreError>((root, database, lock))
        })
        .await??;
        let store = SqliteSpecStore::open(database).await?;
        drop(lock);
        Ok(Self { root, store })
    }

    /// Return the canonical project root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Read the last committed index or access its low-level operations.
    #[must_use]
    pub const fn store(&self) -> &SqliteSpecStore {
        &self.store
    }

    /// Validate the authored tree and publish its current graph and search projection.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling can leave either the old or new committed index intact.
    ///
    /// # Errors
    ///
    /// Returns a source or index error and keeps the previously committed graph on failure.
    pub async fn refresh(&self) -> Result<(), StoreError> {
        let root = self.root.clone();
        let (lock, graph) = tokio::task::spawn_blocking(move || {
            let lock = project_lock(&root)?;
            let graph = SourceTree::read(&root)?.graph()?;
            Ok::<_, StoreError>((lock, graph))
        })
        .await??;
        self.store.replace(&graph).await?;
        drop(lock);
        Ok(())
    }

    /// Refresh from Markdown and list the nodes in hierarchical handle order.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling can leave either the old or new committed index intact.
    ///
    /// # Errors
    ///
    /// Returns a source validation or index error.
    pub async fn list(&self) -> Result<Vec<SpecNode>, StoreError> {
        self.refresh().await?;
        self.store.list().await
    }

    /// Refresh from Markdown and show the selected node and its immediate relationships.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling can leave either the old or new committed index intact.
    ///
    /// # Errors
    ///
    /// Returns an unknown-identity error, source validation error, or index error.
    pub async fn show(&self, identity: &str) -> Result<SpecDetail, StoreError> {
        self.refresh().await?;
        self.store.show(identity).await
    }

    /// Refresh from Markdown and search the project using the index's literal phrase contract.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling can leave either the old or new committed index intact.
    ///
    /// # Errors
    ///
    /// Returns a source validation error, search phrase error, or index error.
    pub async fn search(&self, query: &str) -> Result<Vec<SpecNode>, StoreError> {
        self.refresh().await?;
        self.store.search(query).await
    }

    /// Author a draft in its canonical Markdown location and refresh the index.
    ///
    /// # Cancellation safety
    ///
    /// The Markdown write can complete after cancellation. Any written source is
    /// authoritative and will be indexed on the next query.
    ///
    /// # Errors
    ///
    /// Validation or authoring conflicts leave existing source intact. An index
    /// error can occur after the validated Markdown is durably written.
    pub async fn create(&self, draft: NewSpec) -> Result<SpecNode, StoreError> {
        let root = self.root.clone();
        let (lock, node, graph) = tokio::task::spawn_blocking(move || {
            let lock = project_lock(&root)?;
            let (node, graph) = SourceTree::read(&root)?.create(&root, &draft)?;
            Ok::<_, StoreError>((lock, node, graph))
        })
        .await??;
        if let Err(error) = self.store.replace(&graph).await {
            return Err(StoreError::PublishAfterSave {
                handle: node.handle,
                id: node.id,
                path: node.path,
                source: Box::new(error),
            });
        }
        drop(lock);
        Ok(node)
    }
}

fn project_lock(root: &Path) -> Result<File, StoreError> {
    inspect(&root.join(".monst"))?;
    let path = root.join(LOCAL_LOCK);
    inspect(&path)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|error| io_error(&path, error))?;
    lock.lock().map_err(|error| io_error(&path, error))?;
    Ok(lock)
}

struct SourceTree {
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl SourceTree {
    fn read(root: &Path) -> Result<Self, StoreError> {
        let dir = root.join("specs");
        let mut files = BTreeMap::new();
        if inspect(&dir)?.is_some() {
            for entry in read_dir(&dir)? {
                let name = entry.file_name();
                if !name.to_str().is_some_and(|name| numbered_name(name, "E")) {
                    continue;
                }
                let epic = entry.path();
                let epic_metadata = inspect(&epic)?;
                if !epic_metadata.is_some_and(|metadata| metadata.is_dir()) {
                    continue;
                }
                for entry in read_dir(&epic)? {
                    let filename = entry.file_name();
                    if filename.to_str().is_some_and(spec_filename) {
                        let relative_path = Path::new("specs").join(&name).join(&filename);
                        let path = entry.path();
                        if !inspect(&path)?.is_some_and(|metadata| metadata.is_file()) {
                            return Err(source_error(
                                &relative_path,
                                "expected a regular Markdown file",
                            ));
                        }
                        files.insert(
                            relative_path,
                            fs::read(&path).map_err(|error| io_error(&path, error))?,
                        );
                    }
                }
            }
        }
        Ok(Self { files })
    }

    fn graph(&self) -> Result<SpecGraph, StoreError> {
        parse_documents(
            self.files
                .iter()
                .map(|(path, bytes)| (path.as_path(), bytes.as_slice())),
        )
    }

    fn create(mut self, root: &Path, draft: &NewSpec) -> Result<(SpecNode, SpecGraph), StoreError> {
        let before = self.graph()?;
        if draft.handle.kind() != draft.kind {
            return Err(create_error(
                draft,
                format_args!("the handle disagrees with kind {}", draft.kind),
            ));
        }
        if let Some(existing) = before.by_handle(&draft.handle) {
            return Err(create_error(
                draft,
                format_args!("handle already exists in {}", existing.path.display()),
            ));
        }
        let title = draft.title.trim();
        if title.is_empty()
            || title.chars().any(char::is_control)
            || draft.title.contains(['\r', '\n'])
        {
            return Err(create_error(
                draft,
                "the title must be a nonempty line without control characters",
            ));
        }
        let parent = find_parent(&before, draft)?;
        let path = creation_path(draft, title, parent)?;
        let original = self.files.remove(&path);
        let id = SpecId::new();
        let text = match &original {
            Some(bytes) if matches!(draft.kind, SpecKind::Task | SpecKind::Criterion) => {
                let parent = parent.ok_or_else(|| create_error(draft, "missing parent"))?;
                extend_document(&path, bytes, draft, title, &id, parent)?
            }
            Some(_) => {
                return Err(create_error(
                    draft,
                    format_args!("target already exists at {}", path.display()),
                ));
            }
            None => new_document(draft, title, &id, parent),
        };

        self.files.insert(path.clone(), text.into_bytes());
        let after = self.graph()?;
        let node = after
            .get(&id)
            .filter(|node| {
                node.handle == draft.handle
                    && node.title == title
                    && node.body.replace("\r\n", "\n")
                        == authored_body(&draft.body).replace("\r\n", "\n")
            })
            .ok_or_else(|| {
                create_error(
                    draft,
                    "the new title or body did not round-trip through Markdown",
                )
            })?;
        if after.nodes().len() != before.nodes().len() + 1
            || before.nodes().any(|node| after.get(&node.id) != Some(node))
        {
            return Err(create_error(
                draft,
                "the Markdown would change existing nodes or introduce extra sections",
            ));
        }
        let bytes = self
            .files
            .get(&path)
            .ok_or_else(|| create_error(draft, "missing authored document"))?;
        save(root, &path, original.as_deref(), bytes)?;
        Ok((node.clone(), after))
    }
}

fn spec_filename(name: &str) -> bool {
    name == "spec.md"
        || name
            .strip_suffix(".md")
            .is_some_and(|name| numbered_name(name, "TS"))
}

fn numbered_name(name: &str, prefix: &str) -> bool {
    name.split_once('-')
        .and_then(|(head, tail)| {
            head.strip_prefix(prefix)
                .filter(|digits| !digits.is_empty() && !tail.is_empty())
        })
        .is_some_and(|digits| digits.bytes().all(|digit| digit.is_ascii_digit()))
}

fn find_parent<'a>(
    graph: &'a SpecGraph,
    draft: &NewSpec,
) -> Result<Option<&'a SpecNode>, StoreError> {
    let Some(expected) = draft.handle.parent() else {
        return if draft.parent.is_some() {
            Err(create_error(draft, "an epic cannot have a parent"))
        } else {
            Ok(None)
        };
    };
    let identity = draft.parent.as_deref().unwrap_or(expected.as_str());
    let parent = graph
        .resolve(identity)
        .ok_or_else(|| create_error(draft, format_args!("parent {identity:?} does not exist")))?;
    if parent.handle != expected {
        return Err(create_error(
            draft,
            format_args!(
                "parent {} disagrees with expected {expected}",
                parent.handle
            ),
        ));
    }
    if matches!(draft.kind, SpecKind::Task | SpecKind::Criterion)
        && parent.status != SpecStatus::draft()
    {
        return Err(create_error(
            draft,
            "tasks and criteria inherit their technical spec's status; choose a draft technical spec",
        ));
    }
    Ok(Some(parent))
}

fn creation_path(
    draft: &NewSpec,
    title: &str,
    parent: Option<&SpecNode>,
) -> Result<PathBuf, StoreError> {
    if draft.kind == SpecKind::Epic {
        return Ok(Path::new("specs")
            .join(format!("{}-{}", draft.handle, slug(title)))
            .join("spec.md"));
    }
    let parent = parent.ok_or_else(|| create_error(draft, "missing parent"))?;
    if draft.kind == SpecKind::Tech {
        let directory = parent
            .path
            .parent()
            .ok_or_else(|| create_error(draft, "invalid parent path"))?;
        return Ok(directory.join(format!("{}-{}.md", draft.handle.segment(), slug(title))));
    }
    Ok(parent.path.clone())
}

fn slug(title: &str) -> String {
    let mut stem = title
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase();
    stem.truncate(64);
    let stem = stem.trim_end_matches('-');
    if stem.is_empty() {
        "new-spec".into()
    } else {
        stem.into()
    }
}

fn new_document(draft: &NewSpec, title: &str, id: &SpecId, parent: Option<&SpecNode>) -> String {
    let mut text = format!(
        "---\nid: \"{id}\"\nhandle: {}\nkind: {}\n",
        draft.handle, draft.kind
    );
    if let Some(parent) = parent {
        let _ = writeln!(text, "parent_id: \"{}\"", parent.id);
    }
    let _ = writeln!(
        text,
        "status: draft\n---\n\n# {} {}",
        draft.handle,
        escape_title(title)
    );
    write_body(&mut text, &draft.body);
    text
}

fn extend_document(
    path: &Path,
    bytes: &[u8],
    draft: &NewSpec,
    title: &str,
    id: &SpecId,
    parent: &SpecNode,
) -> Result<String, StoreError> {
    let text = std::str::from_utf8(bytes).map_err(|error| source_error(path, error.to_string()))?;
    let document = read_document(path, bytes)?;
    let (depth, offset) = if draft.kind == SpecKind::Task {
        ("##", text.len())
    } else {
        let offset = document
            .task_ends
            .get(&parent.id)
            .copied()
            .ok_or_else(|| create_error(draft, "could not locate the parent task heading"))?;
        ("###", offset)
    };
    if ends_with_open_fence(&text[document.body_offset..offset]) {
        return Err(create_error(
            draft,
            format_args!(
                "{} ends with an unclosed fenced code block; close the fence before appending",
                path.display()
            ),
        ));
    }
    let mut block = format!(
        "\n\n{depth} {} {}\n\n**ID** `{id}`\n",
        draft.handle,
        escape_title(title)
    );
    write_body(&mut block, &draft.body);
    if offset < text.len() {
        block.push('\n');
    }
    if text.lines().next() != text.split('\n').next() {
        block = block.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    Ok(format!("{}{}{}", &text[..offset], block, &text[offset..]))
}

fn write_body(text: &mut String, body: &str) {
    let body = authored_body(body);
    if !body.is_empty() {
        let _ = write!(text, "\n{body}\n");
    }
}

fn escape_title(title: &str) -> String {
    let mut escaped = String::new();
    for character in title.chars() {
        if character.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn create_error(draft: &NewSpec, reason: impl std::fmt::Display) -> StoreError {
    StoreError::Create(format!("cannot create {}: {reason}", draft.handle))
}

fn save(
    root: &Path,
    relative: &Path,
    original: Option<&[u8]>,
    bytes: &[u8],
) -> Result<(), StoreError> {
    let path = root.join(relative);
    let epic_dir = relative
        .parent()
        .ok_or_else(|| source_error(relative, "missing source directory"))?;
    create_dir(&root.join("specs"))?;
    create_dir(&root.join(epic_dir))?;
    let directory = root.join(epic_dir);
    let metadata = inspect(&path)?;
    let mut temporary =
        NamedTempFile::new_in(&directory).map_err(|error| io_error(&directory, error))?;
    if let Some(original) = original {
        let metadata = metadata.ok_or_else(|| {
            source_error(relative, "the original file was removed during creation")
        })?;
        if fs::read(&path).map_err(|error| io_error(&path, error))? != original {
            return Err(source_error(
                relative,
                "the original file changed during creation; retry",
            ));
        }
        temporary
            .as_file()
            .set_permissions(metadata.permissions())
            .map_err(|error| io_error(&path, error))?;
    }
    temporary
        .write_all(bytes)
        .map_err(|error| io_error(&path, error))?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| io_error(&path, error))?;
    let published = if original.is_some() {
        temporary.persist(&path)
    } else {
        temporary.persist_noclobber(&path)
    };
    published.map_err(|error| io_error(&path, error.error))?;
    Ok(())
}

fn read_dir(path: &Path) -> Result<Vec<fs::DirEntry>, StoreError> {
    fs::read_dir(path)
        .and_then(Iterator::collect)
        .map_err(|error| io_error(path, error))
}

fn inspect(path: &Path) -> Result<Option<Metadata>, StoreError> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_symlink() => Err(source_error(
            path,
            "symbolic links are unsupported for spec sources and the local index",
        )),
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

fn create_dir(path: &Path) -> Result<(), StoreError> {
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if inspect(path)?.is_some_and(|metadata| metadata.is_dir()) {
                Ok(())
            } else {
                Err(io_error(path, error))
            }
        }
        Err(error) => Err(io_error(path, error)),
    }
}
