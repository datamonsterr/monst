use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Write},
    net::IpAddr,
    path::PathBuf,
    str::FromStr,
    sync::{Mutex, MutexGuard},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    EndpointAddr, EndpointId, Error,
    remote::{Device, DeviceStatus, Invitation, Role},
};

const PREFIX: &str = "monst-v1:";
const MAX_INVITATION_BYTES: usize = 8192;
const MAX_INVITATIONS: usize = 4096;
const MAX_DEVICES: usize = 1024;
const REMEMBER_INVITATION_SECONDS: u64 = 24 * 60 * 60;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ticket {
    daemon: EndpointAddr,
    expires_at: u64,
    secret: String,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

/// A shareable single-use invitation containing the pinned daemon address.
pub struct InvitationCode(Ticket);

impl InvitationCode {
    /// The endpoint and network hints to use when pairing.
    #[must_use]
    pub fn daemon(&self) -> &EndpointAddr {
        &self.0.daemon
    }

    /// Invitation expiration in Unix seconds.
    #[must_use]
    pub fn expires_at(&self) -> u64 {
        self.0.expires_at
    }
}

impl FromStr for InvitationCode {
    type Err = Error;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        let code = code.trim();
        if code.len() > MAX_INVITATION_BYTES {
            return Err(Error::InvalidInvitation);
        }
        let encoded = code.strip_prefix(PREFIX).ok_or(Error::InvalidInvitation)?;
        let decoded = Zeroizing::new(
            URL_SAFE_NO_PAD
                .decode(encoded)
                .map_err(|_| Error::InvalidInvitation)?,
        );
        let ticket: Ticket =
            serde_json::from_slice(&decoded).map_err(|_| Error::InvalidInvitation)?;
        let secret = Zeroizing::new(
            URL_SAFE_NO_PAD
                .decode(&ticket.secret)
                .map_err(|_| Error::InvalidInvitation)?,
        );
        if secret.len() != 32 || !valid_addresses(&ticket.daemon) {
            return Err(Error::InvalidInvitation);
        }
        Ok(Self(ticket))
    }
}

fn valid_addresses(daemon: &EndpointAddr) -> bool {
    !daemon.is_empty()
        && daemon.addrs.len() <= 32
        && daemon
            .addrs
            .iter()
            .all(|addr| addr.is_ip() || addr.is_relay())
        && daemon.ip_addrs().all(|address| {
            address.port() != 0 && !address.ip().is_unspecified() && !address.ip().is_multicast()
        })
        && daemon.relay_urls().all(|url| {
            let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
            let loopback = host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
            (url.scheme() == "https" || url.scheme() == "http" && loopback)
                && !host.is_empty()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        })
}

#[derive(Clone, Deserialize, Serialize)]
struct Grant {
    expires_at: u64,
    role: Role,
    used: bool,
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct State {
    devices: BTreeMap<String, Device>,
    grants: BTreeMap<String, Grant>,
}

/// Durable paired-device and invitation state, owned by one daemon service process.
pub struct DeviceRegistry {
    path: PathBuf,
    daemon: EndpointId,
    state: Mutex<State>,
}

impl DeviceRegistry {
    /// Reads the private registry, or opens an empty registry on first use.
    ///
    /// # Errors
    ///
    /// Returns an error when registry storage is inaccessible or malformed.
    pub fn open(path: PathBuf, daemon: EndpointId) -> Result<Self, Error> {
        let state = match File::open(&path) {
            Ok(file) => serde_json::from_reader(file).map_err(|_| Error::RegistryData)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => State::default(),
            Err(error) => return Err(Error::Storage(error)),
        };
        Ok(Self {
            path,
            daemon,
            state: Mutex::new(state),
        })
    }

