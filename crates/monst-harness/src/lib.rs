//! Claude Code worker adapter and the scheduler's worker execution port.

mod claude;

pub use claude::Claude;

use std::{future::Future, path::PathBuf, pin::Pin};

use monst_proto::{
    sessions::{Claim, SessionDecision, Usage},
    spec::SpecId,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Local launch data. Account configuration paths stay inside the worker adapter.
pub struct WorkerLaunch {
    pub worktree: PathBuf,
    pub account_directory: PathBuf,
    pub model: String,
    pub tools: Vec<String>,
    pub prompt: String,
}

/// Typed worker observations delivered in order through a bounded channel.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum WorkerEvent {
    Ready,
    Output(String),
    Usage(Usage),
    Checkpoint {
        step: String,
        criteria: Vec<SpecId>,
        claim: Claim,
    },
    Decision(SessionDecision),
}

/// Terminal state of an individual worker attempt.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum WorkerOutcome {
    Complete,
    Stopped,
    RateLimited {
        reason: String,
        until_ms: Option<u64>,
    },
    Failed(String),
}

/// A harness setup or transport error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum HarnessError {
    #[error("{0}")]
    Transport(String),
}

/// Execution port shared by Claude and deterministic scheduler tests.
pub trait Harness: Send + Sync {
    /// Run a worker, applying backpressure as observations are recorded.
    ///
    /// Implementations must stop processes if this future is dropped. Cancellation via
    /// the token resolves once the worker process has stopped.
    fn execute(
        &self,
        launch: WorkerLaunch,
        events: mpsc::Sender<WorkerEvent>,
        stop: CancellationToken,
    ) -> Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send + '_>>;
}
