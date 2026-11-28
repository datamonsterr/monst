use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use monst_harness::{Harness, WorkerEvent, WorkerLaunch, WorkerOutcome};
use monst_proto::sessions::{
    AccountAlias, Blocker, Checkpoint, CommandReceipt, CommandRequest, CommitId, ProjectKey,
    Provenance, RequestKey, Route, RunKey, SessionCommand, SessionEvent, SessionEventKind,
    SessionRun, SessionSnapshot, SessionState, Usage,
};
use tokio::{
    sync::{broadcast, mpsc, oneshot},
    task::{JoinHandle, JoinSet},
};
use tokio_util::sync::CancellationToken;

use crate::{
    Error, Orchestrator, Result, Update,
    config::{self, AccountConfig, AccountPolicy, ApprovedTask, Configuration, ProjectConfig},
    git::{self, Prepared},
    state::{Database, ProjectState, Receipt, Run, State, add_usage, now, worker_is_active},
};

const MAX_RECOVERIES: u8 = 3;
const UNKNOWN_RESET_MS: u64 = 15 * 60 * 1000;

type Reply<T> = oneshot::Sender<Result<T>>;

pub(crate) enum Action {
    Snapshot(ProjectKey, Reply<SessionSnapshot>),
    Command(ProjectKey, CommandRequest, Reply<CommandReceipt>),
    Receipt(ProjectKey, RequestKey, Reply<CommandReceipt>),
    History(
        ProjectKey,
        RunKey,
        Option<u64>,
        usize,
        Reply<Vec<SessionEvent>>,
    ),
    AccountPolicy(AccountAlias, AccountPolicy, Reply<()>),
    Shutdown,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct JobKey {
    project: ProjectKey,
    run: RunKey,
}

struct WorkerJob {
    key: JobKey,
    worktree: PathBuf,
    project: ProjectConfig,
    revision: CommitId,
    attempt: u32,
    launch: WorkerLaunch,
}

struct IntegrationJob {
    key: JobKey,
    project: ProjectConfig,
    approved: ApprovedTask,
    path: PathBuf,
}

enum JobMessage {
    Worker(JobKey, WorkerEvent),
    Finished(JobKey, WorkerOutcome),
    Prepared(JobKey, Result<Prepared>),
    Integrated(JobKey, Result<()>),
}

struct Actor {
    configuration: Configuration,
    state: State,
    database: Arc<Database>,
    harness: Arc<dyn Harness>,
    updates: broadcast::Sender<Update>,
    actions: mpsc::Receiver<Action>,
    signals: mpsc::Sender<JobMessage>,
    messages: mpsc::Receiver<JobMessage>,
    jobs: JoinSet<()>,
    stops: BTreeMap<JobKey, CancellationToken>,
    closing: bool,
    storage_failed: bool,
}

pub(crate) async fn open(
    mut configuration: Configuration,
    harness: Arc<dyn Harness>,
) -> Result<(Orchestrator, JoinHandle<()>)> {
    let (configuration, database, state) = blocking(move || {
        configuration.validate()?;
        let (database, mut state) = Database::open(&configuration.state_directory)?;
        state.import_projects(&configuration.projects);
        reconcile(&mut state, &configuration)?;
        database.write(&state)?;
        Ok((configuration, database, state))
    })
    .await?;
    let (action_tx, actions) = mpsc::channel(64);
    let (signals, messages) = mpsc::channel(64);
    let (updates, _) = broadcast::channel(64);
    let actor = Actor {
        configuration,
        state,
        database: Arc::new(database),
        harness,
        updates: updates.clone(),
        actions,
        signals,
        messages,
        jobs: JoinSet::new(),
        stops: BTreeMap::new(),
        closing: false,
        storage_failed: false,
    };
    let runtime = Orchestrator {
        actions: action_tx,
        updates,
    };
    Ok((runtime, tokio::spawn(actor.run())))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Error::State(format!("blocking operation did not complete: {error}")))?
}

fn reconcile(state: &mut State, configuration: &Configuration) -> Result<()> {
    for (project_key, project) in &mut state.projects {
        let config = configuration
            .projects
            .iter()
            .find(|entry| &entry.project == project_key);
        let keys: Vec<_> = project.runs.keys().cloned().collect();
        for key in keys {
            let run = project.runs.get(&key).ok_or(Error::NotFound)?;
            let (state, blocker) = match run.view.state {
                SessionState::CancelPending => (SessionState::Cancelled, None),
                SessionState::PausePending => (SessionState::Paused, None),
                SessionState::Running | SessionState::Starting => (
                    SessionState::RecoveryRequired,
                    Some(recovery(
                        "daemon restarted during execution; resume from a durable checkpoint",
                    )),
                ),
                SessionState::Integrating => {
                    if let (Some(config), Some(prepared)) = (config, &run.prepared)
                        && git::was_integrated(config, prepared)
                    {
                        (SessionState::Integrated, None)
                    } else {
                        (
                            SessionState::Parked,
                            Some(integration(
                                "daemon restarted during integration; retry revalidation",
                            )),
                        )
                    }
                }
                _ => continue,
            };
            project.transition(project_key, &key, state, blocker, Provenance::Scheduler)?;
        }
    }
    Ok(())
}