    /// Issues an invitation using a random bearer secret and its digest in the registry.
    ///
    /// # Errors
    ///
    /// Returns an error for unavailable storage, missing address information, or a full registry.
    pub fn issue(
        &self,
        daemon: EndpointAddr,
        role: Role,
        now: u64,
        ttl_seconds: u64,
    ) -> Result<Invitation, Error> {
        if daemon.id != self.daemon
            || !valid_addresses(&daemon)
            || !(1..=900).contains(&ttl_seconds)
        {
            return Err(Error::Unavailable);
        }
        let mut random = Zeroizing::new([0; 32]);
        getrandom::fill(random.as_mut()).map_err(|_| Error::Unavailable)?;
        let expires_at = now.checked_add(ttl_seconds).ok_or(Error::Unavailable)?;
        let ticket = Ticket {
            daemon,
            expires_at,
            secret: URL_SAFE_NO_PAD.encode(random.as_ref()),
        };
        let encoded = Zeroizing::new(serde_json::to_vec(&ticket).map_err(|_| Error::Unavailable)?);
        let code = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(&encoded));
        if code.len() > MAX_INVITATION_BYTES {
            return Err(Error::Unavailable);
        }
        let key = seal(&ticket.secret);
        self.update(|state| {
            state.grants.retain(|_, grant| {
                grant.expires_at.saturating_add(REMEMBER_INVITATION_SECONDS) >= now
            });
            if state.grants.len() >= MAX_INVITATIONS || state.grants.contains_key(&key) {
                return Err(Error::Unavailable);
            }
            state.grants.insert(
                key,
                Grant {
                    expires_at,
                    role,
                    used: false,
                },
            );
            Ok(())
        })?;
        Ok(Invitation { code, expires_at })
    }

    /// Atomically consumes the invitation and registers the authenticated peer.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid, expired or used invitation or storage failure.
    pub fn pair(&self, peer: &str, code: &str, label: &str, now: u64) -> Result<Device, Error> {
        let _: EndpointId = peer.parse().map_err(|_| Error::Unauthorized)?;
        let ticket: InvitationCode = code.parse()?;
        if ticket.daemon().id != self.daemon {
            return Err(Error::InvalidInvitation);
        }
        self.update(|state| {
            let grant = state
                .grants
                .get_mut(&seal(&ticket.0.secret))
                .ok_or(Error::InvalidInvitation)?;
            if grant.expires_at != ticket.expires_at() {
                return Err(Error::InvalidInvitation);
            }
            if now >= grant.expires_at {
                return Err(Error::InvitationExpired);
            }
            if grant.used {
                return Err(Error::InvitationUsed);
            }
            if let Some(device) = state.devices.get(peer) {
                return Err(if device.status == DeviceStatus::Revoked {
                    Error::Revoked
                } else {
                    Error::AlreadyPaired
                });
            }
            if state.devices.len() >= MAX_DEVICES {
                return Err(Error::Unavailable);
            }
            let device = Device {
                id: peer.to_owned(),
                label: label.to_owned(),
                last_seen: Some(now),
                status: DeviceStatus::Active,
                role: grant.role,
            };
            grant.used = true;
            state.devices.insert(peer.to_owned(), device.clone());
            Ok(device)
        })
    }

    /// Checks current device status and records last-seen time at most once per minute.
    ///
    /// # Errors
    ///
    /// Returns an error for a revoked or unpaired device, or unavailable state.
    pub fn authenticate(&self, peer: &str, now: u64) -> Result<Device, Error> {
        let mut state = self.lock()?;
        let mut device = active(&state, peer)?.clone();
        if device
            .last_seen
            .is_none_or(|last| now >= last.saturating_add(60))
        {
            let mut updated = state.clone();
            device.last_seen = Some(now);
            updated.devices.insert(peer.to_owned(), device.clone());
            self.save(&mut state, updated)?;
        }
        Ok(device)
    }

    /// Rechecks access without changing the last-seen time.
    ///
    /// # Errors
    ///
    /// Returns an error for a revoked or unpaired device, or unavailable state.
    pub fn check(&self, peer: &str) -> Result<(), Error> {
        let state = self.lock()?;
        active(&state, peer).map(|_| ())
    }

    /// Lists paired and revoked records.
    ///
    /// # Errors
    ///
    /// Returns an error if registry state is unavailable.
    pub fn list(&self) -> Result<Vec<Device>, Error> {
        Ok(self.lock()?.devices.values().cloned().collect())
    }

