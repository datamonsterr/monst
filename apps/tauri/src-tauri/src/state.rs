use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use monst_net::{
    EndpointAddr,
    remote::{Device, ProjectId, Snapshot, Target},
    transport::Client,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;

use crate::{Failure, Result};

#[derive(Clone, Deserialize, Serialize)]
pub struct Pairing {
    pub daemon: EndpointAddr,
    pub device: Device,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Saved {
    pub generation: u64,
    pub pairing: Option<Pairing>,
    pub snapshot: Option<Snapshot>,
    pub pending: Option<Value>,
    pub biometric: bool,
    next_notice: i32,
    notices: BTreeMap<i32, Link>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Link {
    pub project_id: ProjectId,
    pub target: Target,
}

pub struct Native {
    root: PathBuf,
    pub saved: Mutex<Saved>,
    pub serial: AsyncMutex<()>,
    client: AsyncMutex<Option<(u64, Arc<Client>)>>,
    pub link: Mutex<Option<Link>>,
    unlocked: AtomicBool,
}

impl Native {
    pub fn open(root: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        }
        let saved: Saved = match File::open(root.join("client.json")) {
            Ok(file) => serde_json::from_reader(file)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Saved::default(),
            Err(error) => return Err(error),
        };
        let unlocked = AtomicBool::new(!saved.biometric);
        Ok(Self {
            root,
            saved: Mutex::new(saved),
            serial: AsyncMutex::new(()),
            client: AsyncMutex::new(None),
            link: Mutex::new(None),
            unlocked,
        })
    }

    pub fn locked(&self) -> bool {
        !self.unlocked.load(Ordering::Acquire)
    }

    pub fn unlock(&self) {
        self.unlocked.store(true, Ordering::Release);
    }

    pub fn require_unlocked(&self) -> Result<()> {
        if self.locked() {
            return Err(Failure::new("locked", "Unlock this device to continue."));
        }
        Ok(())
    }

    pub fn read(&self) -> Result<Saved> {
        self.saved
            .lock()
            .map(|state| state.clone())
            .map_err(|_| Failure::storage())
    }

    pub fn change(&self, change: impl FnOnce(&mut Saved)) -> Result<()> {
        let mut current = self.saved.lock().map_err(|_| Failure::storage())?;
        let mut next = current.clone();
        change(&mut next);
        persist(&self.root, &next).map_err(|_| Failure::storage())?;
        *current = next;
        Ok(())
    }

    pub fn revoke(&self, generation: u64) {
        if let Ok(mut saved) = self.saved.lock() {
            saved.generation = generation.saturating_add(1);
            saved.pairing = None;
            saved.snapshot = None;
            saved.pending = None;
            saved.notices.clear();
            let _ = persist(&self.root, &saved);
        }
        if let Ok(mut link) = self.link.lock() {
            *link = None;
        }
        let _ = fs::remove_file(self.identity_file(generation));
    }

    pub fn remember_notice(&self, link: Link) -> Result<i32> {
        let id = self
            .read()?
            .next_notice
            .checked_add(1)
            .ok_or_else(Failure::storage)?;
        self.change(|state| {
            state.next_notice = id;
            if state.notices.len() >= 32 {
                state.notices.pop_first();
            }
            state.notices.insert(id, link);
        })?;
        Ok(id)
    }

    pub fn consume_notice(&self, id: i32) -> Option<Link> {
        let mut link = None;
        self.change(|state| link = state.notices.remove(&id)).ok()?;
        link
    }

    fn identity_file(&self, generation: u64) -> PathBuf {
        self.root.join(format!("device-{generation}.ed25519"))
    }

    pub async fn client(&self, generation: u64) -> Result<Arc<Client>> {
        let mut client = self.client.lock().await;
        if let Some((current, client)) = client.as_ref()
            && *current == generation
        {
            return Ok(client.clone());
        }
        let next = Arc::new(
            Client::bind(&self.identity_file(generation))
                .await
                .map_err(|_| {
                    Failure::new(
                        "transport",
                        "The local device identity or connection is unavailable.",
                    )
                })?,
        );
        if let Some((_, previous)) = client.replace((generation, next.clone())) {
            previous.close().await;
        }
        Ok(next)
    }
}

fn persist(root: &Path, state: &Saved) -> io::Result<()> {
    let mut temporary = tempfile::NamedTempFile::new_in(root)?;
    serde_json::to_writer(&mut temporary, state)?;
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    temporary.persist(root.join("client.json"))?;
    #[cfg(unix)]
    File::open(root)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use monst_net::remote::{ProjectId, Snapshot};

    #[test]
    fn revoked_client_reopens_without_protected_state() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let native = Native::open(temporary.path().into())?;
        assert!(
            native
                .change(|saved| {
                    saved.snapshot = Some(Snapshot {
                        project_id: ProjectId("sample".into()),
                        project_label: "Sample".into(),
                        confirmed_at: 1,
                        sessions: vec![],
                        tasks: vec![],
                        reviews: vec![],
                        edges: vec![],
                    });
                    saved.pending = Some(serde_json::json!({"request_id":"sample-intent"}));
                })
                .is_ok()
        );
        native.revoke(0);
        let native = Native::open(temporary.path().into())?;
        let saved = native
            .read()
            .map_err(|_| io::Error::other("fixture state unavailable"))?;
        assert!(saved.snapshot.is_none());
        assert!(saved.pending.is_none());
        assert!(saved.pairing.is_none());
        assert_eq!(saved.generation, 1);
        Ok(())
    }
}