impl Actor {
    async fn run(mut self) {
        let mut timer = tokio::time::interval(Duration::from_secs(1));
        loop {
            if self.closing && self.jobs.is_empty() && self.messages.is_empty() {
                break;
            }
            let result = tokio::select! {
                action = self.actions.recv(), if !self.closing => {
                    if let Some(action) = action {
                        self.action(action).await;
                    } else {
                        self.begin_shutdown();
                    }
                    Ok(())
                }
                Some(message) = self.messages.recv() => {
                    if self.storage_failed { Ok(()) } else { self.job_message(message).await }
                }
                Some(joined) = self.jobs.join_next(), if !self.jobs.is_empty() => {
                    joined.map_err(|error| Error::State(format!("orchestration job task failed: {error}")))
                }
                _ = timer.tick(), if !self.closing => Ok(()),
            };
            if let Err(error) = result {
                self.stop_after_error(&error);
            }
            if !self.closing
                && let Err(error) = self.schedule().await
            {
                self.stop_after_error(&error);
            }
        }
    }

    fn begin_shutdown(&mut self) {
        self.closing = true;
        self.actions.close();
        for token in self.stops.values() {
            token.cancel();
        }
    }

    fn stop_after_error(&mut self, error: &Error) {
        eprintln!("Monstrator stopped: {error}");
        self.storage_failed = true;
        self.begin_shutdown();
    }

    async fn action(&mut self, action: Action) {
        match action {
            Action::Snapshot(project, reply) => {
                let _ = reply.send(
                    self.has_project(&project)
                        .and_then(|()| self.state.snapshot(&self.configuration, &project)),
                );
            }
            Action::Command(project, request, reply) => {
                let result = self.command(&project, request).await;
                let _ = reply.send(result);
            }
            Action::Receipt(project, request, reply) => {
                let _ = reply.send(
                    self.has_project(&project)
                        .and_then(|()| self.state.project(&project)?.receipt(&request)),
                );
            }
            Action::History(project, run, before, limit, reply) => {
                let _ = reply.send(self.history(&project, &run, before, limit));
            }
            Action::AccountPolicy(alias, policy, reply) => {
                let result = self.account_policy(alias, policy).await;
                let _ = reply.send(result);
            }
            Action::Shutdown => self.begin_shutdown(),
        }
    }

    fn has_project(&self, key: &ProjectKey) -> Result<()> {
        self.configuration
            .projects
            .iter()
            .any(|project| &project.project == key)
            .then_some(())
            .ok_or(Error::NotFound)
    }

    fn history(
        &self,
        project: &ProjectKey,
        key: &RunKey,
        before: Option<u64>,
        limit: usize,
    ) -> Result<Vec<SessionEvent>> {
        self.has_project(project)?;
        let run = self
            .state
            .project(project)?
            .runs
            .get(key)
            .ok_or(Error::NotFound)?;
        let events = &run.view.events;
        let end = before.map_or(events.len(), |before| {
            events.partition_point(|event| event.sequence < before)
        });
        Ok(events[end.saturating_sub(limit.min(100))..end].to_vec())
    }

    async fn command(
        &mut self,
        project: &ProjectKey,
        request: CommandRequest,
    ) -> Result<CommandReceipt> {
        self.has_project(project)?;
        let current = self.state.project(project)?;
        if let Some(previous) = current.receipts.get(&request.request_id) {
            if previous.request != request {
                return Err(Error::Conflict(
                    "request ID already bound to a different command".into(),
                ));
            }
            return current.receipt(&request.request_id);
        }
        let mut next = self.state.clone();
        let record = next.project_mut(project)?;
        let (run, events, stop) = apply_command(project, record, &request.command)?;
        let request_id = request.request_id.clone();
        record.receipts.insert(
            request_id.clone(),
            Receipt {
                request,
                run: run.clone(),
            },
        );
        let response = record.receipt(&request_id)?;
        self.persist(next, events).await?;
        if stop
            && let Some(token) = self.stops.get(&JobKey {
                project: project.clone(),
                run,
            })
        {
            token.cancel();
        }
        Ok(response)
    }

    fn resume(
        project: &ProjectKey,
        record: &mut ProjectState,
        key: &RunKey,
    ) -> Result<Option<SessionEvent>> {
        let run = record.runs.get(key).ok_or(Error::NotFound)?;
        match run.view.state {
            SessionState::Paused | SessionState::RecoveryRequired => {}
            SessionState::Queued | SessionState::Starting | SessionState::Running => {
                return Ok(None);
            }
            state => {
                return Err(Error::Conflict(format!(
                    "cannot resume a session in {state:?}"
                )));
            }
        }
        let reason = if record.approvals.get(&run.view.task) != Some(&run.approved) {
            Some("the source approval or operating policy changed")
        } else if run.attempt != 0 && run.view.checkpoints.is_empty() {
            Some("no durable checkpoint is available; the previous worktree was preserved")
        } else if run.failovers >= MAX_RECOVERIES {
            Some("automatic account recovery limit reached; prior worktrees were preserved")
        } else {
            None
        };
        let (state, blocker) = reason.map_or((SessionState::Queued, None), |reason| {
            (SessionState::RecoveryRequired, Some(recovery(reason)))
        });
        record.transition(project, key, state, blocker, Provenance::Operator)
    }

