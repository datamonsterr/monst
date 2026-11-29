use std::{collections::BTreeSet, fs, io};

use crate::{
    Diagnostic, Error, GitRepository, Link, Source, SpecId, Symbol, Target, TrailerProblem,
    index_rust,
};

/// One complete, replaceable view of the current worktree and reachable history.
#[derive(Debug, Default)]
pub struct TraceSnapshot {
    pub symbols: BTreeSet<Symbol>,
    pub links: BTreeSet<Link>,
    pub diagnostics: BTreeSet<Diagnostic>,
}

/// Scan current Rust files and Git history at the worktree's HEAD.
///
/// @spec E2.TS1.T3
///
/// This performs blocking I/O. Async callers can use the store's reconciliation method.
///
/// # Errors
///
/// Returns an error for Git, file I/O, or tree-sitter failures. A failed scan is never persisted.
pub fn scan_repository(
    repository: &GitRepository,
    resolve: impl Fn(&str) -> Option<SpecId>,
) -> Result<TraceSnapshot, Error> {
    let head = repository.head()?;
    let working_changes = head
        .as_deref()
        .map(|revision| repository.working_changes(revision))
        .transpose()?
        .unwrap_or_default();
    let mut snapshot = TraceSnapshot::default();
    let root = repository
        .root()
        .canonicalize()
        .map_err(|source| Error::Read {
            path: repository.root().to_owned(),
            source,
        })?;
    for path in repository.current_paths()? {
        if std::path::Path::new(path.as_str())
            .extension()
            .is_none_or(|ext| ext != "rs")
        {
            continue;
        }
        let file = root.join(path.as_str());
        let canonical = match file.canonicalize() {
            Ok(canonical) if canonical == file => canonical,
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => return Err(Error::Read { path: file, source }),
        };
        if !canonical.is_file() {
            continue;
        }
        let source = match fs::read_to_string(&canonical) {
            Ok(source) => source,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => {
                return Err(Error::Read {
                    path: canonical,
                    source,
                });
            }
        };
        let revision = if working_changes.contains(&path) {
            None
        } else {
            head.as_deref()
        };
        let indexed = index_rust(&path, &source, revision, &resolve)?;
        snapshot.symbols.extend(indexed.symbols);
        snapshot.links.extend(indexed.links);
        snapshot.diagnostics.extend(indexed.diagnostics);
    }
    if let Some(revision) = &head {
        for id in repository.revisions(revision)? {
            let (commit, message) = repository.commit(&id)?;
            let report = repository.validate_message(message.as_bytes(), &resolve)?;
            for problem in report.problems {
                let value = match &problem {
                    TrailerProblem::Missing => continue,
                    TrailerProblem::Malformed(value) | TrailerProblem::Unknown(value) => {
                        value.clone()
                    }
                };
                snapshot.diagnostics.insert(Diagnostic {
                    source: Source::CommitTrailer,
                    location: id.clone(),
                    line: None,
                    value,
                    message: problem.to_string(),
                });
            }
            if report.trailers.is_empty() {
                continue;
            }
            let paths = repository.changed_paths(&id)?;
            for trailer in report.trailers {
                let link = |target| Link {
                    spec_id: trailer.spec_id.clone(),
                    source: Source::CommitTrailer,
                    target,
                    revision: Some(id.clone()),
                };
                snapshot.links.insert(link(Target::Commit {
                    commit: commit.clone(),
                }));
                snapshot.links.extend(
                    paths
                        .iter()
                        .cloned()
                        .map(|path| link(Target::File { path })),
                );
            }
        }
    }
    if head != repository.head()? {
        return Err(Error::HeadChanged);
    }
    Ok(snapshot)
}
