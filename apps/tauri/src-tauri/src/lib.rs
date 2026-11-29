use std::time::{SystemTime, UNIX_EPOCH};

use monst_net::{
    EndpointAddr, InvitationCode,
    remote::{
        ErrorCode, Outcome, OutcomeState, Pairing, Preferences, ProjectId, Request, Response,
        Snapshot, Target, TargetId, TargetKind,
    },
    transport::Client,
};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_notification::NotificationExt;

mod state;

use state::{Link, Native};

type Result<T> = std::result::Result<T, Failure>;

#[derive(Serialize)]
struct Failure {
    code: &'static str,
    message: &'static str,
}

impl Failure {
    fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    fn storage() -> Self {
        Self::new(
            "storage",
            "This device could not update its protected data.",
        )
    }

    fn protocol() -> Self {
        Self::new(
            "protocol",
            "The response from the daemon could not be confirmed.",
        )
    }
}

#[tauri::command]
fn remote_state(app: AppHandle, native: State<'_, Native>) -> Result<Value> {
    if native.locked() {
        return Ok(json!({"locked":true,"biometric_available":biometric_available(&app)}));
    }
    let saved = native.read()?;
    let pairing = saved.pairing.as_ref();
    Ok(json!({
        "daemon_id": pairing.map(|pairing| pairing.daemon.id.to_string()),
        "device_id": pairing.map(|pairing| pairing.device.id.as_str()),
        "role": pairing.map(|pairing| pairing.device.role),
        "snapshot": saved.snapshot,
        "pending": saved.pending,
        "locked": false,
        "biometric_enabled": saved.biometric,
        "biometric_available": biometric_available(&app),
    }))
}

#[tauri::command]
fn remote_inspect_invitation(code: String, native: State<'_, Native>) -> Result<Value> {
    native.require_unlocked()?;
    let invite = invitation(&code)?;
    Ok(json!({"daemon_id":invite.daemon().id.to_string(),"expires_at":invite.expires_at()}))
}

fn invitation(code: &str) -> Result<InvitationCode> {
    code.parse().map_err(|_| {
        Failure::new(
            "invalid_invitation",
            "Check the invitation or ask a trusted device for a new one.",
        )
    })
}

#[tauri::command]
async fn remote_pair(
    code: String,
    label: String,
    expected_daemon: String,
    native: State<'_, Native>,
) -> Result<Response<Value>> {
    native.require_unlocked()?;
    let _serial = native.serial.lock().await;
    let saved = native.read()?;
    if saved.pairing.is_some() {
        return Err(Failure::new(
            "already_paired",
            "This client already has a pinned daemon.",
        ));
    }
    let invite = invitation(&code)?;
    let daemon = invite.daemon().clone();
    if daemon.id.to_string() != expected_daemon {
        return Err(Failure::new(
            "identity_mismatch",
            "The invitation identity changed. Confirm the daemon again.",
        ));
    }
    if SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .is_ok_and(|now| now.as_secs() >= invite.expires_at())
    {
        return Err(Failure::new(
            "invitation_expired",
            "This invitation expired. Ask for a new invitation.",
        ));
    }
    let client = native.client(saved.generation).await?;
    let request = Request::Pair {
        invitation: code,
        label,
    };
    let response = send(&client, daemon.clone(), &request).await?;
    match &response {
        Response::Ok { data } => {
            let pairing: Pairing =
                serde_json::from_value(data.clone()).map_err(|_| Failure::protocol())?;
            if pairing.daemon_id != expected_daemon || pairing.device.id != client.id().to_string()
            {
                return Err(Failure::protocol());
            }
            native.change(|state| {
                state.pairing = Some(state::Pairing {
                    daemon,
                    device: pairing.device,
                })
            })?;
        }
        Response::Error {
            code: ErrorCode::Revoked,
            ..
        } => native.revoke(saved.generation),
        _ => (),
    }
    Ok(response)
}

#[tauri::command]
async fn remote_request(request: Value, native: State<'_, Native>) -> Result<Response<Value>> {
    let typed = serde_json::from_value(request.clone())
        .map_err(|_| Failure::new("invalid_request", "Check the requested operation."))?;
    perform(&native, typed, Some(request)).await
}

