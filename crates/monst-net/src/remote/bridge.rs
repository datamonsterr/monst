//! Versioned loopback contract for obtaining authorized runtime projections and applying intents.
//!
//! The E8 listener derives the actor from iroh authentication. The runtime authenticates the
//! local caller and treats the actor as the subject of an independent project/action policy check.

use serde::{Deserialize, Serialize};

use super::{Detail, Intent, Outcome, ProjectId, RequestId, Role, Snapshot, Target};

pub const VERSION: u8 = 1;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub device_id: String,
    pub role: Role,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorizedRequest {
    pub version: u8,
    pub actor: Actor,
    pub project_id: ProjectId,
    pub operation: Operation,
}

impl AuthorizedRequest {
    #[must_use]
    pub fn new(actor: Actor, project_id: ProjectId, operation: Operation) -> Self {
        Self {
            version: VERSION,
            actor,
            project_id,
            operation,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum Operation {
    Snapshot,
    Detail { target: Target },
    Intent { intent: Intent },
    Outcome { request_id: RequestId },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Reply {
    Snapshot(Snapshot),
    Detail(Detail),
    Outcome(Outcome),
    Forbidden,
    NotFound,
    InvalidRequest,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HttpReply {
    pub version: u8,
    pub reply: Reply,
}
