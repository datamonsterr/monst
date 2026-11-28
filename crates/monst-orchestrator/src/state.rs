use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::{BufReader, Write as _},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use monst_proto::sessions::{
    AccountAlias, AccountView, Blocker, CommandReceipt, CommandRequest, ProjectKey, Provenance,
    RequestKey, RunKey, SessionEvent, SessionEventKind, SessionRun, SessionSnapshot, SessionState,
    TaskKey, TaskSummary, Usage,
};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    config::{AccountPolicy, ApprovedTask, Configuration, ProjectConfig, traced_overlap},
    git::Prepared,
};

const EVENT_TAIL: usize = 32;
const CHECKPOINT_TAIL: usize = 32;

#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct State {
    pub projects: BTreeMap<ProjectKey, ProjectState>,
    pub policies: BTreeMap<AccountAlias, AccountPolicy>,
    pub limits: BTreeMap<AccountAlias, u64>,
    pub last_attempt: BTreeMap<AccountAlias, u64>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct ProjectState {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub approvals: BTreeMap<TaskKey, ApprovedTask>,
    pub runs: BTreeMap<RunKey, Run>,
    pub receipts: BTreeMap<RequestKey, Receipt>,
    pub usage: BTreeMap<AccountAlias, Usage>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Receipt {
    pub request: CommandRequest,
    pub run: RunKey,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Run {
    pub approved: ApprovedTask,
    pub view: SessionRun,
    pub order: u64,
    pub attempt: u32,
    pub failovers: u8,
    pub limited_accounts: BTreeSet<AccountAlias>,
    pub integration_requested: bool,
    pub prepared: Option<Prepared>,
}

impl ProjectState {
    pub(crate) fn record(
        &mut self,
        project: &ProjectKey,
        key: &RunKey,
        provenance: Provenance,
        kind: SessionEventKind,
    ) -> Result<SessionEvent> {
        let run = self.runs.get_mut(key).ok_or(Error::NotFound)?;
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| Error::State("event sequence exhausted".into()))?;
        self.timestamp_ms = now();
        let event = SessionEvent {
            project: project.clone(),
            run: key.clone(),
            task: run.view.task.clone(),
            spec_id: run.view.spec_id.clone(),
            sequence: self.sequence,
            timestamp_ms: self.timestamp_ms,
            provenance,
            kind,
        };
        run.view.events.push(event.clone());
        Ok(event)
    }

    pub(crate) fn receipt(&self, key: &RequestKey) -> Result<CommandReceipt> {
        let receipt = self.receipts.get(key).ok_or(Error::NotFound)?;
        let run = self.runs.get(&receipt.run).ok_or(Error::NotFound)?;
        Ok(CommandReceipt {
            request_id: key.clone(),
            run: receipt.run.clone(),
            state: run.view.state,
            sequence: self.sequence,
        })
    }

    pub(crate) fn transition(
        &mut self,
        project: &ProjectKey,
        run: &RunKey,
        state: SessionState,
        blocker: Option<Blocker>,
        provenance: Provenance,
    ) -> Result<Option<SessionEvent>> {
        let view = &mut self.runs.get_mut(run).ok_or(Error::NotFound)?.view;
        if view.state == state && view.blocker == blocker {
            return Ok(None);
        }
        view.state = state;
        view.blocker.clone_from(&blocker);
        self.record(
            project,
            run,
            provenance,
            SessionEventKind::StateChanged { state, blocker },
        )
        .map(Some)
    }
}

impl State {
    pub(crate) fn project(&self, project: &ProjectKey) -> Result<&ProjectState> {
        self.projects.get(project).ok_or(Error::NotFound)
    }

    pub(crate) fn project_mut(&mut self, project: &ProjectKey) -> Result<&mut ProjectState> {
        self.projects.get_mut(project).ok_or(Error::NotFound)
    }

    pub(crate) fn active(&self, account: &AccountAlias) -> usize {
        self.projects
            .values()
            .flat_map(|project| project.runs.values())
            .filter(|run| {
                worker_is_active(run.view.state)
                    && run
                        .view
                        .route
                        .as_ref()
                        .is_some_and(|route| &route.account == account)
            })
            .count()
    }

    pub(crate) fn snapshot(
        &self,
        config: &Configuration,
        project: &ProjectKey,
    ) -> Result<SessionSnapshot> {
        let state = self.project(project)?;
        let tasks = state
            .approvals
            .values()
            .map(|task| {
                let context = &task.context;
                TaskSummary {
                    task: context.task.clone(),
                    spec_id: context.spec_id.clone(),
                    title: context.title.clone(),
                    revision: context.revision.clone(),
                    dependencies: context.dependencies.clone(),
                    conflicts: state
                        .approvals
                        .values()
                        .filter(|other| {
                            other.context.task != context.task
                                && !traced_overlap(context, &other.context).is_empty()
                        })
                        .map(|other| other.context.task.clone())
                        .collect(),
                }
            })
            .collect();
        let mut ordered: Vec<_> = state.runs.values().collect();
        ordered.sort_by_key(|run| run.order);
        let runs = ordered
            .into_iter()
            .map(|run| {
                let view = &run.view;
                let mut projected = SessionRun {
                    events: view.events[view.events.len().saturating_sub(EVENT_TAIL)..].to_vec(),
                    checkpoints: view.checkpoints
                        [view.checkpoints.len().saturating_sub(CHECKPOINT_TAIL)..]
                        .to_vec(),
                    run: view.run.clone(),
                    task: view.task.clone(),
                    spec_id: view.spec_id.clone(),
                    title: view.title.clone(),
                    revision: view.revision.clone(),
                    state: view.state,
                    blocker: view.blocker.clone(),
                    route: view.route.clone(),
                    usage: view.usage,
                    verified_criteria: view.verified_criteria,
                    worktree_commit: view.worktree_commit.clone(),
                };
                if projected.worktree_commit.is_none() {
                    projected.worktree_commit = projected
                        .checkpoints
                        .last()
                        .map(|checkpoint| checkpoint.snapshot.clone());
                }
                projected
            })
            .collect();
        let accounts = config
            .accounts
            .iter()
            .filter_map(|account| {
                let policy = self.policies.get(&account.alias);
                let projects = policy.map_or(&account.projects, |policy| &policy.projects);
                projects.contains(project).then(|| AccountView {
                    account: account.alias.clone(),
                    available: policy.map_or(account.available, |policy| policy.available),
                    limited_until_ms: self
                        .limits
                        .get(&account.alias)
                        .copied()
                        .filter(|until| *until > now()),
                    active: state
                        .runs
                        .values()
                        .filter(|run| {
                            worker_is_active(run.view.state)
                                && run
                                    .view
                                    .route
                                    .as_ref()
                                    .is_some_and(|route| route.account == account.alias)
                        })
                        .count(),
                    usage: state.usage.get(&account.alias).copied().unwrap_or_default(),
                })
            })
            .collect();
        Ok(SessionSnapshot {
            project: project.clone(),
            sequence: state.sequence,
            timestamp_ms: state.timestamp_ms,
            tasks,
            runs,
            accounts,
        })
    }

    pub(crate) fn import_projects(&mut self, projects: &[ProjectConfig]) {
        for config in projects {
            let state = self.projects.entry(config.project.clone()).or_default();
            state.approvals = config
                .tasks
                .iter()
                .cloned()
                .map(|task| (task.context.task.clone(), task))
                .collect();
        }
    }
}

pub(crate) fn worker_is_active(state: SessionState) -> bool {
    matches!(
        state,
        SessionState::Starting
            | SessionState::Running
            | SessionState::PausePending
            | SessionState::CancelPending
    )
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}

pub(crate) fn add_usage(total: &mut Usage, delta: Usage) {
    total.input_tokens = total.input_tokens.saturating_add(delta.input_tokens);
    total.output_tokens = total.output_tokens.saturating_add(delta.output_tokens);
    total.cost_microusd = total.cost_microusd.saturating_add(delta.cost_microusd);
}

pub(crate) struct Database {
    root: PathBuf,
    _lock: File,
}

impl Database {
    pub(crate) fn open(root: &Path) -> Result<(Self, State)> {
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("lock"))?;
        lock.try_lock().map_err(|error| {
            Error::State(format!(
                "session state directory is already in use: {error}"
            ))
        })?;
        let db = Self {
            root: root.to_owned(),
            _lock: lock,
        };
        let state = match File::open(db.path()) {
            Ok(file) => serde_json::from_reader(BufReader::new(file))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
            Err(error) => return Err(error.into()),
        };
        Ok((db, state))
    }

    fn path(&self) -> PathBuf {
        self.root.join("sessions.json")
    }

    pub(crate) fn write(&self, state: &State) -> Result<()> {
        let mut temporary = tempfile::NamedTempFile::new_in(&self.root)?;
        serde_json::to_writer(temporary.as_file_mut(), state)?;
        temporary.as_file_mut().flush()?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(self.path())
            .map_err(|error| error.error)?;
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        Ok(())
    }
}
