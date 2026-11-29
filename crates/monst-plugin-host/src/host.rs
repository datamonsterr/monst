use std::{
    collections::BTreeMap,
    future::{Future, pending, poll_fn},
    num::NonZeroU16,
    panic::AssertUnwindSafe,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use futures_util::FutureExt as _;
use tokio::{
    runtime::Handle,
    sync::{Semaphore, mpsc, oneshot},
    task::JoinSet,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use crate::{
    CONTRACT_VERSION, Error, JsonRpcProcess, Phase, PluginEvent, PluginId, PluginPolicy,
    RegisterRequest, Registration, WasiComponent, process::Process, wasi::ComponentInstance,
};

/// A built-in callback. A diagnostic is attributed to the registered plugin.
pub type PluginFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

/// Callbacks for a trusted built-in extension.
///
/// Callbacks must yield cooperatively and be safe to drop at any await point.
/// Blocking or CPU-intensive work belongs off the host runtime. Panics that
/// unwind are reported as a plugin failure.
pub trait BuiltinPlugin: Send + 'static {
    /// Accept the version offer and declare the plugin's requested access.
    fn register(&mut self, request: RegisterRequest) -> PluginFuture<'_, Registration>;

    /// Handle an authorized event. Returning success acknowledges delivery.
    fn on_event<'a>(&'a mut self, event: &'a PluginEvent) -> PluginFuture<'a, ()>;
}

/// Transport used by an extension to implement the registration contract.
#[non_exhaustive]
pub enum PluginAdapter {
    /// Trusted Rust module running inside the daemon process.
    Builtin(Box<dyn BuiltinPlugin>),
    /// Native child process using newline-delimited JSON-RPC over stdio.
    Process(JsonRpcProcess),
    /// Wasmtime component with a restricted `WASIp2` context.
    Wasi(WasiComponent),
}

impl PluginAdapter {
    async fn start(
        self,
        request: RegisterRequest,
        compilation_slots: Arc<Semaphore>,
    ) -> Result<(ActivePlugin, Registration), String> {
        match self {
            Self::Builtin(mut module) => {
                let registration = module.register(request).await?;
                Ok((ActivePlugin::Builtin(module), registration))
            }
            Self::Process(process) => {
                let (process, registration) = Process::start(process, request).await?;
                Ok((ActivePlugin::Process(Box::new(process)), registration))
            }
            Self::Wasi(component) => {
                let (component, registration) =
                    ComponentInstance::start(component, request, compilation_slots).await?;
                Ok((ActivePlugin::Wasi(Box::new(component)), registration))
            }
        }
    }
}

enum ActivePlugin {
    Builtin(Box<dyn BuiltinPlugin>),
    Process(Box<Process>),
    Wasi(Box<ComponentInstance>),
}

impl ActivePlugin {
    async fn deliver(&mut self, delivery: &Delivery) -> Result<(), String> {
        match self {
            Self::Builtin(module) => module.on_event(&delivery.event).await,
            Self::Process(process) => process.on_event(&delivery.encoded).await,
            Self::Wasi(component) => component.on_event(&delivery.encoded).await,
        }
    }

    async fn failure(&mut self) -> String {
        match self {
            Self::Process(process) => process.exit_reason().await,
            _ => pending().await,
        }
    }

    async fn stop(&mut self) {
        if let Self::Process(process) = self {
            process.stop().await;
        }
    }
}

/// Limits applied independently to registered extensions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HostLimits {
    /// Maximum number of tracked plugin identities.
    pub max_plugins: NonZeroU16,
    /// Number of events waiting for delivery per plugin.
    pub mailbox_capacity: NonZeroU16,
    /// Deadline for startup and registration.
    pub startup_timeout: Duration,
    /// Deadline for each event callback and for child process cleanup.
    pub event_timeout: Duration,
}

impl Default for HostLimits {
    fn default() -> Self {
        Self {
            max_plugins: NonZeroU16::MIN.saturating_add(63),
            mailbox_capacity: NonZeroU16::MIN.saturating_add(31),
            startup_timeout: Duration::from_secs(10),
            event_timeout: Duration::from_secs(2),
        }
    }
}

/// The current or most recent state of the identified extension.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum PluginStatus {
    /// The plugin is starting or negotiating registration.
    Starting,
    /// Registration passed validation and may receive matching events.
    Running(Arc<Registration>),
    /// This plugin stopped because of an attributable error.
    Failed(Error),
    /// The daemon cancelled the plugin without a transport error.
    Stopped,
}

/// Result of queueing one event across the active plugins.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PublishReport {
    /// The number of matching plugin mailboxes that accepted this event.
    pub enqueued: usize,
    /// Matching plugins that overflowed and skipped this event.
    pub full: Vec<PluginId>,
}

