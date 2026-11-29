use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use monst_proto::sessions::{CommitId, RunKey, TaskContext};
use monst_proto::spec::{SpecHandle, SpecKind};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result,
    config::{ApprovedTask, ProjectConfig},
};

const GIT_ENV: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
    "GIT_CONFIG_COUNT",
];

fn git(dir: &Path, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .stdin(Stdio::null());
    for var in GIT_ENV {
        cmd.env_remove(var);
    }
    let result = cmd.output()?;
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        let stdout = String::from_utf8_lossy(&result.stdout);
        return Err(Error::Git(format!(
            "{}: {}",
            result.status,
            bound(if stderr.is_empty() { &stdout } else { &stderr })
        )));
    }
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

fn bound(text: &str) -> &str {
    text.trim()
        .get(..text.trim().floor_char_boundary(2048))
        .unwrap_or(text.trim())
}

fn read_commit(dir: &Path, reference: &str) -> Result<CommitId> {
    git(
        dir,
        ["rev-parse", "--verify", "--end-of-options", reference],
    )?
    .parse()
    .map_err(|error| Error::Git(format!("Git returned an invalid commit: {error}")))
}

pub(crate) fn validate_checkout(repo: &Path, target: &str) -> Result<()> {
    let root = git(repo, ["rev-parse", "--show-toplevel"])?;
    if Path::new(&root) != repo {
        return Err(Error::Config(
            "project repository must be the checkout root".into(),
        ));
    }
    let reference = format!("refs/heads/{target}");
    git(repo, ["check-ref-format", &reference])?;
    read_commit(repo, &format!("{reference}^{{commit}}"))?;
    Ok(())
}

pub(crate) fn validate_commit(repo: &Path, revision: &CommitId) -> Result<()> {
    if read_commit(repo, &format!("{revision}^{{commit}}"))? != *revision {
        return Err(Error::Git("approved revision is not a commit".into()));
    }
    Ok(())
}

