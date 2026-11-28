//! Durable orchestration of approved worktree sessions.

mod actor;
mod config;
mod git;
mod state;

pub use config::{
    AccountConfig, AccountPolicy, ApprovedTask, Configuration, IntegrationCheck, LocalApproval,
    ProjectConfig,
};

use std::sync::Arc;

use monst_harness::Harness;
use monst_proto::sessions::{
    AccountAlias, CommandReceipt, CommandRequest, ProjectKey, RequestKey, RunKey, SessionEvent,
    SessionSnapshot,
};
use tokio::{
    sync::{broadcast, mpsc, oneshot},
    task::JoinHandle,
};

use actor::Action;

type Result<T> = std::result::Result<T, Error>;

/// A runtime or command rejection, without any provider authentication material.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("invalid orchestration configuration: {0}")]
    Config(String),
    #[error("session resource not found")]
    NotFound,
    #[error("session command conflicts with current state: {0}")]
    Conflict(String),
    #[error("git operation failed: {0}")]
    Git(String),
    #[error("durable session state is unavailable: {0}")]
    State(String),
    #[error("orchestration is shutting down")]
    Closed,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// In-process notification that durable state changed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Update {
    Event(Box<SessionEvent>),
    AccountPolicy,
}

/// A cloneable client for a single owned scheduler actor.
#[derive(Clone)]
pub struct Orchestrator {
    actions: mpsc::Sender<Action>,
    updates: broadcast::Sender<Update>,
}

impl Orchestrator {
    /// Import the local approval manifest and start the scheduler.
    ///
    /// Cancellation before the actor starts releases the state lock after open completes.
    ///
    /// # Errors
    /// Returns [`Error::Config`] if the manifest or approvals fail validation against Git, or
    /// [`Error::State`] / [`Error::Io`] if the durable state directory cannot be locked or read.
    pub async fn open(
        configuration: Configuration,
        harness: Arc<dyn Harness>,
    ) -> Result<(Self, JoinHandle<()>)> {
        actor::open(configuration, harness).await
    }

    /// Subscribe before loading the authoritative snapshot.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Update> {
        self.updates.subscribe()
    }

    /// Return a scoped snapshot. Dropping the future discards only the response.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] if the project is unknown or [`Error::Closed`] after shutdown.
    pub async fn snapshot(&self, project: ProjectKey) -> Result<SessionSnapshot> {
        self.ask(|reply| Action::Snapshot(project, reply)).await
    }

    /// Submit a command. Once accepted by the actor, dropping the response does not undo it.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] for unknown targets, [`Error::Conflict`] for invalid state
    /// transitions or mismatched idempotency keys, or [`Error::State`] / [`Error::Closed`].
    pub async fn command(
        &self,
        project: ProjectKey,
        request: CommandRequest,
    ) -> Result<CommandReceipt> {
        self.ask(|reply| Action::Command(project, request, reply))
            .await
    }

    /// Reconcile an accepted command. Dropping the future discards only the response.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] if the project or request key does not exist, or
    /// [`Error::Closed`] after shutdown.
    pub async fn receipt(
        &self,
        project: ProjectKey,
        request: RequestKey,
    ) -> Result<CommandReceipt> {
        self.ask(|reply| Action::Receipt(project, request, reply))
            .await
    }

    /// Read up to 100 ordered historical events, strictly before a cursor when supplied.
    /// Dropping the future discards only the response.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] if the project or run is unknown, or [`Error::Closed`] after
    /// shutdown.
    pub async fn history(
        &self,
        project: ProjectKey,
        run: RunKey,
        before: Option<u64>,
        limit: usize,
    ) -> Result<Vec<SessionEvent>> {
        self.ask(|reply| Action::History(project, run, before, limit, reply))
            .await
    }

    /// Persist an authorized manager's availability and eligibility update.
    /// Once accepted by the actor, dropping the response does not undo it.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] if the account or any listed project is unknown, or
    /// [`Error::State`] / [`Error::Closed`] on persistence failure or shutdown.
    pub async fn account_policy(&self, alias: AccountAlias, policy: AccountPolicy) -> Result<()> {
        self.ask(|reply| Action::AccountPolicy(alias, policy, reply))
            .await
    }

    /// Stop accepting work and cancel active workers. Join the task returned by `open`
    /// to wait for recovery information to be persisted. Dropping this future after
    /// enqueueing shutdown does not stop shutdown.
    pub async fn shutdown(&self) {
        let _ = self.actions.send(Action::Shutdown).await;
    }

    async fn ask<T>(&self, action: impl FnOnce(oneshot::Sender<Result<T>>) -> Action) -> Result<T> {
        let (tx, rx) = oneshot::channel();
        self.actions
            .send(action(tx))
            .await
            .map_err(|_| Error::Closed)?;
        rx.await.map_err(|_| Error::Closed)?
    }
}
