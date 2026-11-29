use std::{path::Path, time::Duration};

use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::{Diagnostic, Error, GitRepository, Link, RepoPath, SpecId, Symbol, scan_repository};

/// Persistent, rebuildable static trace data for one Git worktree.
#[derive(Clone, Debug)]
pub struct TraceStore {
    pool: SqlitePool,
}

impl TraceStore {
    /// Open and initialize a worktree trace database.
    ///
    /// Cancellation may leave the database file present. Initialization is safe to retry.
    ///
    /// # Errors
    ///
    /// Returns an error if SQLite cannot open the file or apply the schema.
    pub async fn open(path: &Path) -> Result<Self, Error> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(30));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        sqlx::raw_sql(include_str!("../schema/static-trace.sql"))
            .execute(&pool)
            .await?;
        Ok(Self { pool })
    }

    /// Reconcile current source and reachable attribution as one SQLite transaction.
    ///
    /// Cancellation before commit rolls back the database transaction. If cancelled while the
    /// blocking scan runs, that scan may finish but cannot publish its results. At commit, a
    /// cancelled caller may see either the previous or the fully reconciled snapshot on retry.
    ///
    /// # Errors
    ///
    /// Returns an error if the worktree cannot be scanned or SQLite cannot store the result.
    pub async fn reconcile(
        &self,
        repository: GitRepository,
        resolve: impl Fn(&str) -> Option<SpecId> + Send + 'static,
    ) -> Result<(), Error> {
        let mut transaction = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let snapshot =
            tokio::task::spawn_blocking(move || scan_repository(&repository, resolve)).await??;
        sqlx::raw_sql(
            "DELETE FROM trace_symbols; DELETE FROM trace_links; DELETE FROM trace_diagnostics;",
        )
        .execute(&mut *transaction)
        .await?;
        for symbol in snapshot.symbols {
            sqlx::query("INSERT INTO trace_symbols (path, payload) VALUES (?, ?)")
                .bind(symbol.path.as_str())
                .bind(serde_json::to_string(&symbol)?)
                .execute(&mut *transaction)
                .await?;
        }
        for link in snapshot.links {
            sqlx::query("INSERT INTO trace_links (spec_id, payload) VALUES (?, ?)")
                .bind(link.spec_id.as_str())
                .bind(serde_json::to_string(&link)?)
                .execute(&mut *transaction)
                .await?;
        }
        for diagnostic in snapshot.diagnostics {
            sqlx::query("INSERT INTO trace_diagnostics (payload) VALUES (?)")
                .bind(serde_json::to_string(&diagnostic)?)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Read a spec's links. A node without attributed evidence has an empty result.
    ///
    /// Cancelling this read has no effect on stored data.
    ///
    /// # Errors
    ///
    /// Returns an error for unavailable or invalid stored data.
    pub async fn links_for(&self, spec_id: &SpecId) -> Result<Vec<Link>, Error> {
        let payloads = sqlx::query_scalar::<_, String>(
            "SELECT payload FROM trace_links WHERE spec_id = ? ORDER BY payload",
        )
        .bind(spec_id.as_str())
        .fetch_all(&self.pool)
        .await?;
        let mut links = decode::<Link>(payloads)?;
        links.sort();
        Ok(links)
    }

    /// List indexed declarations in a current worktree file.
    ///
    /// Cancelling this read has no effect on stored data.
    ///
    /// # Errors
    ///
    /// Returns an error for unavailable or invalid stored data.
    pub async fn symbols_in(&self, path: &RepoPath) -> Result<Vec<Symbol>, Error> {
        let payloads = sqlx::query_scalar::<_, String>(
            "SELECT payload FROM trace_symbols WHERE path = ? ORDER BY payload",
        )
        .bind(path.as_str())
        .fetch_all(&self.pool)
        .await?;
        let mut symbols = decode::<Symbol>(payloads)?;
        symbols.sort_by(|left, right| {
            left.start_line
                .cmp(&right.start_line)
                .then(left.name.cmp(&right.name))
        });
        Ok(symbols)
    }

    /// List unresolved attribution inputs from the same scan.
    ///
    /// Cancelling this read has no effect on stored data.
    ///
    /// # Errors
    ///
    /// Returns an error for unavailable or invalid stored data.
    pub async fn diagnostics(&self) -> Result<Vec<Diagnostic>, Error> {
        let payloads = sqlx::query_scalar::<_, String>(
            "SELECT payload FROM trace_diagnostics ORDER BY payload",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut diagnostics = decode::<Diagnostic>(payloads)?;
        diagnostics.sort();
        Ok(diagnostics)
    }
}

fn decode<T: serde::de::DeserializeOwned>(payloads: Vec<String>) -> Result<Vec<T>, Error> {
    payloads
        .into_iter()
        .map(|payload| serde_json::from_str(&payload).map_err(Error::from))
        .collect()
}