    async fn account_policy(&mut self, alias: AccountAlias, policy: AccountPolicy) -> Result<()> {
        if !self
            .configuration
            .accounts
            .iter()
            .any(|account| account.alias == alias)
        {
            return Err(Error::NotFound);
        }
        for project in &policy.projects {
            self.has_project(project)?;
        }
        let mut next = self.state.clone();
        next.policies.insert(alias, policy);
        self.persist(next, Vec::new()).await?;
        let _ = self.updates.send(Update::AccountPolicy);
        Ok(())
    }

    async fn persist(&mut self, next: State, events: Vec<SessionEvent>) -> Result<()> {
        let database = Arc::clone(&self.database);
        let result = blocking(move || {
            database.write(&next)?;
            Ok(next)
        })
        .await;
        match result {
            Ok(next) => self.state = next,
            Err(error) => {
                self.stop_after_error(&error);
                return Err(error);
            }
        }
        for event in events {
            let _ = self.updates.send(Update::Event(Box::new(event)));
        }
        Ok(())
    }

    async fn schedule(&mut self) -> Result<()> {
        let mut next = self.state.clone();
        let mut events = Vec::new();
        let mut worker_jobs = Vec::new();
        let mut integration_job = None;
        let mut active = self.stops.len();
        for project in &self.configuration.projects {
            let project_key = &project.project;
            let record = next.project(project_key)?;
            let mut queue: Vec<_> = record
                .runs
                .values()
                .filter(|run| run.view.state == SessionState::Queued)
                .map(|run| (run.order, run.view.run.clone()))
                .collect();
            queue.sort_unstable();
            for (_, key) in queue {
                if let Some(job) = assign(
                    &self.configuration,
                    &mut next,
                    project,
                    &key,
                    active < self.configuration.parallelism,
                    &mut events,
                )? {
                    worker_jobs.push(job);
                    active += 1;
                }
            }
            let record = next.project_mut(project_key)?;
            if !record
                .runs
                .values()
                .any(|run| run.view.state == SessionState::Integrating)
                && integration_job.is_none()
            {
                integration_job = self.choose_integration(project, record, &mut events)?;
            }
        }
        if !events.is_empty() {
            self.persist(next, events).await?;
        }
        for job in worker_jobs {
            self.start_worker(job);
        }
        if let Some(job) = integration_job {
            self.start_integration(job);
        }
        Ok(())
    }

    fn choose_integration(
        &self,
        project: &ProjectConfig,
        record: &mut ProjectState,
        events: &mut Vec<SessionEvent>,
    ) -> Result<Option<IntegrationJob>> {
        let Some(run) = record
            .runs
            .values_mut()
            .filter(|run| run.view.state == SessionState::MergeQueued && run.integration_requested)
            .min_by_key(|run| run.order)
        else {
            return Ok(None);
        };
        let key = run.view.run.clone();
        run.integration_requested = false;
        run.prepared = None;
        let blocker = (record.approvals.get(&run.view.task) != Some(&run.approved))
            .then(|| integration("the source approval or integration policy changed"));
        if let Some(blocker) = blocker {
            events.extend(record.transition(
                &project.project,
                &key,
                SessionState::Parked,
                Some(blocker),
                Provenance::Scheduler,
            )?);
            return Ok(None);
        }
        let job = IntegrationJob {
            key: JobKey {
                project: project.project.clone(),
                run: key.clone(),
            },
            project: project.clone(),
            approved: run.approved.clone(),
            path: git::worktree_path(&self.configuration.worktree_directory, &key, run.attempt),
        };
        events.extend(record.transition(
            &project.project,
            &key,
            SessionState::Integrating,
            None,
            Provenance::Scheduler,
        )?);
        Ok(Some(job))
    }

    fn start_worker(&mut self, job: WorkerJob) {
        let token = CancellationToken::new();
        self.stops.insert(job.key.clone(), token.clone());
        self.jobs.spawn(run_worker(
            Arc::clone(&self.harness),
            self.signals.clone(),
            job,
            token,
        ));
    }

    fn start_integration(&mut self, job: IntegrationJob) {
        let signals = self.signals.clone();
        self.jobs.spawn(async move {
            let result = prepare_integration(job.project, job.approved, job.path).await;
            let _ = signals.send(JobMessage::Prepared(job.key, result)).await;
        });
    }

    async fn job_message(&mut self, message: JobMessage) -> Result<()> {
        match message {
            JobMessage::Worker(key, event) => self.worker_event(&key, event).await,
            JobMessage::Finished(key, outcome) => {
                self.stops.remove(&key);
                self.worker_finished(&key, outcome).await
            }
            JobMessage::Prepared(key, result) => self.integration_prepared(key, result).await,
            JobMessage::Integrated(key, result) => self.integration_result(&key, result).await,
        }
    }

