use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use monst_domain::spec::{SpecGraph, SpecIndex};
use monst_proto::spec::{SpecDetail, SpecId, SpecNode, SpecValueError};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{SqliteConnection, SqlitePool};

use crate::StoreError;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

struct DbNode {
    id: String,
    handle: String,
    kind: String,
    status: String,
    title: String,
    body: String,
    path: String,
    parent_id: Option<String>,
}

impl TryFrom<DbNode> for SpecNode {
    type Error = StoreError;

    fn try_from(row: DbNode) -> Result<Self, Self::Error> {
        let decode_error =
            |error: SpecValueError| StoreError::Index(format!("{}: {error}", row.id));
        Ok(Self {
            id: row.id.parse().map_err(decode_error)?,
            handle: row.handle.parse().map_err(decode_error)?,
            kind: row.kind.parse().map_err(decode_error)?,
            status: row.status.parse().map_err(decode_error)?,
            title: row.title,
            body: row.body,
            path: PathBuf::from(row.path),
            parent_id: row
                .parent_id
                .map(|id| id.parse())
                .transpose()
                .map_err(decode_error)?,
        })
    }
}

/// Durable SQLite graph and FTS projection. Its reads use the last committed snapshot.
#[derive(Clone, Debug)]
pub struct SqliteSpecStore {
    pool: SqlitePool,
}

