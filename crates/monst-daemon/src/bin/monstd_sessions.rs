//! Standalone Monstrator session daemon for E5 verification and fixture drives.

#![forbid(unsafe_code)]

use std::{net::SocketAddr, path::PathBuf};

use monst_daemon::sessions::SessionRuntime;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut sessions: Option<PathBuf> = None;
    let mut listen: SocketAddr = "127.0.0.1:7824".parse()?;

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--sessions" => {
                let value = args.next().ok_or("missing path after --sessions")?;
                sessions = Some(PathBuf::from(value));
            }
            "--listen" => {
                let value = args.next().ok_or("missing address after --listen")?;
                listen = value.parse()?;
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    let manifest = sessions.ok_or("--sessions <sessions.json> is required")?;
    let runtime = SessionRuntime::open(manifest).await?;
    let listener = tokio::net::TcpListener::bind(listen).await?;
    let addr = listener.local_addr()?;
    let router = runtime.standalone_router(addr)?;
    eprintln!("Monstrator sessions ready at http://{addr}/projects/local/work");

    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;

    runtime.shutdown().await;
    Ok(())
}