    async fn worker_event(&mut self, key: &JobKey, event: WorkerEvent) -> Result<()> {
        let mut next = self.state.clone();
        let project = next.project_mut(&key.project)?;
        let run = project.runs.get(&key.run).ok_or(Error::NotFound)?;
        let route = run.view.route.clone().ok_or(Error::NotFound)?;
        let provenance = Provenance::Worker {
            route: route.clone(),
        };
        let kind = match event {
            WorkerEvent::Ready if run.view.state == SessionState::Starting => {
                let events = project.transition(
                    &key.project,
                    &key.run,
                    SessionState::Running,
                    None,
                    provenance,
                )?;
                return self.persist(next, events.into_iter().collect()).await;
            }
            WorkerEvent::Output(text) => SessionEventKind::Output {
                text: clip(&text, 2048),
            },
            WorkerEvent::Usage(usage) => {
                let run = project.runs.get_mut(&key.run).ok_or(Error::NotFound)?;
                add_usage(&mut run.view.usage, usage);
                add_usage(project.usage.entry(route.account).or_default(), usage);
                SessionEventKind::Usage { usage }
            }
            WorkerEvent::Checkpoint {
                step,
                criteria,
                claim,
            } => {
                let reason = if step.trim().is_empty() {
                    Some("plan step is missing".to_owned())
                } else if criteria
                    .iter()
                    .any(|id| !run.approved.context.criteria.contains(id))
                {
                    Some("plan step references a criterion outside the approved task".to_owned())
                } else {
                    None
                };
                if let Some(reason) = reason {
                    SessionEventKind::CheckpointRejected { reason }
                } else {
                    match self
                        .snapshot_worktree(key, run, "Monstrator checkpoint")
                        .await
                    {
                        Ok(snapshot) => {
                            let checkpoint = Checkpoint {
                                step: clip(&step, 512),
                                criteria,
                                claim,
                                snapshot,
                                sequence: project.sequence.saturating_add(1),
                            };
                            let run = project.runs.get_mut(&key.run).ok_or(Error::NotFound)?;
                            run.view.checkpoints.push(checkpoint.clone());
                            SessionEventKind::Checkpoint { checkpoint }
                        }
                        Err(error) => SessionEventKind::CheckpointRejected {
                            reason: error.to_string(),
                        },
                    }
                }
            }
            WorkerEvent::Decision(mut decision) => {
                if decision.scope.trim().is_empty()
                    || decision.summary.trim().is_empty()
                    || decision
                        .adr
                        .as_ref()
                        .is_some_and(|adr| !run.approved.context.adrs.contains(adr))
                {
                    SessionEventKind::Output { text: "decision.record rejected: missing details or ADR outside approved context".into() }
                } else {
                    decision.scope = clip(&decision.scope, 120);
                    decision.summary = clip(&decision.summary, 1024);
                    SessionEventKind::Decision { decision }
                }
            }
            _ => return Ok(()),
        };
        let event = project.record(&key.project, &key.run, provenance, kind)?;
        self.persist(next, vec![event]).await
    }

    async fn snapshot_worktree(
        &self,
        key: &JobKey,
        run: &Run,
        label: &'static str,
    ) -> Result<CommitId> {
        let path = git::worktree_path(
            &self.configuration.worktree_directory,
            &key.run,
            run.attempt,
        );
        let handle = run.approved.context.handle.clone();
        blocking(move || git::snapshot(&path, &handle, label)).await
    }