pub(crate) fn validate_approval(project: &ProjectConfig, context: &TaskContext) -> Result<()> {
    let repo = &project.repository;
    validate_commit(repo, &context.revision)?;
    let target = read_commit(repo, &format!("refs/heads/{}", project.target))?;
    if !is_ancestor(repo, &context.revision, &target) {
        return Err(Error::Config(format!(
            "approved source for {} is outside the target history",
            context.task
        )));
    }
    let blob = git(
        repo,
        [
            "show",
            &format!("{}:{}", context.revision, context.spec_path.display()),
        ],
    )?;
    let nodes =
        monst_store::parse_document(&context.spec_path, blob.as_bytes()).map_err(|error| {
            Error::Config(format!(
                "could not parse approved spec for {}: {error}",
                context.task
            ))
        })?;
    let found = nodes.iter().any(|node| {
        node.kind == SpecKind::Task && node.id == context.spec_id && node.handle == context.handle
    });
    let criteria_match = context.criteria.iter().all(|id| {
        nodes.iter().any(|node| {
            node.kind == SpecKind::Criterion
                && &node.id == id
                && node.parent_id.as_ref() == Some(&context.spec_id)
        })
    });
    if !found || !criteria_match {
        return Err(Error::Config(format!(
            "task or criterion identity for {} does not match its approved Git revision",
            context.task
        )));
    }
    for adr in &context.adrs {
        git(
            repo,
            [
                "cat-file",
                "-e",
                &format!("{}:{}", context.revision, adr.display()),
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn worktree_path(root: &Path, run: &RunKey, attempt: u32) -> PathBuf {
    root.join(format!("{run}-{attempt}"))
}

pub(crate) fn prepare_worktree(
    project: &ProjectConfig,
    root: &Path,
    run: &RunKey,
    attempt: u32,
    commit: &CommitId,
) -> Result<PathBuf> {
    let path = worktree_path(root, run, attempt);
    let branch = format!("monst/{run}-{attempt}");
    let arguments = [
        OsString::from("worktree"),
        OsString::from("add"),
        OsString::from("-b"),
        branch.into(),
        path.as_os_str().to_owned(),
        OsString::from(commit.as_str()),
    ];
    validate_commit(&project.repository, commit)?;
    git(&project.repository, arguments)?;
    Ok(path)
}

pub(crate) fn snapshot(path: &Path, handle: &SpecHandle, title: &str) -> Result<CommitId> {
    if !git(path, ["status", "--porcelain=v1", "--untracked-files=all"])?.is_empty() {
        git(path, ["add", "--all", "--", "."])?;
        if !git(path, ["diff", "--cached", "--name-only"])?.is_empty() {
            git(
                path,
                [
                    "-c",
                    "user.name=Monstrator",
                    "-c",
                    "user.email=monstrator@localhost",
                    "commit",
                    "-m",
                    title,
                    "-m",
                    &format!("Spec: {handle}"),
                ],
            )?;
        }
    }
    read_commit(path, "HEAD")
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Prepared {
    pub target: CommitId,
    pub commit: CommitId,
}

pub(crate) fn rebase(
    project: &ProjectConfig,
    task: &ApprovedTask,
    path: &Path,
) -> Result<Prepared> {
    let target = read_commit(
        &project.repository,
        &format!("refs/heads/{}", project.target),
    )?;
    if !is_ancestor(&project.repository, &task.context.revision, &target) {
        return Err(Error::Git(
            "approved revision is outside target history".into(),
        ));
    }
    if !git(path, ["status", "--porcelain=v1"])?.is_empty() {
        return Err(Error::Git(
            "completed worktree has uncommitted changes".into(),
        ));
    }
    let fork = git(path, ["merge-base", "HEAD", target.as_str()])?;
    if let Err(error) = git(path, ["rebase", "--onto", target.as_str(), &fork]) {
        let _ = git(path, ["rebase", "--abort"]);
        return Err(error);
    }
    Ok(Prepared {
        target,
        commit: read_commit(path, "HEAD")?,
    })
}

pub(crate) fn verify_worktree(path: &Path, prepared: &Prepared) -> Result<()> {
    if read_commit(path, "HEAD")? != prepared.commit
        || !git(path, ["status", "--porcelain=v1"])?.is_empty()
    {
        return Err(Error::Git(
            "an integration check changed the verified checkout".into(),
        ));
    }
    Ok(())
}

pub(crate) fn fast_forward(project: &ProjectConfig, prepared: &Prepared) -> Result<()> {
    let repo = &project.repository;
    if !git(repo, ["status", "--porcelain=v1"])?.is_empty() {
        return Err(Error::Git("target checkout has uncommitted changes".into()));
    }
    let branch = git(repo, ["symbolic-ref", "--short", "HEAD"])?;
    if branch != project.target {
        return Err(Error::Git(format!(
            "target checkout is on {branch}, expected {}",
            project.target
        )));
    }
    if read_commit(repo, "HEAD")? != prepared.target {
        return Err(Error::Git(
            "target advanced after rebase and checks; retry integration".into(),
        ));
    }
    git(repo, ["merge", "--ff-only", "--", prepared.commit.as_str()])?;
    Ok(())
}

pub(crate) fn was_integrated(project: &ProjectConfig, prepared: &Prepared) -> bool {
    read_commit(
        &project.repository,
        &format!("refs/heads/{}", project.target),
    )
    .is_ok_and(|head| is_ancestor(&project.repository, &prepared.commit, &head))
}

fn is_ancestor(repo: &Path, older: &CommitId, newer: &CommitId) -> bool {
    git(
        repo,
        [
            "merge-base",
            "--is-ancestor",
            older.as_str(),
            newer.as_str(),
        ],
    )
    .is_ok()
}

pub(crate) async fn checks(task: &ApprovedTask, cwd: &Path) -> Result<()> {
    for check in &task.checks {
        let mut command = tokio::process::Command::new(&check.executable);
        command
            .current_dir(cwd)
            .args(&check.args)
            .env_clear()
            .envs(std::env::vars_os().filter(|(key, _)| {
                key.to_str().is_some_and(|key| {
                    matches!(
                        key,
                        "PATH" | "HOME" | "LANG" | "TMPDIR" | "RUSTUP_HOME" | "CARGO_HOME"
                    ) || key.starts_with("LC_")
                })
            }))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command.spawn().map_err(|error| {
            Error::Git(format!("check {} could not start: {error}", check.label))
        })?;
        let result = tokio::time::timeout(Duration::from_secs(120), child.wait()).await;
        if result.is_err() {
            #[cfg(unix)]
            if let Some(pid) = child.id().and_then(|id| i32::try_from(id).ok()) {
                use nix::{
                    sys::signal::{Signal, killpg},
                    unistd::Pid,
                };
                let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
            }
            let _ = child.kill().await;
        }
        let status =
            result.map_err(|_| Error::Git(format!("check {} timed out", check.label)))??;
        if !status.success() {
            return Err(Error::Git(format!(
                "check {} failed with {status}",
                check.label
            )));
        }
    }
    Ok(())
}