async fn perform(
    native: &Native,
    request: Request,
    intent_frame: Option<Value>,
) -> Result<Response<Value>> {
    native.require_unlocked()?;
    let _serial = native.serial.lock().await;
    let saved = native.read()?;
    let pairing = saved
        .pairing
        .ok_or_else(|| Failure::new("unauthorized", "Pair this device to continue."))?;
    let client = native.client(saved.generation).await?;
    if pairing.device.id != client.id().to_string() {
        native.revoke(saved.generation);
        return Err(Failure::new(
            "revoked",
            "The device identity changed. Pair this device again.",
        ));
    }
    if matches!(request, Request::Pair { .. }) {
        return Err(Failure::new(
            "invalid_request",
            "Confirm the daemon identity before pairing.",
        ));
    }
    if matches!(request, Request::Intent { .. }) {
        let intent_frame = intent_frame.ok_or_else(Failure::protocol)?;
        if let Some(pending) = saved.pending {
            if pending != intent_frame {
                return Err(Failure::new(
                    "pending_intent",
                    "Reconcile the pending request before another action.",
                ));
            }
        } else {
            native.change(|state| state.pending = Some(intent_frame))?;
        }
    }
    let response = send(&client, pairing.daemon, &request).await?;
    match &response {
        Response::Error {
            code: ErrorCode::Revoked | ErrorCode::Unauthorized,
            ..
        } => {
            native.revoke(saved.generation);
        }
        Response::Error {
            code: ErrorCode::Forbidden | ErrorCode::NotFound | ErrorCode::InvalidRequest,
            ..
        } if matches!(request, Request::Intent { .. }) => {
            native.change(|state| state.pending = None)?;
        }
        Response::Ok { data } => match &request {
            Request::Snapshot { .. } => {
                let snapshot: Snapshot =
                    serde_json::from_value(data.clone()).map_err(|_| Failure::protocol())?;
                native.change(|state| state.snapshot = Some(snapshot))?;
            }
            Request::Intent { .. } | Request::Outcome { .. } => {
                let outcome: Outcome =
                    serde_json::from_value(data.clone()).map_err(|_| Failure::protocol())?;
                if matches!(
                    outcome.state,
                    OutcomeState::Applied | OutcomeState::Rejected
                ) && native
                    .read()?
                    .pending
                    .as_ref()
                    .and_then(|pending| pending["request_id"].as_str())
                    == Some(outcome.request_id.0.as_str())
                {
                    native.change(|state| state.pending = None)?;
                }
            }
            _ => (),
        },
        _ => (),
    }
    Ok(response)
}

async fn send(client: &Client, daemon: EndpointAddr, request: &Request) -> Result<Response<Value>> {
    let payload = serde_json::to_vec(request).map_err(|_| Failure::protocol())?;
    let bytes = client.request(daemon, &payload).await.map_err(|_| {
        Failure::new(
            "transport",
            "The daemon could not be reached or the connection was interrupted.",
        )
    })?;
    serde_json::from_slice(&bytes).map_err(|_| Failure::protocol())
}

#[tauri::command]
async fn remote_take_link(native: State<'_, Native>) -> Result<Option<Link>> {
    native.require_unlocked()?;
    let link = native.link.lock().map_err(|_| Failure::storage())?.take();
    let Some(link) = link else {
        return Ok(None);
    };
    if let Err(error) = authorize_link(&native, &link).await {
        if matches!(error.code, "transport" | "locked")
            && let Ok(mut pending) = native.link.lock()
            && pending.is_none()
        {
            *pending = Some(link);
        }
        return Err(error);
    }
    Ok(Some(link))
}

async fn authorize_link(native: &Native, link: &Link) -> Result<()> {
    let request = Request::Detail {
        project_id: link.project_id.clone(),
        target: link.target.clone(),
    };
    match perform(native, request, None).await? {
        Response::Ok { .. } => Ok(()),
        _ => Err(Failure::new(
            "link_unavailable",
            "The linked item is unavailable in your remote project.",
        )),
    }
}

#[tauri::command]
async fn remote_notify(
    app: AppHandle,
    native: State<'_, Native>,
    project_id: ProjectId,
    target: Target,
) -> Result<()> {
    let link = Link { project_id, target };
    authorize_link(&native, &link).await?;
    match perform(&native, Request::Preferences, None).await? {
        Response::Ok { data } => {
            let preferences: Preferences =
                serde_json::from_value(data).map_err(|_| Failure::protocol())?;
            if !preferences.enabled {
                return Err(Failure::new(
                    "notifications_disabled",
                    "Enable notifications for this device first.",
                ));
            }
        }
        _ => {
            return Err(Failure::new(
                "notifications_unavailable",
                "Notification preferences are unavailable.",
            ));
        }
    }
    let notification = app.notification();
    let permission = notification
        .request_permission()
        .map_err(|_| notification_unavailable())?;
    if permission != tauri::plugin::PermissionState::Granted {
        return Err(Failure::new(
            "notifications_disabled",
            "Allow Monst notifications in system settings.",
        ));
    }
    let notice_id = {
        let _serial = native.serial.lock().await;
        native.remember_notice(link)?
    };
    let result = notification
        .builder()
        .id(notice_id)
        .title("Monst")
        .body("An update is available.")
        .show();
    if result.is_err() {
        native.consume_notice(notice_id);
        return Err(notification_unavailable());
    }
    Ok(())
}

