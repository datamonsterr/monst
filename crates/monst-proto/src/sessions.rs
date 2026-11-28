//! Shared Monstrator session commands, context, and projections.

use std::{fmt, path::PathBuf, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::spec::{SpecHandle, SpecId};

/// A malformed session key.
#[derive(Debug, thiserror::Error)]
#[error("invalid session key {0:?}")]
pub struct InvalidSessionKey(String);

macro_rules! session_key {
    ($name:ident, $doc:literal, $validate:expr) => {
        #[doc = $doc]
        #[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            /// Return the validated wire representation.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = InvalidSessionKey;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                if ($validate)(value) {
                    Ok(Self(value.to_owned()))
                } else {
                    Err(InvalidSessionKey(value.to_owned()))
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidSessionKey;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                value.parse()
            }
        }
    };
}

fn slug(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

session_key!(ProjectKey, "A project slug in the local daemon.", slug);
session_key!(
    TaskKey,
    "The local key of an approved operational task.",
    |value: &str| { (1..=80).contains(&value.len()) && value.split('.').all(slug) }
);
session_key!(RunKey, "A durable identity for one staged session.", slug);
session_key!(
    RequestKey,
    "An idempotency key chosen by a command client.",
    slug
);
session_key!(
    AccountAlias,
    "The public, sanitized identifier of a provider account.",
    slug
);
session_key!(
    CommitId,
    "A full hexadecimal Git object ID.",
    |value: &str| {
        matches!(value.len(), 40 | 64)
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    }
);

/// Ranked context selected by the spec and trace adapters for the approved revision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RankedContext {
    /// Stable authored spec node identity.
    pub spec_id: SpecId,
    /// Source path or provenance label for the material.
    pub source: String,
    /// Reviewed excerpt or trace evidence.
    pub text: String,
}

/// The typed, immutable portion of a locally approved work item.
///
/// The project adapter imports this together with its approval. Session command clients
/// select the imported task by key and cannot supply this context.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TaskContext {
    /// Operational key used by scheduling, dependencies and controls.
    pub task: TaskKey,
    /// Stable E1 node identity of the approved task.
    pub spec_id: SpecId,
    /// Repository-relative E1 source at the approved revision.
    pub spec_path: PathBuf,
    /// Canonical handle at the approved revision, also used in Git trailers.
    pub handle: SpecHandle,
    /// Task title shown to operators.
    pub title: String,
    /// Source-approved commit containing the spec and its context.
    pub revision: CommitId,
    /// Approved task instruction.
    pub instruction: String,
    /// E1 criterion IDs associated with this task at the approved revision.
    #[serde(default)]
    pub criteria: Vec<SpecId>,
    /// E2 ranked spec and trace excerpts in priority order.
    #[serde(default)]
    pub ranked_context: Vec<RankedContext>,
    /// Repository-relative linked ADRs.
    #[serde(default)]
    pub adrs: Vec<PathBuf>,
    /// Repository-relative traced files reserved by this operation.
    #[serde(default)]
    pub traced_files: Vec<PathBuf>,
    /// Other imported tasks that must be integrated first.
    #[serde(default)]
    pub dependencies: Vec<TaskKey>,
}

/// Claimed status is separate from verification provided by a verifier.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Claim {
    /// The worker claims the step was completed.
    Complete,
    /// The worker attempted the step and claims it failed.
    Failed,
    /// The worker recorded a step in progress.
    InProgress,
}

/// One atomically recorded plan step and its durable Git snapshot.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Checkpoint {
    /// Human-readable emitted plan step.
    pub step: String,
    /// Linked approved criteria. Empty means no criterion link.
    pub criteria: Vec<SpecId>,
    /// Result claimed by the harness.
    pub claim: Claim,
    /// Snapshot commit available for recovery.
    pub snapshot: CommitId,
    /// Sequence of the checkpoint event.
    pub sequence: u64,
}

/// A project-visible decision about a shared interface or utility.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SessionDecision {
    /// Decision scope, such as an interface name.
    pub scope: String,
    /// Decision substance.
    pub summary: String,
    /// Applicable linked ADR, if one has been authored.
    pub adr: Option<PathBuf>,
}

/// A sanitized provider route.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Route {
    /// Provider account alias.
    pub account: AccountAlias,
    /// Claude model selected for this attempt.
    pub model: String,
}

