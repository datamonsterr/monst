use std::io::{self, Write};
use std::path::PathBuf;

use clap::{Args, Subcommand};
use monst_proto::spec::{NewSpec, SpecDetail, SpecHandle, SpecKind};
use monst_store::SpecProject;

#[derive(Args)]
pub(crate) struct SpecArgs {
    /// Project root. Defaults to the nearest ancestor containing specs.
    #[arg(long, global = true, value_name = "PATH")]
    project: Option<PathBuf>,

    /// SQLite index path. Relative paths start at the project root.
    #[arg(long, global = true, value_name = "PATH")]
    database: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Author an epic, tech spec, task or criterion in the project.
    New {
        /// Node kind.
        kind: SpecKind,
        /// Unique hierarchical handle, for example E1.TS1.T2.
        handle: SpecHandle,
        /// Single-line title.
        title: String,
        /// Parent handle or ULID. Defaults to the parent encoded in the new handle.
        #[arg(long)]
        parent: Option<String>,
        /// Optional Markdown body.
        #[arg(long, default_value = "")]
        body: String,
    },
    /// List the project hierarchy.
    List,
    /// Show a node, its authored Markdown and its graph relationships.
    Show {
        /// Node handle or ULID.
        identity: String,
    },
    /// Search for a literal phrase in handles, titles and Markdown bodies.
    Search {
        /// Literal phrase to look up.
        query: String,
    },
}

impl SpecArgs {
    pub(crate) async fn run(self) -> anyhow::Result<()> {
        let root = match self.project {
            Some(root) => root,
            None => {
                let current = std::env::current_dir()?;
                current
                    .ancestors()
                    .find(|path| path.join("specs").is_dir())
                    .map_or_else(|| current.clone(), std::path::Path::to_path_buf)
            }
        };
        let project = match self.database {
            Some(database) => SpecProject::open_with_database(root, database).await?,
            None => SpecProject::open(root).await?,
        };
        match self.command {
            Command::New {
                kind,
                handle,
                title,
                parent,
                body,
            } => {
                let node = project
                    .create(NewSpec {
                        kind,
                        handle,
                        title,
                        parent,
                        body,
                    })
                    .await?;
                writeln!(
                    io::stdout().lock(),
                    "{}\t{}\t{}",
                    node.handle,
                    node.id,
                    node.path.display()
                )?;
            }
            Command::List => {
                let nodes = project.list().await?;
                let mut out = io::stdout().lock();
                for node in nodes {
                    let depth = node
                        .handle
                        .as_str()
                        .bytes()
                        .filter(|byte| *byte == b'.')
                        .count();
                    writeln!(
                        out,
                        "{}{} [{}] {}",
                        "  ".repeat(depth),
                        node.handle,
                        node.kind,
                        node.title
                    )?;
                }
            }
            Command::Show { identity } => {
                let detail = project.show(&identity).await?;
                show(io::stdout().lock(), detail)?;
            }
            Command::Search { query } => {
                let hits = project.search(&query).await?;
                let mut out = io::stdout().lock();
                for node in hits {
                    writeln!(
                        out,
                        "{}\t{}\t{}",
                        node.handle,
                        node.title,
                        node.path.display()
                    )?;
                }
            }
        }
        Ok(())
    }
}

fn show(mut out: impl Write, detail: SpecDetail) -> io::Result<()> {
    let node = detail.node;
    writeln!(out, "{} {}", node.handle, node.title)?;
    writeln!(
        out,
        "ID {}\nKind {}\nStatus {}\nSource {}",
        node.id,
        node.kind,
        node.status,
        node.path.display()
    )?;
    if let Some(parent) = detail.parent {
        writeln!(out, "Parent {} ({})", parent.handle, parent.id)?;
    }
    if !detail.children.is_empty() {
        writeln!(out, "Children")?;
        for child in detail.children {
            writeln!(
                out,
                "  {} [{}] {} ({})",
                child.handle, child.kind, child.title, child.id
            )?;
        }
    }
    if !node.body.is_empty() {
        writeln!(out, "\n{}", node.body)?;
    }
    Ok(())
}
