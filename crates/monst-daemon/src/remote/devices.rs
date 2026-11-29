use std::{path::Path, sync::Arc};

use anyhow::Result;
use iroh::{Endpoint, SecretKey};
use monst_net::{
    DeviceRegistry, Error,
    remote::{Device, ErrorCode, Invitation, Role},
    transport::load_identity,
};

use super::service::Devices;

struct RemoteRegistry {
    registry: DeviceRegistry,
    endpoint: Endpoint,
}

pub fn daemon_key(path: &Path) -> Result<SecretKey> {
    Ok(load_identity(&path.join("daemon.ed25519"))?)
}

pub fn open(path: &Path, endpoint: Endpoint) -> Result<Arc<dyn Devices>> {
    let registry = DeviceRegistry::open(path.join("devices.json"), endpoint.id())?;
    Ok(Arc::new(RemoteRegistry { registry, endpoint }))
}

impl Devices for RemoteRegistry {
    fn pair(&self, device: &str, invite: &str, label: &str, now: u64) -> Result<Device, ErrorCode> {
        self.registry
            .pair(device, invite, label, now)
            .map_err(|error| error_code(&error))
    }

    fn authenticate(&self, device: &str, now: u64) -> Result<Device, ErrorCode> {
        self.registry
            .authenticate(device, now)
            .map_err(|error| error_code(&error))
    }

    fn check(&self, device: &str) -> Result<(), ErrorCode> {
        self.registry
            .check(device)
            .map_err(|error| error_code(&error))
    }

    fn issue(&self, role: Role, ttl_seconds: u64, now: u64) -> Result<Invitation, ErrorCode> {
        self.registry
            .issue(self.endpoint.addr(), role, now, ttl_seconds)
            .map_err(|error| error_code(&error))
    }

    fn list(&self) -> Result<Vec<Device>, ErrorCode> {
        self.registry.list().map_err(|error| error_code(&error))
    }

    fn rename(&self, device: &str, label: &str) -> Result<Device, ErrorCode> {
        self.registry
            .rename(device, label)
            .map_err(|error| error_code(&error))
    }

    fn revoke(&self, device: &str) -> Result<Device, ErrorCode> {
        self.registry
            .revoke(device)
            .map_err(|error| error_code(&error))
    }
}

fn error_code(error: &Error) -> ErrorCode {
    match error {
        Error::Unauthorized => ErrorCode::Unauthorized,
        Error::Revoked => ErrorCode::Revoked,
        Error::AlreadyPaired => ErrorCode::Forbidden,
        Error::InvalidInvitation => ErrorCode::InvalidInvitation,
        Error::InvitationExpired => ErrorCode::InvitationExpired,
        Error::InvitationUsed => ErrorCode::InvitationUsed,
        Error::NotFound => ErrorCode::NotFound,
        _ => ErrorCode::Unavailable,
    }
}