/// Observed usage, with spend in US-dollar millionths.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Usage {
    /// Provider-reported input tokens.
    pub input_tokens: u64,
    /// Provider-reported output tokens.
    pub output_tokens: u64,
    /// Provider-reported spend.
    pub cost_microusd: u64,
}

/// Authorized account-pool projection.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AccountView {
    /// Account alias.
    pub account: AccountAlias,
    /// Availability configured by an account manager.
    pub available: bool,
    /// Unix epoch milliseconds before which the account is rate limited, if known.
    pub limited_until_ms: Option<u64>,
    /// Active sessions sharing this account.
    pub active: usize,
    /// Observed project usage on this account.
    pub usage: Usage,
}

/// Lifecycle of an approved worktree session.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SessionState {
    /// Waiting for dependencies, a traced-file reservation or an account.
    Queued,
    /// Creating the approved worktree or starting the worker.
    Starting,
    /// The worker is active.
    Running,
    /// A stop has been requested while a worker is active.
    PausePending,
    /// The operator requested cancellation and the worker is stopping.
    CancelPending,
    /// The worker is stopped and can be resumed.
    Paused,
    /// The session cannot continue automatically and has a recovery reason.
    RecoveryRequired,
    /// Completed worktree awaiting an integration attempt.
    MergeQueued,
    /// Rebasing and verifying against the target.
    Integrating,
    /// Integration is parked with an attributable reason.
    Parked,
    /// The integration target includes the run's work.
    Integrated,
    /// A start or worker attempt failed with its actual reason recorded.
    Failed,
    /// Cancellation was accepted and the worker has stopped.
    Cancelled,
}

/// The reason a run is blocked or needs intervention.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Blocker {
    /// Dependencies that have not reached integration.
    Dependencies {
        /// The unfinished dependency tasks.
        tasks: Vec<TaskKey>,
    },
    /// Concurrent runs have an overlapping trace reservation.
    TracedFiles {
        /// Runs holding the reservation.
        runs: Vec<RunKey>,
        /// Overlapping repository paths.
        files: Vec<PathBuf>,
    },
    /// No eligible route can proceed.
    Accounts {
        /// Why account selection could not continue.
        reason: String,
    },
    /// The worker can be recovered only following operator intervention.
    Recovery {
        /// The reason automatic recovery could not proceed.
        reason: String,
    },
    /// An integration gate failed.
    Integration {
        /// Rebase or verification failure.
        reason: String,
    },
    /// A local Git or harness call failed.
    Failure {
        /// Sanitized original error.
        reason: String,
    },
}

/// Identity and scope of one persisted event.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SessionEvent {
    /// Project whose authorized stream contains this event.
    pub project: ProjectKey,
    /// Run to which the event applies.
    pub run: RunKey,
    /// Operational task identity.
    pub task: TaskKey,
    /// Stable E1 authored task identity.
    pub spec_id: SpecId,
    /// Monotonically increasing sequence within the project.
    pub sequence: u64,
    /// Recorded UTC time in Unix epoch milliseconds.
    pub timestamp_ms: u64,
    /// Service or worker route that emitted the event.
    pub provenance: Provenance,
    /// Typed event data.
    pub kind: SessionEventKind,
}

/// Attributable source of a projected event.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Provenance {
    /// Monstrator's scheduler and integration service.
    Scheduler,
    /// The daemon accepted a local or scoped remote request.
    Operator,
    /// A provider worker emitted the event.
    Worker {
        /// The worker's sanitized route.
        route: Route,
    },
}

/// A run's ordered activity and evidence.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SessionEventKind {
    /// A persisted lifecycle or blocking reason changed.
    StateChanged {
        /// Current state.
        state: SessionState,
        /// Current reason, when one applies.
        blocker: Option<Blocker>,
    },
    /// A provider attempt was assigned.
    Routed {
        /// Previous route if this is a failover.
        previous: Option<Route>,
        /// Assigned route.
        route: Route,
        /// Durable commit selected for recovery when relevant.
        snapshot: Option<CommitId>,
    },
    /// A plan step and Git snapshot became durable together.
    Checkpoint {
        /// Durable checkpoint record.
        checkpoint: Checkpoint,
    },
    /// An emitted step could not become a durable recovery point.
    CheckpointRejected {
        /// Why the checkpoint was rejected.
        reason: String,
    },
    /// A decision was recorded in the project ledger.
    Decision {
        /// Decision payload.
        decision: SessionDecision,
    },
    /// Sanitized worker output.
    Output {
        /// Human-readable output.
        text: String,
    },
    /// Usage reported by a Claude turn.
    Usage {
        /// Usage delta reported by the harness.
        usage: Usage,
    },
    /// Rebase and checks prepared the exact commit for integration.
    IntegrationReady {
        /// Verified commit.
        commit: CommitId,
    },
    /// The active provider rejected the worker due to rate limits.
    RateLimited {
        /// Sanitized provider reason.
        reason: String,
        /// Earliest estimated retry time.
        until_ms: u64,
    },
}

