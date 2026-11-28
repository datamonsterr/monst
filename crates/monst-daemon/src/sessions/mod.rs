//! Local session execution, typed projection and transport boundary.

mod routes;
mod ui;

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use monst_harness::Claude;
pub use monst_orchestrator::AccountPolicy;
use monst_orchestrator::{Configuration, Orchestrator, Update};
use monst_plugin_host::{EventTopic, PluginEvent, PluginHost, ProjectId};
use monst_proto::sessions::{
    AccountAlias, CommandReceipt, CommandRequest, ProjectKey, RequestKey, RunKey, SessionEvent,
    SessionSnapshot, TaskKey,
};
use monst_proto::spec::SpecId;
use serde::{Deserialize, Serialize};
use tokio::{sync::Mutex, task::JoinHandle};
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalConfig {
    claude_executable: PathBuf,
    #[serde(default = "worker_timeout")]
    worker_timeout_seconds: u64,
    orchestrator: Configuration,
}

const fn worker_timeout() -> u64 {
    1800
}

/// Project authority already validated by the calling transport.
#[derive(Clone, Debug)]
pub struct SessionAccess {
    project: ProjectKey,
    operates: bool,
}

impl SessionAccess {
    /// Authority for reads on one project.
    #[must_use]
    pub fn read(project: ProjectKey) -> Self {
        Self {
            project,
            operates: false,
        }
    }

    /// Authority for commands and reads on one project.
    #[must_use]
    pub fn operate(project: ProjectKey) -> Self {
        Self {
            project,
            operates: true,
        }
    }

    /// Project bound to the grant.
    #[must_use]
    pub fn project(&self) -> &ProjectKey {
        &self.project
    }
}

