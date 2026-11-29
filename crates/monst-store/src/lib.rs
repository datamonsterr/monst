//! Repository Markdown, the rebuildable SQLite index, and shared spec operations.

mod markdown;
mod project;
mod sqlite;

use std::io;
use std::path::{Path, PathBuf};

use monst_domain::spec::GraphError;
use monst_proto::spec::{SpecHandle, SpecId, SpecValueError};

pub use markdown::{parse_document, parse_documents};
pub use project::SpecProject;
pub use sqlite::SqliteSpecStore;

/// Failure to read, author or query a project's specs.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// A source file could not be read or written.
    #[error("{path}: {source}", path = .path.display())]
    Io {
        /// Affected path.
        path: PathBuf,
        /// Underlying file operation error.
        source: io::Error,
    },
    /// The Markdown or metadata is malformed.
    #[error("{path}: {message}", path = .path.display())]
    Source {
        /// Repository-relative source path.
        path: PathBuf,
        /// What to correct in the source.
        message: String,
    },
    /// An authored hierarchy invariant was violated.
    #[error(transparent)]
    Graph(#[from] GraphError),
    /// An input typed value could not be decoded.
    #[error(transparent)]
    Value(#[from] SpecValueError),
    /// No node matches the supplied handle or ULID.
    #[error("unknown spec {0:?}; check its handle or ULID")]
    UnknownIdentity(String),
    /// A requested authored change would be invalid or overwrite a file.
    #[error("{0}")]
    Create(String),
    /// Validated Markdown was durably written, but publishing to the SQLite index failed.
    #[error(
        "saved {handle} ({id}) at {path}, but failed to publish the spec index ({source}); run refresh or another spec query to recover",
        path = .path.display()
    )]
    PublishAfterSave {
        /// Saved node handle.
        handle: SpecHandle,
        /// Saved node ULID.
        id: SpecId,
        /// Repository-relative path of the saved Markdown source.
        path: PathBuf,
        /// Underlying SQLite publish failure.
        #[source]
        source: Box<StoreError>,
    },
    /// The literal search phrase cannot be searched.
    #[error("invalid spec search: {0}")]
    Query(&'static str),
    /// SQLite rejected an operation.
    #[error("spec index: {0}")]
    Database(#[from] sqlx::Error),
    /// SQLite migrations could not be applied.
    #[error("spec index migration: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    /// A persisted row does not contain a valid spec node.
    #[error("invalid spec index contents: {0}; rebuild the index from Markdown")]
    Index(String),
    /// A blocking filesystem operation failed to join.
    #[error("spec filesystem operation: {0}")]
    Join(#[from] tokio::task::JoinError),
}

fn io_error(path: &Path, source: io::Error) -> StoreError {
    StoreError::Io {
        path: path.to_owned(),
        source,
    }
}

fn source_error(path: &Path, message: impl Into<String>) -> StoreError {
    StoreError::Source {
        path: path.to_owned(),
        message: message.into(),
    }
}
