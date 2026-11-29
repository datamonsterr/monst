use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use crate::{Commit, Error, RepoPath, SpecId, valid_handle};

/// One resolved Spec trailer from Git's terminal trailer block.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Trailer {
    pub handle: String,
    pub spec_id: SpecId,
}

/// An input that prevented the message from passing validation.
#[non_exhaustive]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TrailerProblem {
    Missing,
    Malformed(String),
    Unknown(String),
}

impl std::fmt::Display for TrailerProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => formatter.write_str("missing terminal Spec: <handle> trailer"),
            Self::Malformed(value) => write!(
                formatter,
                "malformed Spec trailer value {value:?}; use one graph handle per trailer"
            ),
            Self::Unknown(value) => write!(
                formatter,
                "unknown Spec handle {value:?}; index the project and use an existing handle"
            ),
        }
    }
}

/// The accepted references and all problems reported for one message.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TrailerReport {
    pub trailers: Vec<Trailer>,
    pub problems: Vec<TrailerProblem>,
}

/// Validation outcome for a reachable commit in the governed range.
#[derive(Clone, Debug)]
pub struct RangeCommit {
    pub id: String,
    pub report: TrailerReport,
}

/// The exact resolved Git range and its reachable commit outcomes.
#[derive(Clone, Debug)]
pub struct RangeReport {
    pub boundary: String,
    pub head: String,
    pub commits: Vec<RangeCommit>,
}

/// The Git worktree whose files and history are indexed.
#[derive(Clone, Debug)]
pub struct GitRepository {
    root: PathBuf,
}

impl GitRepository {
    /// Discover the canonical worktree root from a checkout or subdirectory.
    ///
    /// # Errors
    ///
    /// Returns an error if the path is outside a Git worktree.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let root = git(path, &["rev-parse", "--show-toplevel"])?;
        Ok(Self {
            root: PathBuf::from(output_text(&root, "rev-parse")?.trim_end_matches('\n')),
        })
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolve the worktree-specific Git metadata directory, including linked worktrees.
    ///
    /// # Errors
    ///
    /// Returns an error if Git cannot report the metadata directory.
    pub fn git_dir(&self) -> Result<PathBuf, Error> {
        let output = git(&self.root, &["rev-parse", "--absolute-git-dir"])?;
        Ok(PathBuf::from(
            output_text(&output, "rev-parse")?.trim_end_matches('\n'),
        ))
    }

    /// Read the current commit if the branch is no longer unborn.
    ///
    /// # Errors
    ///
    /// Returns an error for Git failures other than an unborn HEAD.
    pub fn head(&self) -> Result<Option<String>, Error> {
        let output = command(
            &self.root,
            &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        )
        .output()
        .map_err(|error| git_error("rev-parse", &error))?;
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        let bytes = checked(output, "rev-parse")?;
        Ok(Some(output_text(&bytes, "rev-parse")?.trim().to_owned()))
    }

