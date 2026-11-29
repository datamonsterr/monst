//! Authored spec identities, nodes and project operation payloads.

use std::cmp::Ordering;
use std::fmt::{self, Display};
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ulid::Ulid;

/// A malformed authored spec value.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SpecValueError {
    /// The input is not a valid 128-bit ULID.
    #[error("invalid ULID {0:?}")]
    Id(String),
    /// The input does not follow the hierarchical handle grammar.
    #[error(
        "invalid spec handle {0:?}; expected E<n>[.TS<n>[.T<n>[.AC<n>]]] (for example E1.TS2.T3.AC4)"
    )]
    Handle(String),
    /// The specified node kind is not supported.
    #[error("invalid spec kind {0:?}; expected epic, tech, task, or criterion")]
    Kind(String),
    /// The status is not a lowercase slug.
    #[error("invalid spec status {0:?}; use lowercase letters, digits, and single hyphens")]
    Status(String),
}

macro_rules! string_value {
    ($name:ident) => {
        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl TryFrom<String> for $name {
            type Error = SpecValueError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                value.parse()
            }
        }
    };
}

/// A spec node's durable ULID.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct SpecId(String);

impl SpecId {
    /// Generate an independent ULID using the current timestamp and randomness.
    #[must_use]
    pub fn new() -> Self {
        Self(Ulid::generate().to_string())
    }

    /// Return the 26-character uppercase ULID.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for SpecId {
    fn default() -> Self {
        Self::new()
    }
}

impl FromStr for SpecId {
    type Err = SpecValueError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        // The first base-32 digit can contribute only three bits to a ULID.
        if !matches!(value.as_bytes().first(), Some(b'0'..=b'7')) {
            return Err(SpecValueError::Id(value.into()));
        }
        let id = Ulid::from_string(value).map_err(|_| SpecValueError::Id(value.into()))?;
        Ok(Self(id.to_string()))
    }
}

string_value!(SpecId);

/// A mutable hierarchical name, such as `E1.TS2.T3.AC4`.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct SpecHandle(String);

impl SpecHandle {
    /// Return the authored handle.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Return the handle prefix that identifies the immediate parent.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        self.0
            .rsplit_once('.')
            .map(|(parent, _)| Self(parent.into()))
    }

    /// Return the final segment, such as `TS2`.
    #[must_use]
    pub fn segment(&self) -> &str {
        self.0
            .rsplit_once('.')
            .map_or(&self.0, |(_, segment)| segment)
    }

    /// Return the node kind encoded by the handle's segments.
    #[must_use]
    pub fn kind(&self) -> SpecKind {
        match self.segment().as_bytes().first() {
            Some(b'E') => SpecKind::Epic,
            Some(b'A') => SpecKind::Criterion,
            _ if self.segment().starts_with("TS") => SpecKind::Tech,
            _ => SpecKind::Task,
        }
    }
}

impl FromStr for SpecHandle {
    type Err = SpecValueError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut segments = value.split('.');
        for prefix in ["E", "TS", "T", "AC"] {
            let Some(segment) = segments.next() else {
                break;
            };
            let valid = segment.strip_prefix(prefix).is_some_and(|number| {
                !number.is_empty()
                    && (number.len() == 1 || !number.starts_with('0'))
                    && number.bytes().all(|byte| byte.is_ascii_digit())
            });
            if !valid {
                return Err(SpecValueError::Handle(value.into()));
            }
        }
        if segments.next().is_some() {
            return Err(SpecValueError::Handle(value.into()));
        }
        Ok(Self(value.into()))
    }
}

impl Ord for SpecHandle {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .split('.')
            .map(|segment| (segment.len(), segment))
            .cmp(other.0.split('.').map(|segment| (segment.len(), segment)))
    }
}

impl PartialOrd for SpecHandle {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

string_value!(SpecHandle);

/// The four levels of the authored spec hierarchy.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum SpecKind {
    /// A top-level product epic.
    Epic,
    /// A technical spec within an epic.
    Tech,
    /// A task within a technical spec.
    Task,
    /// An acceptance criterion within a task.
    Criterion,
}

impl SpecKind {
    /// Return the corresponding frontmatter or CLI spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Epic => "epic",
            Self::Tech => "tech",
            Self::Task => "task",
            Self::Criterion => "criterion",
        }
    }
}

