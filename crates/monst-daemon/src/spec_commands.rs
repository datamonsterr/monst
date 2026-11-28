use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use clap::Subcommand;
use monst_proto::spec::{SpecHandle, SpecId, SpecNode};
use monst_store::SpecProject;
use monst_trace::{GitRepository, RangeReport, TraceStore};
use monst_ui::specs::Project;

use crate::open_trace;

const BOUNDARY_FILE: &str = ".monst-trace-base";

#[derive(Debug, Subcommand)]
pub(crate) enum TraceCommand {
    /// Validate the terminal Spec trailers of one proposed commit message.
    ValidateMessage {
        /// Message file provided by Git's commit-msg hook.
        message: PathBuf,
    },
    /// Validate all reachable commits in activation-boundary..HEAD.
    VerifyRange {
        /// Override the checked-in activation boundary for a different checkout.
        #[arg(long)]
        boundary: Option<String>,
    },
    /// Rebuild the persistent trace index from the checkout and its Git history.
    Reconcile,
}

pub(crate) async fn run(
    project: SpecProject,
    repository: GitRepository,
    data_dir: Option<&Path>,
    command: TraceCommand,
) -> Result<()> {
    match command {
        TraceCommand::ValidateMessage { message } => {
            let handles = identities(project.list().await?);
            tokio::task::spawn_blocking(move || {
                let body =
                    fs::read(&message).with_context(|| format!("read {}", message.display()))?;
                let report =
                    repository.validate_message(&body, |value| resolve(&handles, value))?;
                for problem in &report.problems {
                    eprintln!("{problem}");
                }
                ensure!(
                    report.problems.is_empty(),
                    "commit Spec trailer validation failed"
                );
                Ok(())
            })
            .await?
        }
        TraceCommand::VerifyRange { boundary } => {
            let handles = identities(project.list().await?);
            tokio::task::spawn_blocking(move || {
                let boundary = match boundary {
                    Some(boundary) => boundary,
                    None => fs::read_to_string(repository.root().join(BOUNDARY_FILE))
                        .with_context(|| format!("read {BOUNDARY_FILE} or pass --boundary"))?,
                };
                let RangeReport {
                    boundary,
                    head,
                    commits,
                } = repository.validate_range(boundary.trim(), |value| resolve(&handles, value))?;
                ensure!(
                    !commits.is_empty(),
                    "{boundary}..{head} contains no delivery commits"
                );
                let mut failures = 0;
                for commit in &commits {
                    if !commit.report.problems.is_empty() {
                        failures += 1;
                    }
                    for problem in &commit.report.problems {
                        eprintln!("{}: {problem}", commit.id);
                    }
                }
                if failures > 0 {
                    bail!(
                        "{failures} of {} commits failed in {boundary}..{head}",
                        commits.len()
                    );
                }
                eprintln!("Validated {} commits in {boundary}..{head}", commits.len());
                Ok(())
            })
            .await?
        }
        TraceCommand::Reconcile => {
            let trace = open_trace(&repository, data_dir).await?;
            let data = refresh(&project, &trace, repository).await?;
            let diagnostics = trace.diagnostics().await?;
            for entry in &diagnostics {
                let line = entry
                    .line
                    .map_or_else(String::new, |line| format!(":{line}"));
                eprintln!(
                    "{}{line}: {} {:?}",
                    entry.location, entry.message, entry.value
                );
            }
            eprintln!(
                "Reconciled static trace for {} ({} diagnostics)",
                data.name,
                diagnostics.len()
            );
            Ok(())
        }
    }
}

pub(crate) async fn refresh(
    project: &SpecProject,
    trace: &TraceStore,
    repository: GitRepository,
) -> Result<Project> {
    let handles = identities(project.list().await?);
    let name = project
        .root()
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("Local project");
    trace
        .reconcile(repository.clone(), move |value| resolve(&handles, value))
        .await?;
    let revision = tokio::task::spawn_blocking(move || repository.head()).await??;
    Ok(Project {
        id: "local".to_owned(),
        name: name.to_owned(),
        revision,
        work_available: false,
    })
}

fn identities(nodes: Vec<SpecNode>) -> BTreeMap<SpecHandle, SpecId> {
    nodes
        .into_iter()
        .map(|node| (node.handle, node.id))
        .collect()
}

fn resolve(handles: &BTreeMap<SpecHandle, SpecId>, input: &str) -> Option<SpecId> {
    input
        .parse::<SpecHandle>()
        .ok()
        .and_then(|handle| handles.get(&handle).cloned())
}
