//! Filesystem-backed Ed25519 seed storage for Monst identities.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};

use zeroize::Zeroizing;

pub type SecretSeed = Zeroizing<[u8; 32]>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("Identity storage failed")]
    Io(#[from] io::Error),
    #[error("The identity file must be a private, 32-byte seed file")]
    InvalidSeed,
    #[error("Could not generate an identity seed")]
    Random,
}

/// Loads a private seed or publishes a complete new seed atomically.
///
/// Concurrent callers obtain the same seed once one create succeeds.
///
/// # Errors
///
/// Returns an error for unavailable storage, malformed or exposed key material, or lost entropy.
pub fn load_or_create_seed(path: &Path) -> Result<SecretSeed, Error> {
    match load_seed(path) {
        Ok(seed) => return Ok(seed),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut seed = SecretSeed::new([0; 32]);
    getrandom::fill(seed.as_mut()).map_err(|_| Error::Random)?;
    let mut pending = tempfile::NamedTempFile::new_in(parent)?;
    pending.write_all(seed.as_ref())?;
    pending.as_file().sync_all()?;
    match pending.persist_noclobber(path) {
        Ok(_) => {
            #[cfg(unix)]
            File::open(parent)?.sync_all()?;
            Ok(seed)
        }
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => load_seed(path),
        Err(error) => Err(Error::Io(error.error)),
    }
}

fn load_seed(path: &Path) -> Result<SecretSeed, Error> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() != 32 {
        return Err(Error::InvalidSeed);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(Error::InvalidSeed);
        }
    }
    let mut seed = SecretSeed::new([0; 32]);
    let mut file = file;
    file.read_exact(seed.as_mut())?;
    let mut extra = [0];
    if file.read(&mut extra)? != 0 {
        return Err(Error::InvalidSeed);
    }
    Ok(seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_preserves_seed_and_invalid_seed_is_never_overwritten() -> Result<(), Error> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("identity.key");
        let seed = load_or_create_seed(&path)?;
        assert!(load_or_create_seed(&path)?.as_ref() == seed.as_ref());
        fs::write(&path, b"damaged")?;
        assert!(matches!(
            load_or_create_seed(&path),
            Err(Error::InvalidSeed)
        ));
        assert_eq!(fs::read(&path)?, b"damaged");
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn exposed_seed_is_rejected() -> Result<(), Error> {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("identity.key");
        load_or_create_seed(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
        assert!(matches!(
            load_or_create_seed(&path),
            Err(Error::InvalidSeed)
        ));
        Ok(())
    }
}
