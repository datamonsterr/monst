use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use monst_net::remote::{
    Action, Device, DeviceStatus, ErrorCode, Intent, Invitation, Pairing, Preferences, Project,
    ProjectId, Request, RequestId, Response, Role, Target, TargetKind,
    bridge::{Actor, AuthorizedRequest, Operation, Reply},
};
use serde::Serialize;
use serde_json::Value;

use super::{bridge::SessionBridge, storage::Storage};

type ServiceResult<T> = Result<T, ErrorCode>;

pub trait Devices: Send + Sync {
    fn pair(&self, device: &str, invite: &str, label: &str, now: u64) -> ServiceResult<Device>;
    fn authenticate(&self, device: &str, now: u64) -> ServiceResult<Device>;
    fn check(&self, device: &str) -> ServiceResult<()>;
    fn issue(&self, role: Role, ttl_seconds: u64, now: u64) -> ServiceResult<Invitation>;
    fn list(&self) -> ServiceResult<Vec<Device>>;
    fn rename(&self, device: &str, label: &str) -> ServiceResult<Device>;
    fn revoke(&self, device: &str) -> ServiceResult<Device>;
}

pub struct Service {
    daemon_id: String,
    devices: Arc<dyn Devices>,
    storage: Storage,
    bridge: Box<dyn SessionBridge>,
}

impl Service {
    pub fn new(
        daemon_id: String,
        devices: Arc<dyn Devices>,
        storage: Storage,
        bridge: Box<dyn SessionBridge>,
    ) -> Self {
        Self {
            daemon_id,
            devices,
            storage,
            bridge,
        }
    }

    pub async fn request(&self, device_id: &str, bytes: &[u8]) -> Vec<u8> {
        let result = match serde_json::from_slice(bytes) {
            Ok(request) => self.dispatch(device_id, request, now()).await,
            Err(_) => Err(ErrorCode::InvalidRequest),
        };
        encode(result)
    }

    pub fn register(&self, id: ProjectId, label: String) -> ServiceResult<Project> {
        if !valid_project(&id) || !valid_label(&label) {
            return Err(ErrorCode::InvalidRequest);
        }
        let project = Project { id, label };
        self.storage
            .register(project.clone())
            .map_err(|_| ErrorCode::Unavailable)?;
        Ok(project)
    }

    pub fn identity(&self) -> &str {
        &self.daemon_id
    }

    pub fn bootstrap(&self, ttl_seconds: u64) -> ServiceResult<Invitation> {
        self.issue(Role::Admin, ttl_seconds, now())
    }

    fn issue(&self, role: Role, ttl_seconds: u64, now: u64) -> ServiceResult<Invitation> {
        if !(1..=900).contains(&ttl_seconds) {
            return Err(ErrorCode::InvalidRequest);
        }
        self.devices.issue(role, ttl_seconds, now)
    }

    async fn dispatch(&self, device_id: &str, request: Request, now: u64) -> ServiceResult<Value> {
        if let Request::Pair { invitation, label } = request {
            if !valid_label(&label) || invitation.len() > 8192 {
                return Err(ErrorCode::InvalidRequest);
            }
            let device = self.devices.pair(device_id, &invitation, &label, now)?;
            return data(Pairing {
                daemon_id: self.daemon_id.clone(),
                device,
            });
        }
        let device = self.devices.authenticate(device_id, now)?;
        if device.status != DeviceStatus::Active {
            return Err(ErrorCode::Revoked);
        }
        let result = match request {
            Request::Projects => data(
                self.storage
                    .projects()
                    .map_err(|_| ErrorCode::Unavailable)?,
            ),
            Request::IssueInvitation { ttl_seconds, role } => {
                require_admin(&device)?;
                data(self.issue(role, ttl_seconds, now)?)
            }
            Request::Devices => {
                require_admin(&device)?;
                data(self.devices.list()?)
            }
            Request::RenameDevice { device_id, label } => {
                require_admin(&device)?;
                if !valid_label(&label) {
                    return Err(ErrorCode::InvalidRequest);
                }
                data(self.devices.rename(&device_id, &label)?)
            }
            Request::RevokeDevice { device_id } => {
                require_admin(&device)?;
                if device_id == device.id {
                    return Err(ErrorCode::InvalidRequest);
                }
                data(self.devices.revoke(&device_id)?)
            }
            Request::Snapshot { project_id } => {
                self.forward(&device, project_id, Operation::Snapshot).await
            }
            Request::Detail { project_id, target } => {
                if !valid_target(&target) {
                    return Err(ErrorCode::InvalidRequest);
                }
                self.forward(&device, project_id, Operation::Detail { target })
                    .await
            }
            Request::Intent {
                project_id,
                request_id,
                action,
                target,
                reason,
            } => {
                let intent = Intent {
                    request_id,
                    action,
                    target,
                    reason,
                };
                authorize_intent(&device, &intent)?;
                self.forward(&device, project_id, Operation::Intent { intent })
                    .await
            }
            Request::Outcome {
                project_id,
                request_id,
            } => {
                if !valid_request_id(&request_id) {
                    return Err(ErrorCode::InvalidRequest);
                }
                self.forward(&device, project_id, Operation::Outcome { request_id })
                    .await
            }
            Request::Preferences => data(
                self.storage
                    .preferences(device_id)
                    .map_err(|_| ErrorCode::Unavailable)?,
            ),
            Request::SetPreferences { enabled } => {
                let preferences = Preferences { enabled };
                self.storage
                    .set_preferences(device_id, preferences)
                    .map_err(|_| ErrorCode::Unavailable)?;
                data(preferences)
            }
            _ => Err(ErrorCode::InvalidRequest),
        }?;
        self.devices.check(device_id)?;
        Ok(result)
    }

