use std::{collections::BTreeSet, fmt, io, str::FromStr};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The supported version of the registration and event contract.
pub const CONTRACT_VERSION: u32 = 1;

pub(crate) const MAX_EVENT_BYTES: usize = 64 * 1024;

macro_rules! host_id {
    ($name:ident, $doc:literal, $error:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        impl $name {
            /// Return the validated identifier as a string.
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
            type Err = Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                if (1..=64).contains(&value.len())
                    && value
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphanumeric)
                    && value
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
                {
                    Ok(Self(value.to_owned()))
                } else {
                    Err(Error::InvalidIdentifier { kind: $error })
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = Error;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                value.parse()
            }
        }
    };
}

host_id!(
    PluginId,
    "Identity assigned by the daemon to a plugin registration.",
    "plugin"
);
host_id!(ProjectId, "Identity of one daemon project.", "project");

/// The category of a projected daemon event.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EventTopic {
    /// Run lifecycle, routing, or progress activity.
    Session,
    /// Evidence attributable to a run and specification.
    Evidence,
}

impl EventTopic {
    pub(crate) fn capability(self) -> Capability {
        match self {
            Self::Session => Capability::SessionEvents,
            Self::Evidence => Capability::EvidenceEvents,
        }
    }
}

/// An operation a plugin can request for its registered projects.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Capability {
    /// Subscribe to the session event projection.
    SessionEvents,
    /// Subscribe to the evidence event projection.
    EvidenceEvents,
}

/// The initial request sent by the host to each extension.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    /// The version offered by the host.
    pub contract_version: u32,
}

/// The extension's requested subscriptions and supported contract version.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    /// The version the plugin implements.
    pub contract_version: u32,
    /// The projects for which the extension requests access.
    pub projects: BTreeSet<ProjectId>,
    /// The operations the extension requests for each declared project.
    pub capabilities: BTreeSet<Capability>,
}

impl Registration {
    pub(crate) fn authorize(&self, plugin: &PluginId, policy: &PluginPolicy) -> Result<(), Error> {
        if self.contract_version != CONTRACT_VERSION {
            return Err(Error::VersionMismatch {
                plugin: plugin.clone(),
                requested: self.contract_version,
                supported: CONTRACT_VERSION,
            });
        }
        if let Some(project) = self.projects.difference(&policy.projects).next() {
            return Err(Error::ProjectDenied {
                plugin: plugin.clone(),
                project: project.clone(),
            });
        }
        if let Some(&capability) = self.capabilities.difference(&policy.capabilities).next() {
            return Err(Error::CapabilityDenied {
                plugin: plugin.clone(),
                capability,
            });
        }
        Ok(())
    }

    pub(crate) fn matches(&self, event: &PluginEvent) -> bool {
        self.projects.contains(&event.project)
            && self.capabilities.contains(&event.topic.capability())
    }
}

/// Access allowed by the daemon for one plugin. The default policy is empty.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PluginPolicy {
    /// The projects from which the plugin can request a projection.
    pub projects: BTreeSet<ProjectId>,
    /// The subscription operations the plugin can request.
    pub capabilities: BTreeSet<Capability>,
}

/// One authorized project event, with the daemon's typed fields encoded as JSON.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PluginEvent {
    /// Project whose stream contains the event.
    pub project: ProjectId,
    /// The projection to deliver.
    pub topic: EventTopic,
    /// Stable, attributable subject identity chosen by the publisher.
    pub subject: Value,
    /// UTC time in Unix epoch milliseconds.
    pub timestamp_ms: u64,
    /// Attributable source of the event.
    pub provenance: Value,
    /// The typed event data as a JSON value.
    pub payload: Value,
}

impl PluginEvent {
    /// Construct an event from the daemon's serializable contract fields.
    ///
    /// # Errors
    ///
    /// Returns an error if a field cannot be represented as JSON.
    pub fn new(
        project: ProjectId,
        topic: EventTopic,
        subject: &impl Serialize,
        timestamp_ms: u64,
        provenance: &impl Serialize,
        payload: &impl Serialize,
    ) -> Result<Self, Error> {
        let serialize = |error: serde_json::Error| Error::SerializeEvent(error.to_string());
        Ok(Self {
            project,
            topic,
            timestamp_ms,
            subject: serde_json::to_value(subject).map_err(serialize)?,
            provenance: serde_json::to_value(provenance).map_err(serialize)?,
            payload: serde_json::to_value(payload).map_err(serialize)?,
        })
    }