    async fn worker_finished(&mut self, key: &JobKey, outcome: WorkerOutcome) -> Result<()> {
        let mut next = self.state.clone();
        let project = next.project_mut(&key.project)?;
        let run = project.runs.get(&key.run).ok_or(Error::NotFound)?;
        let mut events = Vec::new();
        let (state, blocker) = match (run.view.state, outcome) {
            (SessionState::CancelPending, _) => (SessionState::Cancelled, None),
            (SessionState::PausePending, _) => (SessionState::Paused, None),
            (_, WorkerOutcome::Complete) => match self
                .snapshot_worktree(key, run, "Complete approved Monstrator task")
                .await
            {
                Ok(commit) => {
                    project
                        .runs
                        .get_mut(&key.run)
                        .ok_or(Error::NotFound)?
                        .view
                        .worktree_commit = Some(commit);
                    (SessionState::MergeQueued, None)
                }
                Err(error) => (SessionState::Failed, Some(failure(error.to_string()))),
            },
            (_, WorkerOutcome::RateLimited { reason, until_ms }) => {
                let route = run.view.route.clone().ok_or(Error::NotFound)?;
                let until_ms = until_ms
                    .filter(|time| *time > now())
                    .unwrap_or_else(|| now().saturating_add(UNKNOWN_RESET_MS));
                let run = project.runs.get_mut(&key.run).ok_or(Error::NotFound)?;
                run.limited_accounts.insert(route.account.clone());
                let recovery_state = if run.view.checkpoints.is_empty() {
                    (
                        SessionState::RecoveryRequired,
                        Some(recovery(
                            "rate limited before any durable checkpoint; prior worktree preserved",
                        )),
                    )
                } else if run.failovers >= MAX_RECOVERIES {
                    (
                        SessionState::RecoveryRequired,
                        Some(recovery(
                            "account recovery limit reached; prior worktrees preserved",
                        )),
                    )
                } else {
                    (SessionState::Queued, None)
                };
                events.push(project.record(
                    &key.project,
                    &key.run,
                    Provenance::Worker {
                        route: route.clone(),
                    },
                    SessionEventKind::RateLimited {
                        reason: clip(&reason, 1024),
                        until_ms,
                    },
                )?);
                next.limits
                    .entry(route.account)
                    .and_modify(|time| *time = (*time).max(until_ms))
                    .or_insert(until_ms);
                recovery_state
            }
            (_, WorkerOutcome::Stopped) => (
                SessionState::RecoveryRequired,
                Some(recovery("worker stopped; previous worktree preserved")),
            ),
            (_, WorkerOutcome::Failed(reason)) => {
                (SessionState::Failed, Some(failure(clip(&reason, 2048))))
            }
            _ => (
                SessionState::Failed,
                Some(failure("unknown worker outcome")),
            ),
        };
        events.extend(next.project_mut(&key.project)?.transition(
            &key.project,
            &key.run,
            state,
            blocker,
            Provenance::Scheduler,
        )?);
        self.persist(next, events).await
    }

    async fn integration_prepared(&mut self, key: JobKey, result: Result<Prepared>) -> Result<()> {
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => return self.integration_result(&key, Err(error)).await,
        };
        let project = self
            .configuration
            .projects
            .iter()
            .find(|project| project.project == key.project)
            .cloned()
            .ok_or(Error::NotFound)?;
        let mut next = self.state.clone();
        let state = next.project_mut(&key.project)?;
        let run = state.runs.get_mut(&key.run).ok_or(Error::NotFound)?;
        run.prepared = Some(prepared.clone());
        run.view.worktree_commit = Some(prepared.commit.clone());
        let event = state.record(
            &key.project,
            &key.run,
            Provenance::Scheduler,
            SessionEventKind::IntegrationReady {
                commit: prepared.commit.clone(),
            },
        )?;
        self.persist(next, vec![event]).await?;
        let signals = self.signals.clone();
        self.jobs.spawn(async move {
            let result = blocking(move || git::fast_forward(&project, &prepared)).await;
            let _ = signals.send(JobMessage::Integrated(key, result)).await;
        });
        Ok(())
    }

    async fn integration_result(&mut self, key: &JobKey, result: Result<()>) -> Result<()> {
        let mut next = self.state.clone();
        let (state, blocker) = match result {
            Ok(()) => (SessionState::Integrated, None),
            Err(error) => (SessionState::Parked, Some(integration(error.to_string()))),
        };
        let events = next.project_mut(&key.project)?.transition(
            &key.project,
            &key.run,
            state,
            blocker,
            Provenance::Scheduler,
        )?;
        self.persist(next, events.into_iter().collect()).await
    }
}

fn stage(project: &mut ProjectState, approved: ApprovedTask) -> Result<RunKey> {
    let key: RunKey = ulid::Ulid::generate()
        .to_string()
        .parse()
        .map_err(|_| Error::State("could not generate a valid session ID".into()))?;
    let ctx = &approved.context;
    let view = SessionRun {
        run: key.clone(),
        task: ctx.task.clone(),
        spec_id: ctx.spec_id.clone(),
        title: ctx.title.clone(),
        revision: ctx.revision.clone(),
        state: SessionState::Queued,
        blocker: None,
        route: None,
        usage: Usage::default(),
        checkpoints: Vec::new(),
        verified_criteria: None,
        events: Vec::new(),
        worktree_commit: None,
    };
    let run = Run {
        approved,
        view,
        order: project.sequence,
        attempt: 0,
        failovers: 0,
        limited_accounts: BTreeSet::new(),
        integration_requested: false,
        prepared: None,
    };
    project.runs.insert(key.clone(), run);
    Ok(key)
}

fn run_state(project: &ProjectState, run: &RunKey) -> Result<SessionState> {
    project
        .runs
        .get(run)
        .map(|run| run.view.state)
        .ok_or(Error::NotFound)
}

fn apply_command(
    project: &ProjectKey,
    record: &mut ProjectState,
    command: &SessionCommand,
) -> Result<(RunKey, Vec<SessionEvent>, bool)> {
    let mut events = Vec::new();
    let mut stop = false;
    let run = match command {
        SessionCommand::Start { task } => start_task(project, record, task, &mut events)?,
        SessionCommand::Pause { run } => {
            stop = pause_run(project, record, run, &mut events)?;
            run.clone()
        }
        SessionCommand::Resume { run } => {
            events.extend(Actor::resume(project, record, run)?);
            run.clone()
        }
        SessionCommand::Cancel { run } => {
            stop = cancel_run(project, record, run, &mut events)?;
            run.clone()
        }
        SessionCommand::Integrate { run } => {
            integrate_run(project, record, run, &mut events)?;
            run.clone()
        }
        _ => return Err(Error::Conflict("unsupported session command".into())),
    };
    Ok((run, events, stop))
}

