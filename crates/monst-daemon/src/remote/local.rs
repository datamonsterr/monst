#[cfg(unix)]
use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[cfg(unix)]
use anyhow::{Context, Result, ensure};
use monst_net::remote::ProjectId;
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    task::JoinSet,
    time::timeout,
};
#[cfg(unix)]
use tokio_util::sync::CancellationToken;

#[cfg(unix)]
use super::service::{Service, encode};

#[cfg(unix)]
const MAX_REQUEST_BYTES: usize = 1024;
#[cfg(unix)]
const MAX_RESPONSE_BYTES: usize = 16 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Identity,
    Invite { ttl_seconds: u64 },
    Register { id: ProjectId, label: String },
}

#[cfg(unix)]
pub struct Control {
    listener: UnixListener,
    path: PathBuf,
}

#[cfg(unix)]
impl Control {
    pub fn bind(path: PathBuf) -> Result<Self> {
        match fs::remove_file(&path) {
            Ok(()) => (),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            Err(error) => return Err(error).context("Remove stale remote control socket"),
        }
        let listener =
            UnixListener::bind(&path).context("Bind owner-only remote control socket")?;
        let control = Self { listener, path };
        fs::set_permissions(&control.path, fs::Permissions::from_mode(0o600))?;
        Ok(control)
    }

    pub async fn run(&self, service: Arc<Service>, shutdown: CancellationToken) -> Result<()> {
        let mut clients = JoinSet::new();
        loop {
            tokio::select! {
                () = shutdown.cancelled() => break,
                connection = self.listener.accept(), if clients.len() < 8 => {
                    let (stream, _) = connection.context("Accept local remote control request")?;
                    let service = service.clone();
                    clients.spawn(async move {
                        let _ = timeout(Duration::from_secs(8), handle(stream, service)).await;
                    });
                }
                _ = clients.join_next(), if !clients.is_empty() => {}
            }
        }
        clients.shutdown().await;
        Ok(())
    }
}

#[cfg(unix)]
impl Drop for Control {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
pub async fn invoke(path: &Path, command: &Command) -> Result<Vec<u8>> {
    timeout(Duration::from_secs(15), async {
        let mut stream = UnixStream::connect(path)
            .await
            .context("Connect to the local remote service using its configured data directory")?;
        let request = serde_json::to_vec(command)?;
        stream.write_all(&request).await?;
        stream.shutdown().await?;
        let mut reply = Vec::new();
        stream
            .take((MAX_RESPONSE_BYTES + 1) as u64)
            .read_to_end(&mut reply)
            .await?;
        ensure!(
            !reply.is_empty() && reply.len() <= MAX_RESPONSE_BYTES,
            "Invalid local reply"
        );
        Ok(reply)
    })
    .await
    .context("The local remote service timed out")?
}

#[cfg(unix)]
async fn handle(mut stream: UnixStream, service: Arc<Service>) -> Result<()> {
    let mut request = Vec::new();
    (&mut stream)
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut request)
        .await?;
    ensure!(
        request.len() <= MAX_REQUEST_BYTES,
        "Local control request is too large"
    );
    let reply = match serde_json::from_slice(&request)? {
        Command::Identity => encode(Ok(service.identity())),
        Command::Invite { ttl_seconds } => encode(service.bootstrap(ttl_seconds)),
        Command::Register { id, label } => encode(service.register(id, label)),
    };
    stream.write_all(&reply).await?;
    stream.shutdown().await?;
    Ok(())
}