/// Owns extension registration, event dispatch, and shutdown independently of daemon sessions.
pub struct PluginHost {
    limits: HostLimits,
    state: Mutex<HostState>,
    stopping: CancellationToken,
    shutdown_waiter: tokio::sync::Mutex<()>,
    compilation_slots: Arc<Semaphore>,
}

#[derive(Default)]
struct HostState {
    plugins: BTreeMap<PluginId, PluginEntry>,
    workers: JoinSet<()>,
}

struct PluginEntry {
    status: Arc<Mutex<PluginStatus>>,
    mailbox: mpsc::Sender<Arc<Delivery>>,
}

struct Delivery {
    event: PluginEvent,
    encoded: String,
}

impl Default for PluginHost {
    fn default() -> Self {
        Self::new(HostLimits::default())
    }
}

impl PluginHost {
    /// Construct an empty host. Startup requires a Tokio runtime with I/O and time enabled.
    #[must_use]
    pub fn new(limits: HostLimits) -> Self {
        Self {
            limits,
            state: Mutex::default(),
            stopping: CancellationToken::new(),
            shutdown_waiter: tokio::sync::Mutex::new(()),
            compilation_slots: Arc::new(Semaphore::new(2)),
        }
    }

    /// Start a plugin and wait for its access declaration to pass validation.
    /// A stopped or failed identity can be registered again.
    ///
    /// Cancellation before the successful handshake stops the registration attempt.
    /// After the handshake, the host owns the plugin until failure or shutdown.
    ///
    /// # Errors
    ///
    /// Returns an error for an unavailable host, an active identity, or a plugin
    /// that cannot register under this policy.
    pub async fn register(
        &self,
        plugin: PluginId,
        adapter: PluginAdapter,
        policy: PluginPolicy,
    ) -> Result<Arc<Registration>, Error> {
        Handle::try_current().map_err(|_| Error::MissingRuntime)?;
        let (started, completion) = oneshot::channel();
        self.start_worker(&plugin, adapter, policy, started)?;
        completion.await.map_err(|_| {
            if self.stopping.is_cancelled() {
                Error::HostClosed
            } else {
                plugin_failed(&plugin, Phase::Registration, "worker stopped unexpectedly")
            }
        })?
    }

    /// Queue an event for each matching active extension without waiting for callbacks.
    /// A full queue drops this event for only the corresponding extension.
    ///
    /// # Errors
    ///
    /// Returns an error if the host is stopped or the encoded event exceeds 64 KiB.
    pub fn publish(&self, event: PluginEvent) -> Result<PublishReport, Error> {
        let encoded = event.encode()?;
        let delivery = Arc::new(Delivery { event, encoded });
        let mut report = PublishReport::default();
        let state = lock(&self.state);
        if self.stopping.is_cancelled() {
            return Err(Error::HostClosed);
        }
        for (plugin, entry) in &state.plugins {
            if let PluginStatus::Running(registration) = &*lock(&entry.status)
                && registration.matches(&delivery.event)
            {
                match entry.mailbox.try_send(Arc::clone(&delivery)) {
                    Ok(()) => report.enqueued += 1,
                    Err(mpsc::error::TrySendError::Full(_)) => report.full.push(plugin.clone()),
                    Err(mpsc::error::TrySendError::Closed(_)) => {}
                }
            }
        }
        Ok(report)
    }

    /// Inspect the latest status, including a failed registration or delivery.
    #[must_use]
    pub fn status(&self, plugin: &PluginId) -> Option<PluginStatus> {
        lock(&self.state)
            .plugins
            .get(plugin)
            .map(|entry| lock(&entry.status).clone())
    }

    /// Cancel all plugin work, discard queued events and join the dispatch workers.
    ///
    /// Cancellation of this call leaves shutdown signalled. A subsequent call
    /// can finish waiting for the remaining workers.
    pub async fn shutdown(&self) {
        {
            let _state = lock(&self.state);
            self.stopping.cancel();
        }
        let _waiter = self.shutdown_waiter.lock().await;
        while poll_fn(|context| lock(&self.state).workers.poll_join_next(context))
            .await
            .is_some()
        {}
    }