fn start_task(
    project: &ProjectKey,
    record: &mut ProjectState,
    task: &monst_proto::sessions::TaskKey,
    events: &mut Vec<SessionEvent>,
) -> Result<RunKey> {
    let approved = record.approvals.get(task).cloned().ok_or(Error::NotFound)?;
    if let Some(existing) = record.runs.values().find(|run| {
        run.approved == approved
            && !matches!(
                run.view.state,
                SessionState::Failed | SessionState::Cancelled
            )
    }) {
        return Ok(existing.view.run.clone());
    }
    let run = stage(record, approved)?;
    events.push(record.record(
        project,
        &run,
        Provenance::Operator,
        SessionEventKind::StateChanged {
            state: SessionState::Queued,
            blocker: None,
        },
    )?);
    Ok(run)
}

fn pause_run(
    project: &ProjectKey,
    record: &mut ProjectState,
    run: &RunKey,
    events: &mut Vec<SessionEvent>,
) -> Result<bool> {
    let state = run_state(record, run)?;
    match state {
        SessionState::Starting | SessionState::Running => {
            events.extend(record.transition(
                project,
                run,
                SessionState::PausePending,
                None,
                Provenance::Operator,
            )?);
            Ok(true)
        }
        SessionState::Queued => {
            events.extend(record.transition(
                project,
                run,
                SessionState::Paused,
                None,
                Provenance::Operator,
            )?);
            Ok(false)
        }
        SessionState::PausePending | SessionState::Paused => Ok(false),
        _ => Err(Error::Conflict(format!(
            "cannot pause a session in {state:?}"
        ))),
    }
}

fn cancel_run(
    project: &ProjectKey,
    record: &mut ProjectState,
    run: &RunKey,
    events: &mut Vec<SessionEvent>,
) -> Result<bool> {
    let state = run_state(record, run)?;
    match state {
        SessionState::Integrated | SessionState::Integrating => Err(Error::Conflict(format!(
            "cannot cancel a session in {state:?}"
        ))),
        SessionState::CancelPending | SessionState::Cancelled => Ok(false),
        state if worker_is_active(state) => {
            events.extend(record.transition(
                project,
                run,
                SessionState::CancelPending,
                None,
                Provenance::Operator,
            )?);
            Ok(true)
        }
        _ => {
            events.extend(record.transition(
                project,
                run,
                SessionState::Cancelled,
                None,
                Provenance::Operator,
            )?);
            Ok(false)
        }
    }
}

fn integrate_run(
    project: &ProjectKey,
    record: &mut ProjectState,
    run: &RunKey,
    events: &mut Vec<SessionEvent>,
) -> Result<()> {
    let previous = record.runs.get_mut(run).ok_or(Error::NotFound)?;
    match previous.view.state {
        SessionState::MergeQueued | SessionState::Parked => {
            previous.integration_requested = true;
            events.extend(record.transition(
                project,
                run,
                SessionState::MergeQueued,
                None,
                Provenance::Operator,
            )?);
            Ok(())
        }
        SessionState::Integrating | SessionState::Integrated => Ok(()),
        state => Err(Error::Conflict(format!(
            "cannot integrate a session in {state:?}"
        ))),
    }
}

fn assign(
    configuration: &Configuration,
    next: &mut State,
    project: &ProjectConfig,
    key: &RunKey,
    worker_slot: bool,
    events: &mut Vec<SessionEvent>,
) -> Result<Option<WorkerJob>> {
    let project_key = &project.project;
    let record = next.project(project_key)?;
    let run = record.runs.get(key).ok_or(Error::NotFound)?;
    let policy_changed = record.approvals.get(&run.view.task) != Some(&run.approved);
    let blocker = if policy_changed {
        Some(recovery("the source approval or operating policy changed"))
    } else {
        scheduling_blocker(record, run)
    };
    if let Some(blocker) = blocker {
        let state = if policy_changed {
            SessionState::RecoveryRequired
        } else {
            SessionState::Queued
        };
        events.extend(next.project_mut(project_key)?.transition(
            project_key,
            key,
            state,
            Some(blocker),
            Provenance::Scheduler,
        )?);
        return Ok(None);
    }
    if !worker_slot {
        return Ok(None);
    }
    let Some(account) = select_account(configuration, next, project_key, run).cloned() else {
        let is_failover = !run.limited_accounts.is_empty();
        let state = if is_failover {
            SessionState::RecoveryRequired
        } else {
            SessionState::Queued
        };
        let reason = if is_failover {
            "no eligible replacement account is available under the current project policy"
        } else {
            "waiting for an eligible account with capacity"
        };
        events.extend(next.project_mut(project_key)?.transition(
            project_key,
            key,
            state,
            Some(Blocker::Accounts {
                reason: reason.into(),
            }),
            Provenance::Scheduler,
        )?);
        return Ok(None);
    };
    prepare_worker_job(configuration, next, project, key, &account, events).map(Some)
}

