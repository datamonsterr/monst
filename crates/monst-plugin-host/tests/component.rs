#![allow(clippy::panic, clippy::unwrap_used)]

use std::{sync::Arc, time::Duration};

use monst_plugin_host::{
    CONTRACT_VERSION, Capability, Error, EventTopic, Phase, PluginAdapter, PluginEvent, PluginHost,
    PluginId, PluginPolicy, PluginStatus, RegisterRequest, Registration, WasiComponent,
};
use serde_json::json;
use tokio::time::{sleep, timeout};

fn event(project: &str, topic: EventTopic) -> PluginEvent {
    PluginEvent::new(
        project.parse().unwrap(),
        topic,
        &json!({"run":"r-10", "spec_id":"evidence-24"}),
        1_723_150_986_333,
        &json!({"type":"scheduler"}),
        &json!({"step":10}),
    )
    .unwrap()
}

fn registration() -> Registration {
    Registration {
        contract_version: CONTRACT_VERSION,
        projects: ["alpha".parse().unwrap()].into(),
        capabilities: [Capability::EvidenceEvents].into(),
    }
}

fn policy() -> PluginPolicy {
    PluginPolicy {
        projects: ["alpha".parse().unwrap(), "beta".parse().unwrap()].into(),
        capabilities: [Capability::SessionEvents, Capability::EvidenceEvents].into(),
    }
}

fn component(expected: &PluginEvent, behavior: &str) -> PluginAdapter {
    fn wat_bytes(text: &str) -> String {
        use std::fmt::Write as _;
        let mut escaped = String::new();
        for byte in text.bytes() {
            write!(&mut escaped, "\\{byte:02x}").unwrap();
        }
        escaped
    }
    let event_wire = serde_json::to_string(expected).unwrap();
    let offer_wire = serde_json::to_string(&RegisterRequest {
        contract_version: CONTRACT_VERSION,
    })
    .unwrap();
    let registration_wire = serde_json::to_string(&registration()).unwrap();
    let source = include_str!("fixtures/plugin.wat")
        .replace("@REGISTRATION@", &wat_bytes(&registration_wire))
        .replace("@REGISTRATION_LEN@", &registration_wire.len().to_string())
        .replace("@OFFER@", &wat_bytes(&offer_wire))
        .replace("@OFFER_LEN@", &offer_wire.len().to_string())
        .replace("@EVENT@", &wat_bytes(&event_wire))
        .replace("@EVENT_LEN@", &event_wire.len().to_string())
        .replace("@EVENT_BODY@", behavior);
    PluginAdapter::Wasi(WasiComponent::new(Arc::<[u8]>::from(
        wat::parse_str(source).unwrap(),
    )))
}

async fn failure_reason(host: &PluginHost, id: &PluginId) -> String {
    let error = timeout(Duration::from_secs(3), async {
        loop {
            if let Some(PluginStatus::Failed(error)) = host.status(id) {
                break error;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let Error::PluginFailed {
        plugin,
        phase: Phase::Delivery,
        reason,
    } = error
    else {
        panic!("unexpected plugin failure: {error:?}");
    };
    assert_eq!(&plugin, id);
    reason
}

#[tokio::test]
async fn wasip2_component_registers_and_receives_exact_scoped_events() {
    let host = PluginHost::default();
    let id: PluginId = "component".parse().unwrap();
    let expected = event("alpha", EventTopic::Evidence);
    // The component returns successfully from its first matching, byte-checked
    // callback. A distinctive trap on its second matching callback proves ordering.
    let adapter = component(
        &expected,
        r"
      (global.set $events (i32.add (global.get $events) (i32.const 1)))
      (if (i32.eq (global.get $events) (i32.const 2))
        (then (drop (i32.div_s (i32.const 1) (i32.const 0)))))
    ",
    );
    assert_eq!(
        *host.register(id.clone(), adapter, policy()).await.unwrap(),
        registration()
    );
    assert_eq!(
        host.publish(event("beta", EventTopic::Evidence))
            .unwrap()
            .enqueued,
        0
    );
    assert_eq!(
        host.publish(event("alpha", EventTopic::Session))
            .unwrap()
            .enqueued,
        0
    );
    assert_eq!(host.publish(expected.clone()).unwrap().enqueued, 1);
    assert_eq!(host.publish(expected).unwrap().enqueued, 1);
    let reason = failure_reason(&host, &id).await;
    assert!(reason.contains("divide by zero"), "{reason}");
    host.shutdown().await;
}

#[tokio::test]
async fn wasip2_component_cannot_run_past_its_fuel_budget() {
    let host = PluginHost::default();
    let id: PluginId = "spinning".parse().unwrap();
    let expected = event("alpha", EventTopic::Evidence);
    let adapter = component(&expected, "(loop $spin (br $spin))");
    host.register(id.clone(), adapter, policy()).await.unwrap();
    assert_eq!(host.publish(expected).unwrap().enqueued, 1);
    let reason = failure_reason(&host, &id).await;
    assert!(reason.contains("fuel"), "{reason}");
    host.shutdown().await;
}
