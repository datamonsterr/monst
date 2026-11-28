//! Command-line entry point for Monst.

mod session;
mod spec;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "monst", about = "Work with Monst projects")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Author and query project specs.
    Spec(spec::SpecArgs),
    /// Inspect and operate approved coding-agent sessions.
    Session(session::SessionArgs),
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Spec(args) => args.run().await,
        Command::Session(args) => args.run().await,
    }
}