fn prepare_worker_job(
    configuration: &Configuration,
    next: &mut State,
    project: &ProjectConfig,
    key: &RunKey,
    account: &AccountConfig,
    events: &mut Vec<SessionEvent>,
) -> Result<WorkerJob> {
    let project_key = &project.project;
    let record = next.project(project_key)?;
    let run = record.runs.get(key).ok_or(Error::NotFound)?;
    let route = Route {
        account: account.alias.clone(),
        model: account.model.clone(),
    };
    let recovery_commit = run
        .view
        .checkpoints
        .last()
        .map(|checkpoint| checkpoint.snapshot.clone());
    let revision = recovery_commit
        .clone()
        .unwrap_or_else(|| run.approved.context.revision.clone());
    let launch = WorkerLaunch {
        worktree: PathBuf::new(),
        account_directory: account.directory.clone(),
        model: account.model.clone(),
        tools: run.approved.tools.clone(),
        prompt: launch_prompt(run, record, recovery_commit.as_ref()),
    };
    let previous = run.view.route.clone();
    let auto_failover = previous
        .as_ref()
        .is_some_and(|route| run.limited_accounts.contains(&route.account));
    next.last_attempt.insert(account.alias.clone(), now());
    let record = next.project_mut(project_key)?;
    let run = record.runs.get_mut(key).ok_or(Error::NotFound)?;
    run.attempt = run
        .attempt
        .checked_add(1)
        .ok_or_else(|| Error::State("attempt sequence exhausted".into()))?;
    if auto_failover {
        run.failovers = run.failovers.saturating_add(1);
    }
    run.view.route = Some(route.clone());
    let attempt = run.attempt;
    events.push(record.record(
        project_key,
        key,
        Provenance::Scheduler,
        SessionEventKind::Routed {
            previous,
            route,
            snapshot: recovery_commit,
        },
    )?);
    events.extend(record.transition(
        project_key,
        key,
        SessionState::Starting,
        None,
        Provenance::Scheduler,
    )?);
    Ok(WorkerJob {
        key: JobKey {
            project: project_key.clone(),
            run: key.clone(),
        },
        worktree: configuration.worktree_directory.clone(),
        project: project.clone(),
        revision,
        attempt,
        launch,
    })
}

fn scheduling_blocker(project: &ProjectState, run: &Run) -> Option<Blocker> {
    let tasks: Vec<_> = run
        .approved
        .context
        .dependencies
        .iter()
        .filter(|task| {
            !project.runs.values().any(|other| {
                &other.view.task == *task
                    && other.view.state == SessionState::Integrated
                    && project.approvals.get(*task) == Some(&other.approved)
            })
        })
        .cloned()
        .collect();
    if !tasks.is_empty() {
        return Some(Blocker::Dependencies { tasks });
    }
    let mut runs = Vec::new();
    let mut files = BTreeSet::new();
    for other in project.runs.values().filter(|other| {
        other.view.run != run.view.run
            && (worker_is_active(other.view.state)
                || matches!(
                    other.view.state,
                    SessionState::Paused
                        | SessionState::RecoveryRequired
                        | SessionState::MergeQueued
                        | SessionState::Integrating
                        | SessionState::Parked
                ))
    }) {
        let overlaps = config::traced_overlap(&run.approved.context, &other.approved.context);
        if !overlaps.is_empty() {
            runs.push(other.view.run.clone());
            files.extend(overlaps);
        }
    }
    (!runs.is_empty()).then(|| Blocker::TracedFiles {
        runs,
        files: files.into_iter().collect(),
    })
}

fn select_account<'a>(
    config: &'a Configuration,
    state: &State,
    project: &ProjectKey,
    run: &Run,
) -> Option<&'a AccountConfig> {
    let time = now();
    config
        .accounts
        .iter()
        .filter(|account| {
            let policy = state.policies.get(&account.alias);
            policy.map_or(account.available, |policy| policy.available)
                && policy
                    .map_or(&account.projects, |policy| &policy.projects)
                    .contains(project)
                && !run.limited_accounts.contains(&account.alias)
                && state
                    .limits
                    .get(&account.alias)
                    .is_none_or(|until| *until <= time)
                && state.active(&account.alias) < account.capacity
        })
        .min_by(|left, right| {
            right
                .headroom_percent
                .unwrap_or(50)
                .cmp(&left.headroom_percent.unwrap_or(50))
                .then_with(|| state.active(&left.alias).cmp(&state.active(&right.alias)))
                .then_with(|| right.priority.cmp(&left.priority))
                .then_with(|| {
                    state
                        .last_attempt
                        .get(&left.alias)
                        .cmp(&state.last_attempt.get(&right.alias))
                })
                .then_with(|| left.alias.cmp(&right.alias))
        })
}

