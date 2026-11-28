//! Daemon-owned registration and scoped event delivery for Monst extensions.
//!
//! The daemon assigns each extension a [`PluginId`] and a [`PluginPolicy`]. An
//! extension registers through the same [`RegisterRequest`] and [`Registration`]
//! on every transport. The host delivers the intersection of its policy and the
//! accepted registration. The operations in contract version 1 are the scoped
//! subscriptions represented by [`Capability`].
//!
//! Publishers supply the authorized projection for a single project. The host
//! checks its scope and topic before delivery and treats the projection's
//! subject, provenance and payload as opaque JSON.

#![deny(missing_docs)]

mod contract;
mod host;
mod process;
mod wasi;

pub use contract::{
    CONTRACT_VERSION, Capability, Error, EventTopic, Phase, PluginEvent, PluginId, PluginPolicy,
    ProjectId, RegisterRequest, Registration,
};
pub use host::{
    BuiltinPlugin, HostLimits, PluginAdapter, PluginFuture, PluginHost, PluginStatus, PublishReport,
};
pub use process::JsonRpcProcess;
pub use wasi::{WASI_PLUGIN_WIT, WasiComponent};