    async fn forward(
        &self,
        device: &Device,
        project_id: ProjectId,
        operation: Operation,
    ) -> ServiceResult<Value> {
        if !valid_project(&project_id) {
            return Err(ErrorCode::InvalidRequest);
        }
        let project = self
            .storage
            .project(&project_id)
            .map_err(|_| ErrorCode::Unavailable)?
            .ok_or(ErrorCode::NotFound)?;
        let expected = match &operation {
            Operation::Snapshot => Expected::Snapshot,
            Operation::Detail { target } => Expected::Detail(target.clone()),
            Operation::Intent { intent } => Expected::Outcome(intent.request_id.clone()),
            Operation::Outcome { request_id } => Expected::Outcome(request_id.clone()),
            _ => return Err(ErrorCode::InvalidRequest),
        };
        let actor = Actor {
            device_id: device.id.clone(),
            role: device.role,
        };
        let reply = self
            .bridge
            .request(AuthorizedRequest::new(actor, project_id, operation))
            .await
            .map_err(|_| ErrorCode::BridgeUnavailable)?;
        match (expected, reply) {
            (Expected::Snapshot, Reply::Snapshot(mut snapshot))
                if snapshot.project_id == project.id =>
            {
                snapshot.project_label = project.label;
                data(snapshot)
            }
            (Expected::Detail(target), Reply::Detail(detail)) if detail.target == target => {
                data(detail)
            }
            (Expected::Outcome(request_id), Reply::Outcome(outcome))
                if outcome.request_id == request_id =>
            {
                data(outcome)
            }
            (_, Reply::Forbidden) => Err(ErrorCode::Forbidden),
            (_, Reply::NotFound) => Err(ErrorCode::NotFound),
            (_, Reply::InvalidRequest) => Err(ErrorCode::InvalidRequest),
            _ => Err(ErrorCode::BridgeUnavailable),
        }
    }
}

enum Expected {
    Snapshot,
    Detail(Target),
    Outcome(RequestId),
}

fn valid_slug(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

fn valid_label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn valid_project(id: &ProjectId) -> bool {
    valid_slug(&id.0)
}

fn valid_request_id(id: &RequestId) -> bool {
    valid_slug(&id.0)
}

fn valid_target(target: &Target) -> bool {
    let id = &target.id.0;
    match target.kind {
        TargetKind::Task | TargetKind::Review => {
            (1..=80).contains(&id.len()) && id.split('.').all(valid_slug)
        }
        TargetKind::Run | TargetKind::Session => valid_slug(id),
        _ => false,
    }
}

fn valid_intent(intent: &Intent) -> bool {
    if !valid_request_id(&intent.request_id)
        || intent.reason.as_ref().is_some_and(|reason| {
            reason.len() > 2048 || reason.chars().any(|character| character == '\0')
        })
    {
        return false;
    }
    let Some(target) = intent.target.as_ref().filter(|target| valid_target(target)) else {
        return false;
    };
    let needs_reason = intent.action == Action::RequestChanges;
    let has_reason = intent
        .reason
        .as_ref()
        .is_some_and(|reason| !reason.trim().is_empty());
    (!needs_reason || has_reason)
        && matches!(
            (intent.action, target.kind),
            (Action::Start, TargetKind::Task)
                | (
                    Action::Pause | Action::Resume,
                    TargetKind::Session | TargetKind::Run
                )
                | (Action::Approve | Action::RequestChanges, TargetKind::Review)
        )
}

fn authorize_intent(device: &Device, intent: &Intent) -> ServiceResult<()> {
    if !matches!(device.role, Role::Admin | Role::Operator) {
        return Err(ErrorCode::Forbidden);
    }
    if !valid_intent(intent) {
        return Err(ErrorCode::InvalidRequest);
    }
    Ok(())
}

fn require_admin(device: &Device) -> ServiceResult<()> {
    if device.role != Role::Admin {
        return Err(ErrorCode::Forbidden);
    }
    Ok(())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn data(value: impl Serialize) -> ServiceResult<Value> {
    serde_json::to_value(value).map_err(|_| ErrorCode::Unavailable)
}

pub fn encode<T: Serialize>(result: ServiceResult<T>) -> Vec<u8> {
    let response = match result {
        Ok(data) => Response::Ok { data },
        Err(code) => Response::Error {
            code,
            message: explanation(code).to_owned(),
        },
    };
    serde_json::to_vec(&response).unwrap_or_else(|_| {
        br#"{"status":"error","code":"unavailable","message":"The remote service is unavailable."}"#
            .to_vec()
    })
}

pub fn explanation(error: ErrorCode) -> &'static str {
    match error {
        ErrorCode::Unauthorized => "Pair this device with the daemon to continue.",
        ErrorCode::Revoked => {
            "The daemon revoked this device. Pair again with a new device identity."
        }
        ErrorCode::Forbidden => "This device lacks permission for the requested operation.",
        ErrorCode::InvalidInvitation => {
            "This invitation is invalid. Ask a trusted device for a new one."
        }
        ErrorCode::InvitationExpired => "This invitation expired. Ask for a new invitation.",
        ErrorCode::InvitationUsed => "This invitation was already used. Ask for a new invitation.",
        ErrorCode::BridgeUnavailable => {
            "The remote listener is reachable, but its session service is unavailable."
        }
        ErrorCode::InvalidRequest => "Check the target and inputs before submitting this request.",
        ErrorCode::NotFound => "The requested item is unavailable in this project.",
        _ => "The remote service is unavailable.",
    }
}