fn notification_unavailable() -> Failure {
    Failure::new(
        "notifications_unavailable",
        "OS notifications are unavailable on this device.",
    )
}

#[tauri::command]
fn remote_unlock(app: AppHandle, native: State<'_, Native>) -> Result<()> {
    if native.locked() {
        authenticate(&app)?;
        native.unlock();
    }
    Ok(())
}

#[tauri::command]
fn remote_set_unlock(app: AppHandle, native: State<'_, Native>, enabled: bool) -> Result<()> {
    native.require_unlocked()?;
    if enabled {
        authenticate(&app)?;
    }
    native.change(|state| state.biometric = enabled)
}

#[cfg(mobile)]
fn biometric_available(app: &AppHandle) -> bool {
    use tauri_plugin_biometric::BiometricExt;
    app.biometric()
        .status()
        .is_ok_and(|status| status.is_available)
}

#[cfg(not(mobile))]
fn biometric_available(_app: &AppHandle) -> bool {
    false
}

#[cfg(mobile)]
fn authenticate(app: &AppHandle) -> Result<()> {
    use tauri_plugin_biometric::{AuthOptions, BiometricExt};
    app.biometric()
        .authenticate("Unlock Monst".into(), AuthOptions::default())
        .map_err(|_| {
            Failure::new(
                "unlock_failed",
                "OS biometric authentication did not complete.",
            )
        })
}

#[cfg(not(mobile))]
fn authenticate(_app: &AppHandle) -> Result<()> {
    Err(Failure::new(
        "biometric_unavailable",
        "Biometric unlock is unavailable on this platform.",
    ))
}

fn deep_link(url: &Url) -> Option<Link> {
    if url.scheme() != "monst"
        || url.host_str() != Some("remote")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let parts: Vec<_> = url.path_segments()?.collect();
    let ["projects", project, kind, target] = parts.as_slice() else {
        return None;
    };
    let valid_id = |value: &str| {
        (1..=80).contains(&value.len())
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    };
    if !valid_id(project) || !valid_id(target) {
        return None;
    }
    let kind = match *kind {
        "session" => TargetKind::Session,
        "run" => TargetKind::Run,
        "review" => TargetKind::Review,
        _ => return None,
    };
    Some(Link {
        project_id: ProjectId((*project).into()),
        target: Target {
            kind,
            id: TargetId((*target).into()),
        },
    })
}

fn receive_links(app: &AppHandle, urls: &[Url]) {
    if let Some(link) = urls.iter().find_map(deep_link) {
        queue_link(app, link);
    }
}

fn queue_link(app: &AppHandle, link: Link) {
    if let Some(native) = app.try_state::<Native>()
        && let Ok(mut current) = native.link.lock()
    {
        *current = Some(link);
        let _ = app.emit("remote-link-ready", ());
    }
}

fn watch_notifications(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.notification().on_action(move |event| {
        if event.action_id() == "tap"
            && let Some(notification) = event.notification()
            && let Some(native) = handle.try_state::<Native>()
            && let Some(link) = native.consume_notice(notification.id())
        {
            queue_link(&handle, link);
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(error) = start() {
        eprintln!("Could not start Monst Remote: {error}");
    }
}

fn start() -> tauri::Result<()> {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_biometric::init());
    builder
        .setup(|app| {
            app.manage(Native::open(
                app.path().app_local_data_dir()?.join("remote"),
            )?);
            watch_notifications(app.handle());
            if let Some(initial) = app.deep_link().get_current()? {
                receive_links(app.handle(), &initial);
            }
            let handle = app.handle().clone();
            app.deep_link()
                .on_open_url(move |event| receive_links(&handle, &event.urls()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            remote_state,
            remote_inspect_invitation,
            remote_pair,
            remote_request,
            remote_take_link,
            remote_notify,
            remote_unlock,
            remote_set_unlock,
        ])
        .run(tauri::generate_context!())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_contains_only_a_recognized_project_target() {
        let mut sample = Url::parse("monst://remote/projects/sample/review/review-1");
        assert!(sample.as_ref().ok().and_then(deep_link).is_some());
        if let Ok(url) = &mut sample {
            url.set_query(Some("content=private"));
        }
        assert!(sample.as_ref().ok().and_then(deep_link).is_none());
        assert!(
            Url::parse("https://remote/projects/sample/review/review-1")
                .as_ref()
                .ok()
                .and_then(deep_link)
                .is_none(),
        );
    }
}