    pub(crate) fn encode(&self) -> Result<String, Error> {
        let mut output = EventWriter(Vec::new());
        serde_json::to_writer(&mut output, self).map_err(|error| {
            if error.io_error_kind() == Some(io::ErrorKind::FileTooLarge) {
                Error::EventTooLarge {
                    max_bytes: MAX_EVENT_BYTES,
                }
            } else {
                Error::SerializeEvent(error.to_string())
            }
        })?;
        String::from_utf8(output.0).map_err(|error| Error::SerializeEvent(error.to_string()))
    }
}

struct EventWriter(Vec<u8>);

impl io::Write for EventWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_EVENT_BYTES - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A stage of an extension's lifecycle that can fail independently.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Phase {
    /// Startup or the registration handshake.
    Registration,
    /// Event delivery or an unexpected exit while registered.
    Delivery,
}

/// Errors surfaced by the host, including the responsible plugin where applicable.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// An identifier did not use the supported slug format.
    #[error("invalid {kind} identifier")]
    InvalidIdentifier {
        /// Kind of invalid identifier.
        kind: &'static str,
    },
    /// An event could not be converted into or encoded as JSON.
    #[error("event serialization failed: {0}")]
    SerializeEvent(String),
    /// The encoded event exceeds the host's limit.
    #[error("encoded event exceeds the {max_bytes}-byte limit")]
    EventTooLarge {
        /// Maximum JSON size in bytes.
        max_bytes: usize,
    },
    /// The daemon already stopped the host.
    #[error("plugin host is shut down")]
    HostClosed,
    /// Registering a worker requires a Tokio runtime with I/O and time enabled.
    #[error("plugin registration requires a Tokio runtime")]
    MissingRuntime,
    /// An active registration already has this identity.
    #[error("plugin {0} already registered or starting")]
    AlreadyRegistered(PluginId),
    /// The configured number of tracked plugin identities was reached.
    #[error("plugin host registration capacity reached")]
    HostFull,
    /// The plugin returned an incompatible contract version.
    #[error("plugin {plugin} uses contract {requested}, host supports {supported}")]
    VersionMismatch {
        /// Plugin attempting registration.
        plugin: PluginId,
        /// Version reported by the plugin.
        requested: u32,
        /// Version offered by the host.
        supported: u32,
    },
    /// The plugin requested an unauthorized project.
    #[error("plugin {plugin} is denied project {project}")]
    ProjectDenied {
        /// Plugin attempting registration.
        plugin: PluginId,
        /// Project outside the daemon's policy.
        project: ProjectId,
    },
    /// The plugin requested an unauthorized operation.
    #[error("plugin {plugin} is denied capability {capability:?}")]
    CapabilityDenied {
        /// Plugin attempting registration.
        plugin: PluginId,
        /// Operation outside the daemon's policy.
        capability: Capability,
    },
    /// An extension failed independently of the host and other extensions.
    #[error("plugin {plugin} failed during {phase:?}: {reason}")]
    PluginFailed {
        /// Plugin whose transport or callback failed.
        plugin: PluginId,
        /// Phase of the failure.
        phase: Phase,
        /// Transport or callback diagnostic.
        reason: String,
    },
    /// An extension did not finish an operation within the host limit.
    #[error("plugin {plugin} timed out during {phase:?}")]
    Timeout {
        /// Plugin that exceeded the deadline.
        plugin: PluginId,
        /// Phase that exceeded its deadline.
        phase: Phase,
    },
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn project_validation_applies_to_transport_input() {
        assert_eq!(
            serde_json::from_value::<ProjectId>(json!("a-b_9"))
                .unwrap()
                .as_str(),
            "a-b_9"
        );
        assert!(serde_json::from_value::<ProjectId>(json!("../alpha")).is_err());
        assert!("".parse::<PluginId>().is_err());
    }

    #[test]
    fn the_encoded_projection_has_a_byte_limit() {
        let mut event = PluginEvent::new(
            "alpha".parse().unwrap(),
            EventTopic::Session,
            &(),
            1,
            &(),
            &"",
        )
        .unwrap();
        let overhead = event.encode().unwrap().len();
        event.payload = json!("x".repeat(MAX_EVENT_BYTES - overhead));
        assert_eq!(event.encode().unwrap().len(), MAX_EVENT_BYTES);
        event.payload = json!("\n".repeat(MAX_EVENT_BYTES / 2));
        assert_eq!(
            event.encode().unwrap_err(),
            Error::EventTooLarge {
                max_bytes: MAX_EVENT_BYTES
            }
        );
    }
}
