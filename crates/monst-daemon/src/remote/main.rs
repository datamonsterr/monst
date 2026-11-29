//! Native iroh entry point for the remote daemon service.

use std::{env, ffi::OsString, fs, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, bail};
use iroh::RelayMode;
use monst_net::remote::{ProjectId, Response};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

mod bridge;
mod devices;
mod local;
mod service;
mod storage;
mod transport;

use bridge::{Disabled, HttpBridge, SessionBridge};
use local::Command;
use service::Service;

const HELP: &str = "
Usage: monstd-remote serve [--data-dir DIRECTORY]
       monstd-remote register [--data-dir DIRECTORY] PROJECT_ID LABEL
       monstd-remote invite [--data-dir DIRECTORY] [LIFETIME_SECONDS]
       monstd-remote identity [--data-dir DIRECTORY]

Set MONST_REMOTE_DATA_DIR or supply --data-dir.
";
const CONTROL_SOCKET: &str = "control.sock";

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.is_empty() || args == [OsString::from("--help")] || args == [OsString::from("-h")] {
        use std::io::Write;
        std::io::stdout().lock().write_all(HELP.as_bytes())?;
        return Ok(());
    }
    let command = args
        .remove(0)
        .into_string()
        .map_err(|_| anyhow::anyhow!("Invalid command"))?;
    let data_dir = data_directory(&mut args)?.join("remote");
    match (command.as_str(), args.as_slice()) {
        ("serve", []) => serve(data_dir).await,
        ("identity", []) => control(data_dir, Command::Identity).await,
        ("register", [project_id, label]) => {
            let id = ProjectId(text_argument(project_id)?);
            let label = text_argument(label)?;
            control(data_dir, Command::Register { id, label }).await
        }
        ("invite", [] | [_]) => {
            let ttl_seconds = args
                .first()
                .map(text_argument)
                .transpose()?
                .map_or(Ok(300), |value| value.parse())
                .context("Invitation lifetime must be in seconds")?;
            control(data_dir, Command::Invite { ttl_seconds }).await
        }
        _ => bail!("Invalid arguments. See monstd-remote --help."),
    }
}

fn text_argument(input: &OsString) -> Result<String> {
    input
        .to_str()
        .map(str::to_owned)
        .context("This argument requires UTF-8 text")
}

fn data_directory(args: &mut Vec<OsString>) -> Result<PathBuf> {
    if args.first().is_some_and(|arg| arg == "--data-dir") {
        args.remove(0);
        if args.is_empty() {
            bail!("Supply a directory after --data-dir");
        }
        return Ok(PathBuf::from(args.remove(0)));
    }
    env::var_os("MONST_REMOTE_DATA_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .context("Set MONST_REMOTE_DATA_DIR or supply --data-dir")
}

fn configured_bridge() -> Result<Box<dyn SessionBridge>> {
    let Some(url) = env::var_os("MONST_REMOTE_BRIDGE_URL").filter(|value| !value.is_empty()) else {
        return Ok(Box::new(Disabled));
    };
    let url = url.to_str().context("Remote bridge URL must be UTF-8")?;
    let token_path = env::var_os("MONST_REMOTE_BRIDGE_TOKEN_FILE")
        .filter(|value| !value.is_empty())
        .context("Configure MONST_REMOTE_BRIDGE_TOKEN_FILE for the session bridge")?;
    let metadata =
        fs::symlink_metadata(&token_path).context("Inspect local session bridge token file")?;
    anyhow::ensure!(
        metadata.is_file() && metadata.len() <= 1024,
        "Invalid private bridge token file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        #[allow(clippy::verbose_bit_mask)]
        let owner_only = metadata.permissions().mode() & 0o077 == 0;
        anyhow::ensure!(owner_only, "Bridge token file must be owner-readable only");
    }
    let token = fs::read_to_string(token_path).context("Read local session bridge token")?;
    Ok(Box::new(HttpBridge::new(url, &token)?))
}

async fn serve(data_dir: PathBuf) -> Result<()> {
    storage::private_directory(&data_dir).context("Prepare the private remote data directory")?;
    let _owner = storage::service_lock(&data_dir.join("owner.lock"))?;
    let store = storage::Storage::open(data_dir.join("service.json"))?;
    let bridge = configured_bridge()?;
    let port = env::var("MONST_REMOTE_PORT")
        .map_or(Ok(0), |value| value.parse())
        .context("MONST_REMOTE_PORT must be a UDP port number")?;
    let mode = match env::var("MONST_REMOTE_DIRECT_ONLY").as_deref() {
        Ok("1") => RelayMode::Disabled,
        Ok("0") | Err(env::VarError::NotPresent) => RelayMode::Default,
        _ => bail!("MONST_REMOTE_DIRECT_ONLY must be 0 or 1"),
    };
    let key = devices::daemon_key(&data_dir)?;
    let endpoint = transport::bind(key, port, mode).await?;
    let access = devices::open(&data_dir, endpoint.clone())?;
    let service = Arc::new(Service::new(
        endpoint.id().to_string(),
        access,
        store,
        bridge,
    ));
    #[cfg(unix)]
    let local = local::Control::bind(data_dir.join(CONTROL_SOCKET))?;
    let shutdown = CancellationToken::new();
    let remote_service = transport::run(&endpoint, service.clone(), shutdown.clone());
    tokio::pin!(remote_service);
    #[cfg(unix)]
    let local_service = local.run(service, shutdown.clone());
    #[cfg(not(unix))]
    let local_service = std::future::pending::<Result<()>>();
    tokio::pin!(local_service);
    eprintln!("Monst remote listener ready");
    tokio::select! {
        result = stop_signal() => {
            shutdown.cancel();
            tokio::join!(remote_service, local_service).1?;
            result
        }
        () = &mut remote_service => {
            shutdown.cancel();
            local_service.await
        }
        result = &mut local_service => {
            shutdown.cancel();
            remote_service.await;
            result
        }
    }
}

async fn stop_signal() -> Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result?,
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}

#[cfg(unix)]
async fn control(data_dir: PathBuf, command: Command) -> Result<()> {
    use std::io::Write;
    let reply = local::invoke(&data_dir.join(CONTROL_SOCKET), &command).await?;
    match serde_json::from_slice::<Response<Value>>(&reply)? {
        Response::Ok { .. } => {
            let mut out = std::io::stdout().lock();
            out.write_all(&reply)?;
            out.write_all(b"\n")?;
            Ok(())
        }
        Response::Error { message, .. } => bail!("{message}"),
        _ => bail!("Unexpected local response"),
    }
}

#[cfg(not(unix))]
async fn control(_data_dir: PathBuf, _command: Command) -> Result<()> {
    bail!("Local remote administration requires a Unix control socket")
}
