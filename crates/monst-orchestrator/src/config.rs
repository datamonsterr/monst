use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

use monst_proto::{
    sessions::{AccountAlias, ProjectKey, TaskContext},
    spec::SpecKind,
};
use serde::Deserialize;

use crate::{Error, Result, git};

/// Local operator configuration. The network command protocol cannot import approvals.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    pub state_directory: PathBuf,
    pub worktree_directory: PathBuf,
    pub projects: Vec<ProjectConfig>,
    pub accounts: Vec<AccountConfig>,
    #[serde(default = "default_parallelism")]
    pub parallelism: usize,
}

const fn default_parallelism() -> usize {
    4
}

/// Repository and approval manifest imported by the local daemon operator.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub project: ProjectKey,
    pub repository: PathBuf,
    pub target: String,
    pub tasks: Vec<ApprovedTask>,
}

/// Operating authority and approved context bound to a source revision.
#[derive(Clone, Debug, Deserialize, serde::Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ApprovedTask {
    pub context: TaskContext,
    pub approval: LocalApproval,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub checks: Vec<IntegrationCheck>,
}

/// Explicit local approval imported at daemon startup.
#[derive(Clone, Debug, Deserialize, serde::Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LocalApproval {
    pub approved_by: String,
    pub approved_at_ms: u64,
}

/// Locally authorized executable check. No shell expansion is performed.
#[derive(Clone, Debug, Deserialize, serde::Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IntegrationCheck {
    pub label: String,
    pub executable: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Local provider configuration. The config directory is never stored in a session record.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountConfig {
    pub alias: AccountAlias,
    pub directory: PathBuf,
    pub model: String,
    pub projects: BTreeSet<ProjectKey>,
    #[serde(default = "yes")]
    pub available: bool,
    #[serde(default = "default_capacity")]
    pub capacity: usize,
    #[serde(default)]
    pub priority: i32,
    pub headroom_percent: Option<u8>,
}

const fn yes() -> bool {
    true
}
const fn default_capacity() -> usize {
    1
}

/// Updated project eligibility accepted from the local account manager.
#[derive(Clone, Debug, Deserialize, serde::Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AccountPolicy {
    pub available: bool,
    pub projects: BTreeSet<ProjectKey>,
}

impl Configuration {
    pub(crate) fn validate(&mut self) -> Result<()> {
        if !(1..=32).contains(&self.parallelism) {
            return Err(Error::Config("parallelism must be between 1 and 32".into()));
        }
        self.state_directory = prepare_directory(&self.state_directory)?;
        self.worktree_directory = prepare_directory(&self.worktree_directory)?;
        let mut projects = BTreeSet::new();
        let mut repositories = BTreeSet::new();
        for project in &mut self.projects {
            project.repository = project.repository.canonicalize()?;
            if !projects.insert(project.project.clone())
                || !repositories.insert(project.repository.clone())
            {
                return Err(Error::Config(
                    "project keys and repository checkouts must be unique".into(),
                ));
            }
            if self.worktree_directory.starts_with(&project.repository)
                || self.state_directory.starts_with(&project.repository)
            {
                return Err(Error::Config(
                    "state and worktree directories must be outside the target checkout".into(),
                ));
            }
            validate_project(project)?;
        }
        let mut aliases = BTreeSet::new();
        let mut account_directories = BTreeSet::new();
        for account in &mut self.accounts {
            let directory = account.directory.canonicalize().map_err(|error| {
                Error::Config(format!(
                    "account {} provider directory unavailable: {error}",
                    account.alias
                ))
            })?;
            if !aliases.insert(&account.alias)
                || !account_directories.insert(directory.clone())
                || !directory.is_dir()
                || !account.projects.is_subset(&projects)
                || !(1..=32).contains(&account.capacity)
                || account.headroom_percent.is_some_and(|value| value > 100)
                || account.model.is_empty()
                || !account
                    .model
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
            {
                return Err(Error::Config(format!(
                    "invalid or duplicate account configuration for {}",
                    account.alias
                )));
            }
            account.directory = directory;
        }
        Ok(())
    }
}

fn prepare_directory(directory: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(directory)?;
    Ok(directory.canonicalize()?)
}

fn validate_project(project: &ProjectConfig) -> Result<()> {
    git::validate_checkout(&project.repository, &project.target)?;
    let tasks: BTreeMap<_, _> = project
        .tasks
        .iter()
        .map(|task| (&task.context.task, task))
        .collect();
    if tasks.len() != project.tasks.len() {
        return Err(Error::Config(format!(
            "duplicate task in {}",
            project.project
        )));
    }
    for task in &project.tasks {
        let context = &task.context;
        if task.approval.approved_at_ms == 0
            || task.approval.approved_by.trim().is_empty()
            || context.title.trim().is_empty()
            || context.instruction.trim().is_empty()
            || context.handle.kind() != SpecKind::Task
            || !relative_path(&context.spec_path)
            || context
                .adrs
                .iter()
                .chain(&context.traced_files)
                .any(|path| !relative_path(path))
            || context
                .dependencies
                .iter()
                .any(|key| !tasks.contains_key(key))
            || task.tools.iter().any(|tool| !tool_permission(tool))
            || task
                .checks
                .iter()
                .any(|check| check.label.trim().is_empty() || !check.executable.is_absolute())
        {
            return Err(Error::Config(format!(
                "invalid local approval or context for {}",
                context.task
            )));
        }
        git::validate_approval(project, context)?;
    }
    let mut complete = BTreeSet::new();
    while complete.len() < tasks.len() {
        let before = complete.len();
        for (key, task) in &tasks {
            if task
                .context
                .dependencies
                .iter()
                .all(|dependency| complete.contains(dependency))
            {
                complete.insert((*key).clone());
            }
        }
        if before == complete.len() {
            return Err(Error::Config(format!(
                "dependency cycle in {}",
                project.project
            )));
        }
    }
    Ok(())
}

fn tool_permission(tool: &str) -> bool {
    const BUILTINS: &[&str] = &[
        "Read",
        "Edit",
        "Write",
        "Glob",
        "Grep",
        "NotebookEdit",
        "Bash",
    ];
    match tool.split_once('(') {
        None => BUILTINS.contains(&tool) && tool != "Bash",
        Some((name, rule)) => {
            BUILTINS.contains(&name)
                && rule.ends_with(')')
                && !rule.starts_with(')')
                && !rule.contains(['\0', '\n', '\r'])
        }
    }
}

pub(crate) fn relative_path(path: &Path) -> bool {
    path.components().next().is_some()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

pub(crate) fn traced_overlap(left: &TaskContext, right: &TaskContext) -> Vec<PathBuf> {
    let mut overlap = BTreeSet::new();
    for path in &left.traced_files {
        for other in &right.traced_files {
            if path.starts_with(other) || other.starts_with(path) {
                overlap.insert(
                    std::cmp::max_by_key(path, other, |item| item.components().count()).clone(),
                );
            }
        }
    }
    overlap.into_iter().collect()
}