/// Summary of an approved task for the live graph and list.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TaskSummary {
    /// Operational key.
    pub task: TaskKey,
    /// Stable authored task identity.
    pub spec_id: SpecId,
    /// Approved title.
    pub title: String,
    /// Approved source revision.
    pub revision: CommitId,
    /// Required prior tasks.
    pub dependencies: Vec<TaskKey>,
    /// Other tasks with overlapping trace paths.
    pub conflicts: Vec<TaskKey>,
}

/// The current bounded projection of one run.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SessionRun {
    /// Session identity.
    pub run: RunKey,
    /// Operational task identity.
    pub task: TaskKey,
    /// Stable E1 task ID.
    pub spec_id: SpecId,
    /// Approved task title.
    pub title: String,
    /// Source-approved revision.
    pub revision: CommitId,
    /// Current lifecycle.
    pub state: SessionState,
    /// Why the session cannot currently advance, when known.
    pub blocker: Option<Blocker>,
    /// Current or most recent worker route.
    pub route: Option<Route>,
    /// Usage reported over all attempts.
    pub usage: Usage,
    /// Durable checkpoint records.
    pub checkpoints: Vec<Checkpoint>,
    /// Verified criteria, unavailable until a verifier provides verdicts.
    pub verified_criteria: Option<u32>,
    /// A bounded tail of ordered run events.
    pub events: Vec<SessionEvent>,
    /// Current completed or durable checkpoint commit, when known.
    pub worktree_commit: Option<CommitId>,
}

/// Authoritative project view at a durable sequence.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SessionSnapshot {
    /// Project identity.
    pub project: ProjectKey,
    /// Last durable sequence in this view.
    pub sequence: u64,
    /// Last durable change time in Unix epoch milliseconds.
    pub timestamp_ms: u64,
    /// Approved task graph.
    pub tasks: Vec<TaskSummary>,
    /// Runs in this project.
    pub runs: Vec<SessionRun>,
    /// Sanitized account views permitted by project eligibility.
    pub accounts: Vec<AccountView>,
}

/// Typed HTTP command or its equivalent remote request.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum SessionCommand {
    /// Stage an imported, approved task.
    Start {
        /// Local approved task key.
        task: TaskKey,
    },
    /// Stop the current worker at its last durable snapshot.
    Pause {
        /// Selected session.
        run: RunKey,
    },
    /// Continue a paused session or retry a recoverable state.
    Resume {
        /// Selected session.
        run: RunKey,
    },
    /// Request cancellation.
    Cancel {
        /// Selected session.
        run: RunKey,
    },
    /// Revalidate and integrate the queued run.
    Integrate {
        /// Selected session.
        run: RunKey,
    },
}

/// Command submission. A retry must reuse both values.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CommandRequest {
    /// Client request identity.
    pub request_id: RequestKey,
    /// Command chosen by the operator.
    pub command: SessionCommand,
}

/// Reconciled command acceptance and the session's latest durable state.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CommandReceipt {
    /// Original request identity.
    pub request_id: RequestKey,
    /// Session targeted or created by the request.
    pub run: RunKey,
    /// Latest state of the targeted session.
    pub state: SessionState,
    /// Latest durable project sequence.
    pub sequence: u64,
}

/// The typed WebSocket wire contract.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SessionFrame {
    /// Authoritative state on subscribe and after any lag.
    Snapshot {
        /// Complete scoped snapshot.
        snapshot: SessionSnapshot,
    },
    /// One later durable change.
    Event {
        /// Project-scoped event.
        event: SessionEvent,
    },
}