fn launch_prompt(run: &Run, project: &ProjectState, snapshot: Option<&CommitId>) -> String {
    use std::fmt::Write as _;
    let approved = &run.approved;
    let ctx = &approved.context;
    let mut prompt = format!(
        "Implement approved task {} ({}) at source revision {}.\n{}\n",
        ctx.handle, ctx.spec_id, ctx.revision, ctx.instruction,
    );
    if let Some(snapshot) = snapshot {
        let _ = writeln!(
            prompt,
            "Resume from durable snapshot {snapshot}. Inspect its existing work before continuing."
        );
    }
    let _ = writeln!(
        prompt,
        "\nApproved criteria: {}",
        ctx.criteria
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    for item in &ctx.ranked_context {
        let _ = writeln!(
            prompt,
            "\nRanked evidence {} ({}):\n{}",
            item.spec_id, item.source, item.text
        );
    }
    for adr in &ctx.adrs {
        let _ = writeln!(prompt, "Linked ADR: {}", adr.display());
    }
    let mut decisions: Vec<_> = project
        .runs
        .values()
        .flat_map(|run| &run.view.events)
        .filter_map(|event| match &event.kind {
            SessionEventKind::Decision { decision } => {
                Some((event.sequence, &event.task, decision))
            }
            _ => None,
        })
        .collect();
    decisions.sort_unstable_by_key(|(sequence, task, decision)| {
        (
            *task != &ctx.task
                && decision
                    .adr
                    .as_ref()
                    .is_none_or(|adr| !ctx.adrs.contains(adr)),
            std::cmp::Reverse(*sequence),
        )
    });
    for (_, task, decision) in decisions.into_iter().take(24) {
        let _ = writeln!(
            prompt,
            "Prior decision from {task} about {}: {}",
            decision.scope, decision.summary
        );
    }
    prompt.push_str("\nAfter each completed plan step, emit a plain line starting with MONST followed by JSON: \
        MONST {\"operation\":\"plan.step\",\"step\":\"summary\",\"criteria\":[\"approved ULID\"],\"claim\":\"complete\"}. \
        Use an empty criteria array if there are no links. A shared decision uses \
        MONST {\"operation\":\"decision.record\",\"scope\":\"interface or utility\",\"summary\":\"decision\",\"adr\":null}. \
        Keep these records free of authentication material.");
    prompt
}

async fn run_worker(
    harness: Arc<dyn Harness>,
    signals: mpsc::Sender<JobMessage>,
    mut job: WorkerJob,
    token: CancellationToken,
) {
    let key = job.key.clone();
    let worktree_key = key.run.clone();
    let worktree = blocking(move || {
        git::prepare_worktree(
            &job.project,
            &job.worktree,
            &worktree_key,
            job.attempt,
            &job.revision,
        )
    })
    .await;
    let outcome = match worktree {
        Ok(worktree) => {
            job.launch.worktree = worktree;
            pump_worker(&*harness, job.launch, &signals, &key, token).await
        }
        Err(error) => WorkerOutcome::Failed(error.to_string()),
    };
    let _ = signals.send(JobMessage::Finished(key, outcome)).await;
}

async fn pump_worker(
    harness: &dyn Harness,
    launch: WorkerLaunch,
    signals: &mpsc::Sender<JobMessage>,
    key: &JobKey,
    token: CancellationToken,
) -> WorkerOutcome {
    let (sender, mut receiver) = mpsc::channel(16);
    let mut execution = harness.execute(launch, sender, token);
    loop {
        tokio::select! {
            result = &mut execution => {
                drop(execution);
                while let Ok(event) = receiver.try_recv() {
                    if signals.send(JobMessage::Worker(key.clone(), event)).await.is_err() {
                        return WorkerOutcome::Stopped;
                    }
                }
                return result.unwrap_or_else(|error| WorkerOutcome::Failed(error.to_string()));
            }
            Some(event) = receiver.recv() => {
                if signals.send(JobMessage::Worker(key.clone(), event)).await.is_err() {
                    return WorkerOutcome::Stopped;
                }
            }
        }
    }
}

async fn prepare_integration(
    project: ProjectConfig,
    approved: ApprovedTask,
    path: PathBuf,
) -> Result<Prepared> {
    let checkout = path.clone();
    let approval = approved.clone();
    let prepared = blocking(move || git::rebase(&project, &approval, &checkout)).await?;
    git::checks(&approved, &path).await?;
    let verification = prepared.clone();
    blocking(move || git::verify_worktree(&path, &verification)).await?;
    Ok(prepared)
}

fn clip(text: &str, max: usize) -> String {
    text[..text.floor_char_boundary(max)].to_owned()
}

fn recovery(reason: impl Into<String>) -> Blocker {
    Blocker::Recovery {
        reason: reason.into(),
    }
}
fn integration(reason: impl Into<String>) -> Blocker {
    Blocker::Integration {
        reason: reason.into(),
    }
}
fn failure(reason: impl Into<String>) -> Blocker {
    Blocker::Failure {
        reason: reason.into(),
    }
}
