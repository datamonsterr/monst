//! Device pairing, authentication and encrypted iroh transport adapters.

use std::io;

pub use iroh::{EndpointAddr, EndpointId, RelayMode, SecretKey};
pub use registry::{DeviceRegistry, InvitationCode};

mod registry;
pub mod remote;
pub mod transport;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("The device identity is unavailable")]
    Identity(#[from] monst_keys::Error),
    #[error("The device registry is unavailable")]
    Storage(#[source] io::Error),
    #[error("The device registry contains invalid data")]
    RegistryData,
    #[error("The remote operation could not complete")]
    Unavailable,
    #[error("The remote connection could not be established or was interrupted")]
    Transport,
    #[error("The remote operation timed out")]
    Timeout,
    #[error("The invitation is invalid")]
    InvalidInvitation,
    #[error("The invitation expired")]
    InvitationExpired,
    #[error("The invitation was used")]
    InvitationUsed,
    #[error("The device is not paired")]
    Unauthorized,
    #[error("The device was revoked")]
    Revoked,
    #[error("The device is already paired")]
    AlreadyPaired,
    #[error("The device does not exist")]
    NotFound,
    #[error("The remote frame exceeds the configured size limit")]
    FrameTooLarge,
}