impl SqliteSpecStore {
    /// Open or create a SQLite file in WAL mode and apply outstanding migrations.
    ///
    /// # Cancellation safety
    ///
    /// Dropping the future can leave a database file. A subsequent open resumes migrations.
    ///
    /// # Errors
    ///
    /// Returns a database or migration error if the file cannot be initialized.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(10));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        MIGRATOR.run(&pool).await?;
        Ok(Self { pool })
    }

    /// Reconcile the currently indexed graph and its FTS projection in one transaction.
    ///
    /// # Cancellation safety
    ///
    /// A cancellation before commit rolls back. Once commit starts, SQLite can
    /// publish the complete update even if the caller does not receive a result.
    ///
    /// # Errors
    ///
    /// Returns an index or SQLite error without committing a partial snapshot.
    pub async fn replace(&self, graph: &SpecGraph) -> Result<(), StoreError> {
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let previous = read_all(&mut tx).await?;
        let previous_ids: HashMap<_, _> = previous.iter().map(|node| (&node.id, node)).collect();

        for old in &previous {
            let id = old.id.as_str();
            match graph.get(&old.id) {
                None => {
                    sqlx::query!("DELETE FROM spec_nodes WHERE id = ?", id)
                        .execute(&mut *tx)
                        .await?;
                }
                // Release old names first, including when two nodes exchange handles.
                Some(new) if old.handle != new.handle => {
                    sqlx::query!("UPDATE spec_nodes SET handle = id WHERE id = ?", id)
                        .execute(&mut *tx)
                        .await?;
                }
                _ => {}
            }
        }
        for node in graph.nodes() {
            if previous_ids.get(&node.id) != Some(&node) {
                upsert(&mut tx, node).await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }

    /// List the indexed nodes in deterministic hierarchy order.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling the read leaves the database unchanged.
    ///
    /// # Errors
    ///
    /// Returns a SQLite error or an invalid persisted value.
    pub async fn list(&self) -> Result<Vec<SpecNode>, StoreError> {
        let mut conn = self.pool.acquire().await?;
        let mut nodes = read_all(&mut conn).await?;
        nodes.sort_by(|left, right| left.handle.cmp(&right.handle));
        Ok(nodes)
    }

    /// Resolve a handle or ULID and return its immediate parent and children.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling the read leaves the database unchanged.
    ///
    /// # Errors
    ///
    /// Returns an unknown-identity error, a SQLite error, or an invalid persisted value.
    pub async fn show(&self, identity: &str) -> Result<SpecDetail, StoreError> {
        let mut tx = self.pool.begin().await?;
        let node = find(&mut tx, identity).await?;
        let parent = match &node.parent_id {
            Some(id) => Some(find(&mut tx, id.as_str()).await?),
            None => None,
        };
        let id = node.id.as_str();
        let child_rows = sqlx::query_as!(
            DbNode,
            "SELECT id, handle, kind, status, title, body, path, parent_id FROM spec_nodes WHERE parent_id = ?",
            id
        ).fetch_all(&mut *tx).await?;
        let mut children = decode(child_rows)?;
        children.sort_by(|left, right| left.handle.cmp(&right.handle));
        tx.commit().await?;
        Ok(SpecDetail {
            node,
            parent,
            children,
        })
    }

    /// Search handles, titles and bodies for a literal FTS5 phrase.
    ///
    /// The phrase is tokenized by SQLite's Unicode61 tokenizer. Punctuation and
    /// quotes delimit words. Results rank by BM25 and break ties by handle and ULID.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling the read leaves the database unchanged.
    ///
    /// # Errors
    ///
    /// Requires at least one alphanumeric character and rejects NUL bytes.
    /// A SQLite error or invalid persisted value can also be returned.
    pub async fn search(&self, query: &str) -> Result<Vec<SpecNode>, StoreError> {
        if !query.chars().any(char::is_alphanumeric) || query.contains('\0') {
            return Err(StoreError::Query(
                "enter a phrase containing a letter or number and no NUL bytes",
            ));
        }
        let phrase = format!("\"{}\"", query.trim().replace('"', "\"\""));
        let rows = sqlx::query_as!(
            DbNode,
            "SELECT n.id, n.handle, n.kind, n.status, n.title, n.body, n.path, n.parent_id
             FROM spec_fts JOIN spec_nodes n ON n.rowid = spec_fts.rowid
             WHERE spec_fts MATCH ?
             ORDER BY bm25(spec_fts, 6.0, 3.0, 1.0), n.handle, n.id",
            phrase
        )
        .fetch_all(&self.pool)
        .await?;
        decode(rows)
    }
}

impl SpecIndex for SqliteSpecStore {
    type Error = StoreError;

    async fn replace(&self, graph: &SpecGraph) -> Result<(), Self::Error> {
        self.replace(graph).await
    }

    async fn list(&self) -> Result<Vec<SpecNode>, Self::Error> {
        self.list().await
    }

    async fn show(&self, identity: &str) -> Result<SpecDetail, Self::Error> {
        self.show(identity).await
    }

    async fn search(&self, query: &str) -> Result<Vec<SpecNode>, Self::Error> {
        self.search(query).await
    }
}

fn decode(rows: Vec<DbNode>) -> Result<Vec<SpecNode>, StoreError> {
    rows.into_iter().map(SpecNode::try_from).collect()
}

async fn read_all(connection: &mut SqliteConnection) -> Result<Vec<SpecNode>, StoreError> {
    let rows = sqlx::query_as!(
        DbNode,
        "SELECT id, handle, kind, status, title, body, path, parent_id FROM spec_nodes"
    )
    .fetch_all(connection)
    .await?;
    decode(rows)
}

async fn find(connection: &mut SqliteConnection, identity: &str) -> Result<SpecNode, StoreError> {
    let normalized_id = identity.parse::<SpecId>().ok();
    let id = normalized_id.as_ref().map(SpecId::as_str);
    let row = sqlx::query_as!(
        DbNode,
        "SELECT id, handle, kind, status, title, body, path, parent_id FROM spec_nodes WHERE id = ? OR handle = ?",
        id, identity
    ).fetch_optional(connection).await?;
    row.ok_or_else(|| StoreError::UnknownIdentity(identity.into()))?
        .try_into()
}

async fn upsert(connection: &mut SqliteConnection, node: &SpecNode) -> Result<(), StoreError> {
    let id = node.id.as_str();
    let handle = node.handle.as_str();
    let kind = node.kind.as_str();
    let status = node.status.as_str();
    let path = node.path.to_str().ok_or_else(|| {
        StoreError::Index(format!("{}: paths must be UTF-8", node.path.display()))
    })?;
    let parent = node.parent_id.as_ref().map(SpecId::as_str);
    sqlx::query!(
        "INSERT INTO spec_nodes (id, handle, kind, status, title, body, path, parent_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET handle = excluded.handle, kind = excluded.kind,
         status = excluded.status, title = excluded.title, body = excluded.body,
         path = excluded.path, parent_id = excluded.parent_id",
        id,
        handle,
        kind,
        status,
        node.title,
        node.body,
        path,
        parent
    )
    .execute(connection)
    .await?;
    Ok(())
}
