use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

use anyhow::{Context, Result, anyhow};
use monst_net::remote::{Preferences, Project, ProjectId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Deserialize, Serialize)]
struct State {
    projects: BTreeMap<String, Project>,
    preferences: BTreeMap<String, Preferences>,
}

pub struct Storage {
    path: PathBuf,
    state: Mutex<State>,
}

impl Storage {
    pub fn open(path: PathBuf) -> Result<Self> {
        let state = match File::open(&path) {
            Ok(file) => serde_json::from_reader(file).context("Read remote service state")?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => State::default(),
            Err(error) => return Err(error).context("Open remote service state"),
        };
        Ok(Self {
            path,
            state: Mutex::new(state),
        })
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        let state = self
            .state
            .lock()
            .map_err(|_| anyhow!("Remote state lock failed"))?;
        Ok(state.projects.values().cloned().collect())
    }

    pub fn project(&self, id: &ProjectId) -> Result<Option<Project>> {
        let state = self
            .state
            .lock()
            .map_err(|_| anyhow!("Remote state lock failed"))?;
        Ok(state.projects.get(&id.0).cloned())
    }

    pub fn register(&self, project: Project) -> Result<()> {
        self.update(|state| {
            state.projects.insert(project.id.0.clone(), project);
        })
    }

    pub fn preferences(&self, device_id: &str) -> Result<Preferences> {
        let state = self
            .state
            .lock()
            .map_err(|_| anyhow!("Remote state lock failed"))?;
        Ok(state
            .preferences
            .get(device_id)
            .copied()
            .unwrap_or_default())
    }

    pub fn set_preferences(&self, device_id: &str, preferences: Preferences) -> Result<()> {
        self.update(|state| {
            state.preferences.insert(device_id.to_owned(), preferences);
        })
    }

    fn update(&self, modify: impl FnOnce(&mut State)) -> Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| anyhow!("Remote state lock failed"))?;
        let mut updated = state.clone();
        modify(&mut updated);
        let parent = self
            .path
            .parent()
            .context("Remote state requires a parent directory")?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut file, &updated)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist(&self.path)?;
        *state = updated;
        sync_directory(parent)?;
        Ok(())
    }
}

pub fn private_directory(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub fn service_lock(path: &Path) -> Result<File> {
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.try_lock()
        .context("Another remote service owns this data directory")?;
    Ok(lock)
}

fn sync_directory(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_and_preferences_survive_reopen() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("state.json");
        let storage = Storage::open(path.clone())?;
        let project = Project {
            id: ProjectId("work".into()),
            label: "Work".into(),
        };
        storage.register(project.clone())?;
        storage.set_preferences("device-a", Preferences { enabled: true })?;
        drop(storage);

        let restored = Storage::open(path)?;
        assert_eq!(restored.project(&project.id)?, Some(project));
        assert!(restored.preferences("device-a")?.enabled);
        assert!(!restored.preferences("device-b")?.enabled);
        Ok(())
    }

    #[test]
    fn service_owner_is_exclusive() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("owner.lock");
        let lock = service_lock(&path)?;
        assert!(service_lock(&path).is_err());
        drop(lock);
        service_lock(&path)?;
        Ok(())
    }
}