    fn start_worker(
        &self,
        plugin: &PluginId,
        adapter: PluginAdapter,
        policy: PluginPolicy,
        started: StartReply,
    ) -> Result<(), Error> {
        let mut state = lock(&self.state);
        if self.stopping.is_cancelled() {
            return Err(Error::HostClosed);
        }
        while state.workers.try_join_next().is_some() {}
        if let Some(entry) = state.plugins.get(plugin) {
            if matches!(
                *lock(&entry.status),
                PluginStatus::Starting | PluginStatus::Running(_)
            ) {
                return Err(Error::AlreadyRegistered(plugin.clone()));
            }
        } else if state.plugins.len() >= usize::from(self.limits.max_plugins.get()) {
            return Err(Error::HostFull);
        }
        let (mailbox, receiver) = mpsc::channel(usize::from(self.limits.mailbox_capacity.get()));
        let status = Arc::new(Mutex::new(PluginStatus::Starting));
        let worker = Worker {
            id: plugin.clone(),
            status: Arc::clone(&status),
            stopping: self.stopping.clone(),
            limits: self.limits,
        };
        state.workers.spawn(worker.run(
            adapter,
            policy,
            Arc::clone(&self.compilation_slots),
            started,
            receiver,
        ));
        state
            .plugins
            .insert(plugin.clone(), PluginEntry { status, mailbox });
        Ok(())
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        self.stopping.cancel();
    }
}

type StartReply = oneshot::Sender<Result<Arc<Registration>, Error>>;

struct Worker {
    id: PluginId,
    status: Arc<Mutex<PluginStatus>>,
    stopping: CancellationToken,
    limits: HostLimits,
}

impl Worker {
    async fn run(
        self,
        adapter: PluginAdapter,
        policy: PluginPolicy,
        compilation_slots: Arc<Semaphore>,
        mut started: StartReply,
        mut receiver: mpsc::Receiver<Arc<Delivery>>,
    ) {
        let request = RegisterRequest {
            contract_version: CONTRACT_VERSION,
        };
        let init = async { adapter.start(request, compilation_slots).await };
        let startup = tokio::select! {
            biased;
            () = self.stopping.cancelled() => None,
            () = started.closed() => None,
            result = self.call(Phase::Registration, self.limits.startup_timeout, init) => Some(result),
        };
        let (mut active, registration) = match startup {
            Some(Ok(started)) => started,
            Some(Err(error)) => {
                *lock(&self.status) = PluginStatus::Failed(error.clone());
                let _ = started.send(Err(error));
                return;
            }
            None => {
                *lock(&self.status) = PluginStatus::Stopped;
                return;
            }
        };

        if let Err(error) = registration.authorize(&self.id, &policy) {
            let _ = timeout(self.limits.event_timeout, active.stop()).await;
            *lock(&self.status) = PluginStatus::Failed(error.clone());
            let _ = started.send(Err(error));
            return;
        }
        let registration = Arc::new(registration);
        let accepted = {
            let mut status = lock(&self.status);
            let accepted = !self.stopping.is_cancelled()
                && started.send(Ok(Arc::clone(&registration))).is_ok();
            if accepted {
                *status = PluginStatus::Running(registration);
            }
            accepted
        };
        let error = if accepted {
            self.dispatch(&mut active, &mut receiver).await
        } else {
            None
        };
        receiver.close();
        let _ = timeout(self.limits.event_timeout, active.stop()).await;
        drop(active);
        *lock(&self.status) = error.map_or(PluginStatus::Stopped, PluginStatus::Failed);
    }

    async fn dispatch(
        &self,
        active: &mut ActivePlugin,
        receiver: &mut mpsc::Receiver<Arc<Delivery>>,
    ) -> Option<Error> {
        loop {
            let event = tokio::select! {
                biased;
                () = self.stopping.cancelled() => return None,
                reason = active.failure() => return Some(plugin_failed(&self.id, Phase::Delivery, reason)),
                event = receiver.recv() => event?,
            };
            let delivery = self.call(Phase::Delivery, self.limits.event_timeout, async {
                active.deliver(&event).await
            });
            tokio::select! {
                biased;
                () = self.stopping.cancelled() => return None,
                result = delivery => if let Err(error) = result { return Some(error); },
            }
        }
    }

    async fn call<T>(
        &self,
        phase: Phase,
        deadline: Duration,
        callback: impl Future<Output = Result<T, String>>,
    ) -> Result<T, Error> {
        match AssertUnwindSafe(timeout(deadline, callback))
            .catch_unwind()
            .await
        {
            Ok(Ok(result)) => result.map_err(|reason| plugin_failed(&self.id, phase, reason)),
            Ok(Err(_)) => Err(Error::Timeout {
                plugin: self.id.clone(),
                phase,
            }),
            Err(_) => Err(plugin_failed(&self.id, phase, "callback panicked")),
        }
    }
}

fn plugin_failed(plugin: &PluginId, phase: Phase, reason: impl Into<String>) -> Error {
    const MAX_DIAGNOSTIC: usize = 1024;
    let mut reason = reason.into();
    if reason.len() > MAX_DIAGNOSTIC {
        reason.truncate(reason.floor_char_boundary(MAX_DIAGNOSTIC));
    }
    Error::PluginFailed {
        plugin: plugin.clone(),
        phase,
        reason,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