    /// Updates a device label.
    ///
    /// # Errors
    ///
    /// Returns an error if the device is absent or the update cannot be saved.
    pub fn rename(&self, peer: &str, label: &str) -> Result<Device, Error> {
        self.update(|state| {
            let device = state.devices.get_mut(peer).ok_or(Error::NotFound)?;
            label.clone_into(&mut device.label);
            Ok(device.clone())
        })
    }

    /// Disables the paired identity and retains a permanent revocation record.
    ///
    /// # Errors
    ///
    /// Returns an error if the device is absent or the update cannot be saved.
    pub fn revoke(&self, peer: &str) -> Result<Device, Error> {
        self.update(|state| {
            let device = state.devices.get_mut(peer).ok_or(Error::NotFound)?;
            device.status = DeviceStatus::Revoked;
            Ok(device.clone())
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>, Error> {
        self.state.lock().map_err(|_| Error::Unavailable)
    }

    fn update<T>(&self, change: impl FnOnce(&mut State) -> Result<T, Error>) -> Result<T, Error> {
        let mut state = self.lock()?;
        let mut updated = state.clone();
        let result = change(&mut updated)?;
        self.save(&mut state, updated)?;
        Ok(result)
    }

    fn save(&self, state: &mut State, updated: State) -> Result<(), Error> {
        let parent = self.path.parent().ok_or(Error::Unavailable)?;
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(Error::Storage)?;
        serde_json::to_writer(&mut file, &updated).map_err(|_| Error::Unavailable)?;
        file.flush().map_err(Error::Storage)?;
        file.as_file().sync_all().map_err(Error::Storage)?;
        file.persist(&self.path)
            .map_err(|error| Error::Storage(error.error))?;
        *state = updated;
        #[cfg(unix)]
        File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(Error::Storage)?;
        Ok(())
    }
}

fn active<'a>(state: &'a State, peer: &str) -> Result<&'a Device, Error> {
    let device = state.devices.get(peer).ok_or(Error::Unauthorized)?;
    if device.status != DeviceStatus::Active {
        return Err(Error::Revoked);
    }
    Ok(device)
}

fn seal(secret: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest(&SHA256, secret.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SecretKey;

    #[test]
    fn invite_expiry_enrollment_replay_and_revocation_survive_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("devices.json");
        let daemon = SecretKey::from_bytes(&[1; 32]).public();
        let address = EndpointAddr::new(daemon).with_ip_addr("127.0.0.1:41641".parse()?);
        let peer = SecretKey::from_bytes(&[2; 32]).public().to_string();
        let other = SecretKey::from_bytes(&[3; 32]).public().to_string();
        let registry = DeviceRegistry::open(path.clone(), daemon)?;
        let expired = registry.issue(address.clone(), Role::Viewer, 10, 1)?;
        assert!(matches!(
            registry.pair(&peer, &expired.code, "Test", 11),
            Err(Error::InvitationExpired)
        ));
        let invite = registry.issue(address.clone(), Role::Operator, 10, 90)?;
        drop(registry);

        let registry = DeviceRegistry::open(path.clone(), daemon)?;
        let pair = registry.pair(&peer, &invite.code, "Test", 12)?;
        assert_eq!(pair.role, Role::Operator);
        assert_eq!(registry.authenticate(&peer, 80)?.last_seen, Some(80));
        assert!(matches!(registry.check(&other), Err(Error::Unauthorized)));
        registry.rename(&peer, "Renamed")?;
        registry.revoke(&peer)?;
        drop(registry);

        let registry = DeviceRegistry::open(path, daemon)?;
        assert!(matches!(
            registry.pair(&other, &invite.code, "Other", 90),
            Err(Error::InvitationUsed)
        ));
        assert!(matches!(registry.check(&peer), Err(Error::Revoked)));
        assert_eq!(registry.list()?[0].label, "Renamed");
        let allowed = registry.issue(address, Role::Viewer, 90, 10)?;
        assert!(matches!(
            registry.pair(&peer, &allowed.code, "Test", 91),
            Err(Error::Revoked)
        ));
        assert_eq!(
            registry.pair(&other, &allowed.code, "Other", 91)?.role,
            Role::Viewer
        );
        Ok(())
    }
}
