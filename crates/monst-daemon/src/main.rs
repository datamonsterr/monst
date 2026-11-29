#![forbid(unsafe_code)]

mod remote_sessions;
mod spec_commands;
mod spec_viewer;

use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use monst_daemon::sessions::{SessionAccess, SessionRuntime};
use monst_store::SpecProject;
use monst_trace::{GitRepository, TraceStore};

use spec_commands::TraceCommand;

#[derive(Debug, Parser)]
#[command(about = "Monst's local spec viewer, MCP server, and trace commands")]
struct Arguments {
    /// The checkout to attach. A subdirectory resolves to its Git worktree root.
    #[arg(long, global = true, default_value = ".")]
    project: PathBuf,
    /// Local directory for persistent project and trace indexes.
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// Address for the local spec viewer.
    #[arg(long, default_value = "127.0.0.1:7824")]
    listen: SocketAddr,
    /// Owner-managed configuration for approved Monstrator sessions.
    #[arg(long)]
    sessions: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Speak Model Context Protocol over standard input and output.
    Mcp,
    /// Validate Git trailers or reconcile the static trace database.
    Trace {
        #[command(subcommand)]
        command: TraceCommand,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let repository =
        tokio::task::spawn_blocking(move || GitRepository::open(&arguments.project)).await??;
    let data_dir = if let Some(path) = arguments.data_dir {
        tokio::fs::create_dir_all(&path).await?;
        Some(tokio::fs::canonicalize(path).await?)
    } else {
        None
    };
    let project = if let Some(directory) = &data_dir {
        SpecProject::open_with_database(repository.root(), directory.join("spec.sqlite")).await?
    } else {
        SpecProject::open(repository.root()).await?
    };
    match arguments.command {
        Some(Command::Trace { command }) => {
            spec_commands::run(project, repository, data_dir.as_deref(), command).await
        }
        Some(Command::Mcp) => {
            let trace = open_trace(&repository, data_dir.as_deref()).await?;
            Ok(monst_mcp::serve_stdio(project, trace, repository).await?)
        }
        None => {
            serve(
                project,
                repository,
                arguments.listen,
                arguments.sessions,
                data_dir,
            )
            .await
        }
    }
}

async fn open_trace(repository: &GitRepository, data_dir: Option<&Path>) -> Result<TraceStore> {
    if let Some(directory) = data_dir {
        return Ok(TraceStore::open(&directory.join("trace.sqlite")).await?);
    }
    let repository = repository.clone();
    let metadata = tokio::task::spawn_blocking(move || repository.git_dir()).await??;
    Ok(TraceStore::open(&metadata.join("monst-trace.sqlite")).await?)
}

async fn serve(
    project: SpecProject,
    repository: GitRepository,
    listen: SocketAddr,
    sessions: Option<PathBuf>,
    data_dir: Option<PathBuf>,
) -> Result<()> {
    ensure!(
        listen.ip().is_loopback(),
        "the local viewer requires a loopback listen address"
    );
    let trace = open_trace(&repository, data_dir.as_deref()).await?;
    let mut project_data = spec_commands::refresh(&project, &trace, repository).await?;
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .context("bind the local viewer")?;
    let address = listener.local_addr()?;
    let mut session_navigation = None;
    let runtime = if let Some(path) = sessions {
        let runtime = SessionRuntime::open(path).await?;
        let access = SessionAccess::read(project_data.id.parse()?);
        project_data.work_available = runtime.snapshot(&access).await.is_ok();
        if project_data.work_available {
            session_navigation = Some((runtime.clone(), access));
        }
        Some(runtime)
    } else {
        None
    };
    let mut router = spec_viewer::router(project, trace, project_data, session_navigation);
    if let Some(runtime) = &runtime {
        router = router.merge(runtime.router(address)?);
    }
    if let Some(path) =
        std::env::var_os("MONST_REMOTE_BRIDGE_TOKEN_FILE").filter(|value| !value.is_empty())
    {
        let runtime = runtime
            .as_ref()
            .context("the remote session bridge requires --sessions")?;
        router = router
            .merge(remote_sessions::router(runtime.clone(), address, Path::new(&path)).await?);
    }
    eprintln!("Monst is ready at http://{address}");
    let shutdown_runtime = runtime.clone();
    let result = axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal().await;
        if let Some(runtime) = shutdown_runtime {
            runtime.shutdown().await;
        }
    })
    .await
    .context("serve the local workspace");
    if let Some(runtime) = runtime {
        runtime.shutdown().await;
    }
    result
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}