impl Display for SpecKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SpecKind {
    type Err = SpecValueError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "epic" => Ok(Self::Epic),
            "tech" => Ok(Self::Tech),
            "task" => Ok(Self::Task),
            "criterion" => Ok(Self::Criterion),
            _ => Err(SpecValueError::Kind(value.into())),
        }
    }
}

/// An authored status slug. Tasks and criteria inherit their tech spec's status.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct SpecStatus(String);

impl SpecStatus {
    /// Construct the initial status for new authored specs.
    #[must_use]
    pub fn draft() -> Self {
        Self("draft".into())
    }

    /// Return the status as authored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for SpecStatus {
    type Err = SpecValueError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let valid = value.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        });
        if valid {
            Ok(Self(value.into()))
        } else {
            Err(SpecValueError::Status(value.into()))
        }
    }
}

string_value!(SpecStatus);

/// One node derived from authored Markdown.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SpecNode {
    /// Durable identifier.
    pub id: SpecId,
    /// Current human-facing identifier.
    pub handle: SpecHandle,
    /// Position in the spec hierarchy.
    pub kind: SpecKind,
    /// Current authored status.
    pub status: SpecStatus,
    /// Display text of the authored heading, excluding its handle.
    pub title: String,
    /// Markdown owned by this heading, before any child sections.
    pub body: String,
    /// Source file relative to the project root.
    pub path: PathBuf,
    /// Stable ID of the immediate parent, when present.
    pub parent_id: Option<SpecId>,
}

/// A selected node and its immediate graph relationships.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SpecDetail {
    /// Selected node.
    pub node: SpecNode,
    /// Immediate parent.
    pub parent: Option<SpecNode>,
    /// Immediate children, sorted by handle.
    pub children: Vec<SpecNode>,
}

/// A request to author a draft spec node.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NewSpec {
    /// Kind of node to author.
    pub kind: SpecKind,
    /// New unique hierarchical handle.
    pub handle: SpecHandle,
    /// New node's single-line title.
    pub title: String,
    /// Optional parent handle or ULID. If absent, infer it from the new handle.
    pub parent: Option<String>,
    /// Markdown body, which may be empty.
    #[serde(default)]
    pub body: String,
}

#[cfg(test)]
mod tests {
    use super::{SpecHandle, SpecId, SpecKind};

    #[test]
    fn ulid_serde_normalizes_case_and_rejects_invalid_alphabet_and_overflow() {
        let canonical = "01M8HGQKDHVPDDMDDBX224BJ9Q";
        let lower = canonical.to_ascii_lowercase();
        let id: SpecId = serde_json::from_str(&format!("\"{lower}\"")).unwrap();
        assert_eq!(id.as_str(), canonical);
        assert_eq!(
            serde_json::to_string(&id).unwrap(),
            format!("\"{canonical}\"")
        );
        for invalid in [
            "01M8HGQKDHVPDDMDDBX224BJOQ",
            "01M8HGQKDHVPDDMDDBX224BJLQ",
            "01M8HGQKDHVPDDMDDBX224BJUQ",
            "81M8HGQKDHVPDDMDDBX224BJ9Q",
            "01M8HGQKDHVPDDMDDBX224BJ9",
        ] {
            assert!(
                serde_json::from_str::<SpecId>(&format!("\"{invalid}\"")).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn handle_serde_preserves_typed_hierarchy_and_sorts_naturally() {
        let handle: SpecHandle = serde_json::from_str(r#""E1.TS5.T1.AC2""#).unwrap();
        assert_eq!(handle.kind(), SpecKind::Criterion);
        assert_eq!(handle.parent().unwrap().as_str(), "E1.TS5.T1");
        assert_eq!(handle.segment(), "AC2");
        assert_eq!(
            serde_json::to_string(&handle).unwrap(),
            r#""E1.TS5.T1.AC2""#
        );
        for invalid in [
            "",
            "E01",
            "E1.T1",
            "E1.TS1.AC1",
            "E1.TS1.T1.AC1.X1",
            "E1.TS1.T1.",
        ] {
            assert!(invalid.parse::<SpecHandle>().is_err(), "{invalid}");
        }
        let mut nodes =
            ["E10", "E2.TS12.T1", "E2", "E2.TS2"].map(|value| value.parse::<SpecHandle>().unwrap());
        nodes.sort();
        assert_eq!(
            nodes.each_ref().map(SpecHandle::as_str),
            ["E2", "E2.TS2", "E2.TS12.T1", "E10"]
        );
    }
}
