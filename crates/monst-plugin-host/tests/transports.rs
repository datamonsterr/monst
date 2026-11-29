#![allow(clippy::unwrap_used)]

use std::{future::pending, num::NonZeroU16, path::Path, time::Duration};

use monst_plugin_host::{
    BuiltinPlugin, CONTRACT_VERSION, Capability, Error, EventTopic, HostLimits, JsonRpcProcess,
    Phase, PluginAdapter, PluginEvent, PluginFuture, PluginHost, PluginId, PluginPolicy,
    PluginStatus, RegisterRequest, Registration,
};
use serde_json::json;
use tokio::{
    sync::mpsc,
    time::{sleep, timeout},
};

struct Builtin {
    registration: Registration,
    observed: mpsc::UnboundedSender<PluginEvent>,
    stall: bool,
}

impl BuiltinPlugin for Builtin {
    fn register(&mut self, request: RegisterRequest) -> PluginFuture<'_, Registration> {
        assert_eq!(request.contract_version, CONTRACT_VERSION);
        Box::pin(async { Ok(self.registration.clone()) })
    }

    fn on_event<'a>(&'a mut self, event: &'a PluginEvent) -> PluginFuture<'a, ()> {
        Box::pin(async move {
            self.observed
                .send(event.clone())
                .map_err(|error| error.to_string())?;
            if self.stall { pending().await } else { Ok(()) }
        })
    }
}

fn builtin(
    registration: Registration,
    stall: bool,
) -> (PluginAdapter, mpsc::UnboundedReceiver<PluginEvent>) {
    let (observed, receiver) = mpsc::unbounded_channel();
    (
        PluginAdapter::Builtin(Box::new(Builtin {
            registration,
            observed,
            stall,
        })),
        receiver,
    )
}

fn events_for(project: &str) -> Registration {
    Registration {
        contract_version: CONTRACT_VERSION,
        projects: [project.parse().unwrap()].into(),
        capabilities: [Capability::SessionEvents].into(),
    }
}

fn policy() -> PluginPolicy {
    PluginPolicy {
        projects: ["alpha".parse().unwrap(), "beta".parse().unwrap()].into(),
        capabilities: [Capability::SessionEvents, Capability::EvidenceEvents].into(),
    }
}

fn event(project: &str, topic: EventTopic) -> PluginEvent {
    PluginEvent::new(
        project.parse().unwrap(),
        topic,
        &json!({"run":"run-1","spec_id":"evidence-24", "sequence":3}),
        1_724_000_000_333,
        &json!({"type":"worker", "route":"managed"}),
        &json!({"type":"checkpoint", "value":42}),
    )
    .unwrap()
}

async fn observed(receiver: &mut mpsc::UnboundedReceiver<PluginEvent>) -> PluginEvent {
    timeout(Duration::from_secs(3), receiver.recv())
        .await
        .unwrap()
        .unwrap()
}

