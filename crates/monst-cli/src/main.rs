//! Command-line entry point for Monst.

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
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Spec(args) => args.run().await,
    }
}
