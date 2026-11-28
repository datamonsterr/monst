#![forbid(unsafe_code)]

mod spec_commands;
mod spec_viewer;

use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use monst_store::SpecProject;
use monst_trace::{GitRepository, TraceStore};

use spec_commands::TraceCommand;

#[derive(Debug, Parser)]
#[command(about = "Monst's local spec viewer, MCP server, and trace commands")]
struct Arguments {
    /// The checkout to attach. A subdirectory resolves to its Git worktree root.
    #[arg(long, global = true, default_value = ".")]
    project: PathBuf,
    /// Address for the local spec viewer.
    #[arg(long, default_value = "127.0.0.1:7824")]
    listen: SocketAddr,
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
    let project = SpecProject::open(repository.root()).await?;
    match arguments.command {
        Some(Command::Trace { command }) => spec_commands::run(project, repository, command).await,
        Some(Command::Mcp) => {
            let trace = open_trace(&repository).await?;
            Ok(monst_mcp::serve_stdio(project, trace, repository).await?)
        }
        None => serve(project, repository, arguments.listen).await,
    }
}

async fn open_trace(repository: &GitRepository) -> Result<TraceStore> {
    let repository = repository.clone();
    let metadata = tokio::task::spawn_blocking(move || repository.git_dir()).await??;
    Ok(TraceStore::open(&metadata.join("monst-trace.sqlite")).await?)
}

async fn serve(project: SpecProject, repository: GitRepository, listen: SocketAddr) -> Result<()> {
    ensure!(
        listen.ip().is_loopback(),
        "the local viewer requires a loopback listen address"
    );
    let trace = open_trace(&repository).await?;
    let project_data = spec_commands::refresh(&project, &trace, repository).await?;
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .context("bind the local viewer")?;
    eprintln!("Monst is ready at http://{}", listener.local_addr()?);
    axum::serve(listener, spec_viewer::router(project, trace, project_data))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .context("serve the local viewer")
}