/// Session runtime failure visible to an authorized caller.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SessionError {
    #[error("session operation is outside the caller's authority")]
    Forbidden,
    #[error("session runtime must use an explicit loopback listener")]
    NonLoopback,
    #[error("could not read local session configuration: {0}")]
    Read(#[from] std::io::Error),
    #[error("invalid local session configuration: {0}")]
    Config(#[from] serde_json::Error),
    #[error("local session config must name an absolute executable and nonzero deadline")]
    InvalidExecutable,
    #[error(transparent)]
    Orchestrator(#[from] monst_orchestrator::Error),
}

type Result<T> = std::result::Result<T, SessionError>;

#[derive(Serialize)]
struct PluginSubject {
    run: RunKey,
    task: TaskKey,
    spec_id: SpecId,
    sequence: u64,
}

/// Daemon-owned scheduler and shutdown boundary.
#[derive(Clone)]
pub struct SessionRuntime {
    orchestrator: Orchestrator,
    plugins: Arc<PluginHost>,
    task: Arc<Mutex<Option<JoinHandle<()>>>>,
    plugin_bridge: Arc<Mutex<Option<JoinHandle<()>>>>,
    closing: CancellationToken,
}

impl SessionRuntime {
    /// Read the operator-managed manifest and start Claude-backed scheduling.
    /// Dropping the future before success releases resources acquired during startup.
    ///
    /// # Errors
    /// Returns [`SessionError::Read`] or [`SessionError::Config`] if the manifest cannot be read
    /// or parsed, [`SessionError::InvalidExecutable`] if the executable is not absolute or the
    /// timeout is zero, or [`SessionError::Orchestrator`] if validation/state lock fails.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let config: LocalConfig = serde_json::from_slice(&tokio::fs::read(path).await?)?;
        if !config.claude_executable.is_absolute() || config.worker_timeout_seconds == 0 {
            return Err(SessionError::InvalidExecutable);
        }
        let harness = Arc::new(Claude::new(
            config.claude_executable,
            Duration::from_secs(config.worker_timeout_seconds),
        ));
        Self::from_harness(config.orchestrator, harness).await
    }

    /// Wire a harness implementation to the same daemon boundary.
    ///
    /// Dropping the future before success releases resources acquired during startup.
    ///
    /// # Errors
    /// Returns [`SessionError::Orchestrator`] if configuration validation or durable state lock
    /// acquisition fails.
    pub async fn from_harness(
        configuration: Configuration,
        harness: Arc<dyn monst_harness::Harness>,
    ) -> Result<Self> {
        let (orchestrator, task) = Orchestrator::open(configuration, harness).await?;
        let plugins = Arc::new(PluginHost::default());
        let closing = CancellationToken::new();
        let bridge = spawn_plugin_bridge(
            orchestrator.subscribe(),
            Arc::clone(&plugins),
            closing.clone(),
        );
        Ok(Self {
            orchestrator,
            plugins,
            task: Arc::new(Mutex::new(Some(task))),
            plugin_bridge: Arc::new(Mutex::new(Some(bridge))),
            closing,
        })
    }

    /// Access the daemon-owned extension host to register or inspect scoped plugins.
    #[must_use]
    pub fn plugins(&self) -> &PluginHost {
        &self.plugins
    }

    /// Mount local API and live-work UI routes. The supplied address must be the actual listener address.
    ///
    /// Serve the router using Axum's connect-info service for an additional peer check.
    /// Scoped network transports must authorize their own caller before invoking typed methods.
    ///
    /// # Errors
    /// Direct session routes can only be installed on a loopback interface.
    pub fn router(&self, listener: SocketAddr) -> Result<axum::Router> {
        if !listener.ip().is_loopback() {
            return Err(SessionError::NonLoopback);
        }
        Ok(routes::router(self.clone()))
    }

    /// Mount local session routes together with standalone shell assets for E5 verification.
    ///
    /// Integrated `monstd` binaries serving E2's shell assets should call [`Self::router`] instead.
    ///
    /// # Errors
    /// Direct session routes can only be installed on a loopback interface.
    pub fn standalone_router(&self, listener: SocketAddr) -> Result<axum::Router> {
        let base = self.router(listener)?;
        Ok(base.merge(ui::standalone_extras()))
    }

    /// Return the latest confirmed projection. Cancellation discards the response.
    ///
    /// # Errors
    /// Returns [`SessionError::Orchestrator`] if the project is unknown or shut down.
    pub async fn snapshot(&self, access: &SessionAccess) -> Result<SessionSnapshot> {
        Ok(self.orchestrator.snapshot(access.project.clone()).await?)
    }

    /// Submit a command on behalf of a validated operator.
    /// Accepted work continues if the connection is dropped.
    ///
    /// # Errors
    /// Returns [`SessionError::Forbidden`] if `access` lacks operate authority, or
    /// [`SessionError::Orchestrator`] on unknown targets or state conflicts.
    pub async fn command(
        &self,
        access: &SessionAccess,
        request: CommandRequest,
    ) -> Result<CommandReceipt> {
        if !access.operates {
            return Err(SessionError::Forbidden);
        }
        Ok(self
            .orchestrator
            .command(access.project.clone(), request)
            .await?)
    }

    /// Reconcile an operator's earlier request. Cancellation discards the response.
    ///
    /// # Errors
    /// Returns [`SessionError::Forbidden`] if `access` lacks operate authority, or
    /// [`SessionError::Orchestrator`] if the receipt is missing or the runtime is shut down.
    pub async fn receipt(&self, access: &SessionAccess, key: RequestKey) -> Result<CommandReceipt> {
        if !access.operates {
            return Err(SessionError::Forbidden);
        }
        Ok(self
            .orchestrator
            .receipt(access.project.clone(), key)
            .await?)
    }

    /// Return an ordered historical slice. Cancellation discards the response.
    ///
    /// # Errors
    /// Returns [`SessionError::Orchestrator`] if the project or run is unknown or shut down.
    pub async fn history(
        &self,
        access: &SessionAccess,
        run: RunKey,
        before: Option<u64>,
        limit: usize,
    ) -> Result<Vec<SessionEvent>> {
        Ok(self
            .orchestrator
            .history(access.project.clone(), run, before, limit)
            .await?)
    }

    /// Stop active workers, complete durable transitions and join the scheduler and plugin host.
    /// Calling this again continues to wait if an earlier caller dropped the future.
    pub async fn shutdown(&self) {
        self.closing.cancel();
        self.orchestrator.shutdown().await;
        let mut task = self.task.lock().await;
        if let Some(join) = task.as_mut() {
            let _ = join.await;
            *task = None;
        }
        let mut bridge = self.plugin_bridge.lock().await;
        if let Some(join) = bridge.as_mut() {
            let _ = join.await;
            *bridge = None;
        }
        self.plugins.shutdown().await;
    }

    async fn account_policy(&self, alias: AccountAlias, policy: AccountPolicy) -> Result<()> {
        Ok(self.orchestrator.account_policy(alias, policy).await?)
    }
}

fn spawn_plugin_bridge(
    mut receiver: tokio::sync::broadcast::Receiver<Update>,
    plugins: Arc<PluginHost>,
    closing: CancellationToken,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let update = tokio::select! {
                () = closing.cancelled() => break,
                item = receiver.recv() => item,
            };
            match update {
                Ok(Update::Event(event)) => {
                    if let Ok(project) = event.project.as_str().parse::<ProjectId>() {
                        let subject = PluginSubject {
                            run: event.run,
                            task: event.task,
                            spec_id: event.spec_id,
                            sequence: event.sequence,
                        };
                        if let Ok(envelope) = PluginEvent::new(
                            project,
                            EventTopic::Session,
                            &subject,
                            event.timestamp_ms,
                            &event.provenance,
                            &event.kind,
                        ) {
                            let _ = plugins.publish(envelope);
                        }
                    }
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}