async fn wait_for_failure(host: &PluginHost, plugin: &PluginId) -> Error {
    timeout(Duration::from_secs(3), async {
        loop {
            if let Some(PluginStatus::Failed(error)) = host.status(plugin) {
                return error;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn builtin_registration_checks_declared_scope_capabilities_and_version() {
    let host = PluginHost::default();
    let id: PluginId = "builtin".parse().unwrap();
    let good = events_for("alpha");
    let mut incompatible = good.clone();
    incompatible.contract_version += 1;
    let (plugin, _events) = builtin(incompatible, false);
    let error = host
        .register(id.clone(), plugin, policy())
        .await
        .unwrap_err();
    assert_eq!(
        error,
        Error::VersionMismatch {
            plugin: id.clone(),
            requested: CONTRACT_VERSION + 1,
            supported: CONTRACT_VERSION,
        }
    );
    assert_eq!(host.status(&id), Some(PluginStatus::Failed(error)));

    let (plugin, _events) = builtin(events_for("private"), false);
    let error = host
        .register(id.clone(), plugin, policy())
        .await
        .unwrap_err();
    assert_eq!(
        error,
        Error::ProjectDenied {
            plugin: id.clone(),
            project: "private".parse().unwrap()
        }
    );

    let (plugin, _events) = builtin(good.clone(), false);
    let mut denied = policy();
    denied.capabilities.remove(&Capability::SessionEvents);
    let error = host.register(id.clone(), plugin, denied).await.unwrap_err();
    assert_eq!(
        error,
        Error::CapabilityDenied {
            plugin: id.clone(),
            capability: Capability::SessionEvents,
        }
    );

    let (plugin, mut events) = builtin(good.clone(), false);
    assert_eq!(
        *host.register(id.clone(), plugin, policy()).await.unwrap(),
        good
    );
    assert_eq!(
        host.publish(event("beta", EventTopic::Session))
            .unwrap()
            .enqueued,
        0
    );
    assert_eq!(
        host.publish(event("alpha", EventTopic::Evidence))
            .unwrap()
            .enqueued,
        0
    );
    let expected = event("alpha", EventTopic::Session);
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 1);
    assert_eq!(observed(&mut events).await, expected);
    host.shutdown().await;
    assert_eq!(host.status(&id), Some(PluginStatus::Stopped));
    assert_eq!(host.publish(expected).unwrap_err(), Error::HostClosed);
}

#[tokio::test]
async fn saturated_and_timed_out_builtin_leave_other_mailboxes_available() {
    let host = PluginHost::new(HostLimits {
        mailbox_capacity: NonZeroU16::MIN,
        event_timeout: Duration::from_millis(250),
        ..HostLimits::default()
    });
    let slow: PluginId = "slow".parse().unwrap();
    let fast: PluginId = "fast".parse().unwrap();
    let (plugin, mut stalled) = builtin(events_for("alpha"), true);
    host.register(slow.clone(), plugin, policy()).await.unwrap();
    let (plugin, mut responsive) = builtin(events_for("alpha"), false);
    host.register(fast, plugin, policy()).await.unwrap();
    let expected = event("alpha", EventTopic::Session);
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 2);
    assert_eq!(observed(&mut stalled).await, expected);
    assert_eq!(observed(&mut responsive).await, expected);
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 2);
    assert_eq!(observed(&mut responsive).await, expected);
    let overflow = host.publish(expected.clone()).unwrap();
    assert_eq!(overflow.enqueued, 1);
    assert_eq!(overflow.full, std::slice::from_ref(&slow));
    assert_eq!(observed(&mut responsive).await, expected);
    assert_eq!(
        wait_for_failure(&host, &slow).await,
        Error::Timeout {
            plugin: slow,
            phase: Phase::Delivery
        }
    );
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 1);
    assert_eq!(observed(&mut responsive).await, expected);
    host.shutdown().await;
}

fn process(mode: &str, log: &Path) -> PluginAdapter {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/plugin.py");
    PluginAdapter::Process(
        JsonRpcProcess::new("python3")
            .arg(script)
            .arg(mode)
            .arg(log),
    )
}

#[tokio::test]
async fn json_rpc_subprocess_registers_and_receives_only_its_projection() {
    let host = PluginHost::default();
    let id: PluginId = "json-rpc".parse().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("events");
    assert_eq!(
        *host
            .register(id.clone(), process("normal", &log), policy())
            .await
            .unwrap(),
        events_for("alpha")
    );
    assert_eq!(
        host.publish(event("beta", EventTopic::Session))
            .unwrap()
            .enqueued,
        0
    );
    assert_eq!(
        host.publish(event("alpha", EventTopic::Evidence))
            .unwrap()
            .enqueued,
        0
    );
    let expected = event("alpha", EventTopic::Session);
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 1);
    let observed = timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(text) = std::fs::read_to_string(&log)
                && text.ends_with('\n')
            {
                break text;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        serde_json::from_str::<PluginEvent>(&observed).unwrap(),
        expected
    );
    host.shutdown().await;
    assert_eq!(host.status(&id), Some(PluginStatus::Stopped));
}

#[tokio::test]
async fn json_rpc_subprocess_crash_and_deadline_are_attributed() {
    let host = PluginHost::new(HostLimits {
        startup_timeout: Duration::from_secs(2),
        event_timeout: Duration::from_millis(200),
        ..HostLimits::default()
    });
    let (plugin, mut events) = builtin(events_for("alpha"), false);
    host.register("healthy".parse().unwrap(), plugin, policy())
        .await
        .unwrap();
    let crash: PluginId = "crash".parse().unwrap();
    let hang: PluginId = "hang".parse().unwrap();
    host.register(
        crash.clone(),
        process("crash", Path::new("unused")),
        policy(),
    )
    .await
    .unwrap();
    host.register(
        hang.clone(),
        process("hang-event", Path::new("unused")),
        policy(),
    )
    .await
    .unwrap();
    let expected = event("alpha", EventTopic::Session);
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 3);
    assert_eq!(observed(&mut events).await, expected);
    assert!(
        matches!(wait_for_failure(&host, &crash).await, Error::PluginFailed {
        plugin, phase: Phase::Delivery, ..
    } if plugin == crash)
    );
    assert_eq!(
        wait_for_failure(&host, &hang).await,
        Error::Timeout {
            plugin: hang,
            phase: Phase::Delivery
        }
    );
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 1);
    assert_eq!(observed(&mut events).await, expected);
    host.shutdown().await;
}

#[tokio::test]
async fn json_rpc_registration_bounds_response_frames_and_can_be_cancelled() {
    let host = PluginHost::default();
    let large: PluginId = "large".parse().unwrap();
    let error = host
        .register(
            large.clone(),
            process("large-response", Path::new("unused")),
            policy(),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(error, Error::PluginFailed { plugin, phase: Phase::Registration, reason }
        if plugin == large && reason.contains("frame size limit"))
    );

    let hang: PluginId = "starting".parse().unwrap();
    let registration = host.register(
        hang.clone(),
        process("hang-start", Path::new("unused")),
        policy(),
    );
    tokio::pin!(registration);
    tokio::select! {
        () = sleep(Duration::from_millis(40)) => {},
        result = &mut registration => panic!("registration completed instead of waiting: {result:?}"),
    }
    timeout(Duration::from_secs(1), host.shutdown())
        .await
        .unwrap();
    assert_eq!(registration.await.unwrap_err(), Error::HostClosed);
    assert_eq!(host.status(&hang), Some(PluginStatus::Stopped));
}