    /// Validate all terminal Spec trailers using Git's trailer parser.
    ///
    /// # Errors
    ///
    /// Returns an error if Git cannot parse the message.
    pub fn validate_message(
        &self,
        message: &[u8],
        resolve: impl Fn(&str) -> Option<SpecId>,
    ) -> Result<TrailerReport, Error> {
        let output = parse_trailers(&self.root, message)?;
        let mut trailers = BTreeSet::new();
        let mut problems = BTreeSet::new();
        let mut has_spec = false;
        for line in String::from_utf8_lossy(&output).lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if !key.trim().eq_ignore_ascii_case("Spec") {
                continue;
            }
            has_spec = true;
            let value = value.trim();
            if !valid_handle(value) {
                problems.insert(TrailerProblem::Malformed(value.to_owned()));
            } else if let Some(spec_id) = resolve(value) {
                trailers.insert(Trailer {
                    handle: value.to_owned(),
                    spec_id,
                });
            } else {
                problems.insert(TrailerProblem::Unknown(value.to_owned()));
            }
        }
        if !has_spec {
            problems.insert(TrailerProblem::Missing);
        }
        Ok(TrailerReport {
            trailers: trailers.into_iter().collect(),
            problems: problems.into_iter().collect(),
        })
    }

    /// Validate every commit reachable from HEAD but excluded by the activation boundary.
    ///
    /// # Errors
    ///
    /// Returns an error if the boundary is unresolved, is outside HEAD's ancestry, or Git fails.
    pub fn validate_range(
        &self,
        boundary: &str,
        resolve: impl Fn(&str) -> Option<SpecId>,
    ) -> Result<RangeReport, Error> {
        let revision = format!("{boundary}^{{commit}}");
        let output = git(
            &self.root,
            &["rev-parse", "--verify", "--end-of-options", &revision],
        )?;
        let boundary = output_text(&output, "rev-parse")?.trim().to_owned();
        let head = self
            .head()?
            .ok_or_else(|| Error::InvalidBoundary(boundary.clone()))?;
        let ancestry = command(
            &self.root,
            &["merge-base", "--is-ancestor", &boundary, &head],
        )
        .output()
        .map_err(|error| git_error("merge-base", &error))?;
        if ancestry.status.code() == Some(1) {
            return Err(Error::InvalidBoundary(boundary));
        }
        checked(ancestry, "merge-base")?;
        let range = format!("{boundary}..{head}");
        let commits = self
            .revisions(&range)?
            .into_iter()
            .map(|id| {
                let (_, message) = self.commit(&id)?;
                let report = self.validate_message(message.as_bytes(), &resolve)?;
                Ok(RangeCommit { id, report })
            })
            .collect::<Result<_, Error>>()?;
        Ok(RangeReport {
            boundary,
            head,
            commits,
        })
    }

    pub(crate) fn revisions(&self, revision: &str) -> Result<Vec<String>, Error> {
        let output = git(&self.root, &["rev-list", "--topo-order", revision, "--"])?;
        Ok(output_text(&output, "rev-list")?
            .lines()
            .map(str::to_owned)
            .collect())
    }

    pub(crate) fn commit(&self, id: &str) -> Result<(Commit, String), Error> {
        let bytes = git(
            &self.root,
            &[
                "show",
                "-s",
                "--no-show-signature",
                "--format=%s%x00%ct%x00%cI%x00%B",
                id,
                "--",
            ],
        )?;
        let text = String::from_utf8_lossy(&bytes);
        let mut fields = text.splitn(4, '\0');
        let invalid = || Error::GitOutput("show");
        let summary = fields.next().ok_or_else(invalid)?.to_owned();
        let unix_seconds = fields
            .next()
            .and_then(|value| value.parse().ok())
            .ok_or_else(invalid)?;
        let timestamp = fields.next().ok_or_else(invalid)?.to_owned();
        let message = fields.next().ok_or_else(invalid)?.to_owned();
        Ok((
            Commit {
                id: id.to_owned(),
                summary,
                timestamp,
                unix_seconds,
            },
            message,
        ))
    }

    pub(crate) fn changed_paths(&self, id: &str) -> Result<Vec<RepoPath>, Error> {
        self.paths(&[
            "diff-tree",
            "--root",
            "-m",
            "-r",
            "--no-commit-id",
            "--name-only",
            "-z",
            id,
            "--",
        ])
    }

    pub(crate) fn current_paths(&self) -> Result<Vec<RepoPath>, Error> {
        self.paths(&[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
    }

    pub(crate) fn working_changes(&self, head: &str) -> Result<BTreeSet<RepoPath>, Error> {
        let modified = self.paths(&[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--name-only",
            "-z",
            head,
            "--",
        ])?;
        let untracked = self.paths(&["ls-files", "-z", "--others", "--exclude-standard"])?;
        Ok(modified.into_iter().chain(untracked).collect())
    }

    fn paths(&self, args: &[&str]) -> Result<Vec<RepoPath>, Error> {
        let output = git(&self.root, args)?;
        let paths = output
            .split(|byte| *byte == 0)
            .filter_map(|bytes| std::str::from_utf8(bytes).ok())
            .filter_map(|path| path.parse().ok())
            .collect::<BTreeSet<_>>();
        Ok(paths.into_iter().collect())
    }
}

fn parse_trailers(root: &Path, message: &[u8]) -> Result<Vec<u8>, Error> {
    let mut child = command(
        root,
        &[
            "-c",
            "trailer.separators=:",
            "interpret-trailers",
            "--parse",
            "--no-divider",
        ],
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|error| git_error("interpret-trailers", &error))?;
    let write_result = child
        .stdin
        .take()
        .ok_or(Error::GitOutput("interpret-trailers"))?
        .write_all(message);
    let output = child
        .wait_with_output()
        .map_err(|error| git_error("interpret-trailers", &error))?;
    let output = checked(output, "interpret-trailers")?;
    write_result.map_err(|error| git_error("interpret-trailers", &error))?;
    Ok(output)
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    command
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let name = args.first().copied().unwrap_or("command");
    let output = command(root, args)
        .output()
        .map_err(|error| git_error(name, &error))?;
    checked(output, name)
}

fn checked(output: Output, name: &str) -> Result<Vec<u8>, Error> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(Error::Git {
            command: name.to_owned(),
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

fn output_text<'a>(bytes: &'a [u8], command: &'static str) -> Result<&'a str, Error> {
    std::str::from_utf8(bytes).map_err(|_| Error::GitOutput(command))
}

fn git_error(command: &str, error: &io::Error) -> Error {
    Error::Git {
        command: command.to_owned(),
        message: error.to_string(),
    }
}
