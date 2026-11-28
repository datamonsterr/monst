//! Version-one application frames for authenticated remote devices.

use serde::{Deserialize, Serialize};

pub mod bridge;

macro_rules! identity {
    ($name:ident) => {
        #[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
        #[serde(transparent)]
        pub struct $name(pub String);
    };
}
identity!(ProjectId);
identity!(TargetId);
identity!(RequestId);

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Role {
    Admin,
    #[default]
    Operator,
    Viewer,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TargetKind {
    Session,
    Run,
    Review,
    Task,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Target {
    pub kind: TargetKind,
    pub id: TargetId,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Action {
    Start,
    Pause,
    Resume,
    Approve,
    RequestChanges,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Intent {
    pub request_id: RequestId,
    pub action: Action,
    pub target: Option<Target>,
    pub reason: Option<String>,
}

// Invitation strings are intentionally omitted from Debug output.
#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum Request {
    Pair {
        invitation: String,
        label: String,
    },
    IssueInvitation {
        ttl_seconds: u64,
        #[serde(default)]
        role: Role,
    },
    Projects,
    Devices,
    RenameDevice {
        device_id: String,
        label: String,
    },
    RevokeDevice {
        device_id: String,
    },
    Snapshot {
        project_id: ProjectId,
    },
    Detail {
        project_id: ProjectId,
        target: Target,
    },
    Intent {
        project_id: ProjectId,
        request_id: RequestId,
        action: Action,
        target: Option<Target>,
        reason: Option<String>,
    },
    Outcome {
        project_id: ProjectId,
        request_id: RequestId,
    },
    Preferences,
    SetPreferences {
        enabled: bool,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ErrorCode {
    Unauthorized,
    Revoked,
    Forbidden,
    InvalidInvitation,
    InvitationExpired,
    InvitationUsed,
    BridgeUnavailable,
    InvalidRequest,
    NotFound,
    Unavailable,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Response<T> {
    Ok { data: T },
    Error { code: ErrorCode, message: String },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Project {
    pub id: ProjectId,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DeviceStatus {
    Active,
    Revoked,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub label: String,
    pub last_seen: Option<u64>,
    pub status: DeviceStatus,
    pub role: Role,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Pairing {
    pub daemon_id: String,
    pub device: Device,
}

#[derive(Deserialize, Serialize)]
pub struct Invitation {
    pub code: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Session {
    pub id: TargetId,
    pub label: String,
    pub status: String,
    pub checkpoint: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Task {
    pub id: TargetId,
    pub label: String,
    pub status: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Review {
    pub id: TargetId,
    pub label: String,
    pub status: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Edge {
    pub from: TargetId,
    pub to: TargetId,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Snapshot {
    pub project_id: ProjectId,
    pub project_label: String,
    pub confirmed_at: u64,
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    pub reviews: Vec<Review>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Detail {
    pub target: Target,
    pub title: String,
    pub status: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum OutcomeState {
    Pending,
    Applied,
    Rejected,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Outcome {
    pub request_id: RequestId,
    pub state: OutcomeState,
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Preferences {
    pub enabled: bool,
}
