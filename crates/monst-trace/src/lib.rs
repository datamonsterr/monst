#![forbid(unsafe_code)]

//! Static attribution from Git delivery trailers and source declarations.

mod git;
mod index;
mod storage;
mod symbols;

use std::{io, path::PathBuf, str::FromStr};

use monst_proto::spec::SpecHandle;
pub use monst_proto::spec::SpecId;

pub use git::{GitRepository, RangeCommit, RangeReport, Trailer, TrailerProblem, TrailerReport};
pub use index::{TraceSnapshot, scan_repository};
use serde::{Deserialize, Serialize};
pub use storage::TraceStore;
pub use symbols::index_rust;
use thiserror::Error;

/// A repository-relative Git path using forward separators.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepoPath(String);

impl RepoPath {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for RepoPath {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.contains(['\\', '\0', ':'])
            || value.split('/').any(|part| matches!(part, "" | "." | ".."))
        {
            Err(Error::InvalidPath(value.to_owned()))
        } else {
            Ok(Self(value.to_owned()))
        }
    }
}

impl TryFrom<String> for RepoPath {
    type Error = Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<RepoPath> for String {
    fn from(path: RepoPath) -> Self {
        path.0
    }
}

/// The static source of an attribution, in context ranking order.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    CommitTrailer,
    SymbolTag,
}

/// A named Rust declaration and the content hash of its source span.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Symbol {
    pub path: RepoPath,
    pub name: String,
    pub kind: SymbolKind,
    pub start_line: usize,
    pub end_line: usize,
    pub content_hash: String,
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Module,
    Function,
    Struct,
    Enum,
    Union,
    Trait,
    Type,
    Constant,
    Static,
    Macro,
}

/// The original Git commit and its committer time.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Commit {
    pub id: String,
    pub summary: String,
    pub timestamp: String,
    pub unix_seconds: i64,
}

#[non_exhaustive]
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    File { path: RepoPath },
    Symbol { symbol: Symbol },
    Commit { commit: Commit },
}

/// A link to a resolved graph identity. This is static evidence.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Link {
    pub spec_id: SpecId,
    pub source: Source,
    pub target: Target,
    pub revision: Option<String>,
}

/// A skipped input with enough context to investigate its attribution.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Diagnostic {
    pub source: Source,
    pub location: String,
    pub line: Option<usize>,
    pub value: String,
    pub message: String,
}

/// Failures reading or persisting static attribution.
#[non_exhaustive]
#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid repository-relative path: {0:?}")]
    InvalidPath(String),
    #[error("Git {command} failed: {message}")]
    Git { command: String, message: String },
    #[error("Git {0} returned an unexpected response")]
    GitOutput(&'static str),
    #[error("delivery boundary {0} is not an ancestor of HEAD")]
    InvalidBoundary(String),
    #[error("repository HEAD changed during indexing; retry reconciliation")]
    HeadChanged,
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("could not initialize the Rust grammar")]
    Grammar(#[from] tree_sitter::LanguageError),
    #[error("tree-sitter returned no parse")]
    Parse,
    #[error("trace database failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("trace records could not be serialized: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("trace worker failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

pub(crate) fn valid_handle(value: &str) -> bool {
    value.parse::<SpecHandle>().is_ok()
}
