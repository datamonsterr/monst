use std::{collections::BTreeSet, path::PathBuf, process::Stdio, time::Duration};

use futures_util::StreamExt as _;
use monst_proto::sessions::{Claim, SessionDecision, Usage};
use monst_proto::spec::SpecId;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::AsyncWriteExt as _,
    process::{Child, Command},
    sync::mpsc,
};
use tokio_util::{
    codec::{FramedRead, LinesCodec},
    sync::CancellationToken,
};

use crate::{Harness, HarnessError, WorkerEvent, WorkerLaunch, WorkerOutcome};

const LINE_CAP: usize = 1024 * 1024;
const OUTPUT_CAP: usize = 2048;

/// A local Claude Code CLI executable and per-attempt deadline.
pub struct Claude {
    executable: PathBuf,
    deadline: Duration,
}

impl Claude {
    /// Select the operator-configured Claude CLI executable.
    #[must_use]
    pub fn new(executable: PathBuf, deadline: Duration) -> Self {
        Self {
            executable,
            deadline,
        }
    }

    async fn run(
        &self,
        launch: WorkerLaunch,
        events: mpsc::Sender<WorkerEvent>,
        stop: CancellationToken,
    ) -> Result<WorkerOutcome, HarnessError> {
        if launch.model.is_empty() || launch.model.starts_with('-') {
            return Err(HarnessError::Transport(format!(
                "invalid Claude model selector {:?}",
                launch.model
            )));
        }
        if stop.is_cancelled() {
            return Ok(WorkerOutcome::Stopped);
        }
        tokio::select! {
            biased;
            result = tokio::time::timeout(self.deadline, self.attempt(launch, events, stop.clone())) => {
                result.unwrap_or_else(|_| Ok(WorkerOutcome::Failed(
                    format!("Claude attempt exceeded {} seconds", self.deadline.as_secs())
                )))
            }
        }
    }

    async fn attempt(
        &self,
        launch: WorkerLaunch,
        events: mpsc::Sender<WorkerEvent>,
        stop: CancellationToken,
    ) -> Result<WorkerOutcome, HarnessError> {
        let mut child = ManagedChild(
            self.command(&launch)
                .spawn()
                .map_err(|e| HarnessError::Transport(format!("could not start Claude: {e}")))?,
        );
        let stdout = child
            .0
            .stdout
            .take()
            .ok_or_else(|| transport("Claude stdout unavailable"))?;
        let stderr = child
            .0
            .stderr
            .take()
            .ok_or_else(|| transport("Claude stderr unavailable"))?;
        let mut input = child
            .0
            .stdin
            .take()
            .ok_or_else(|| transport("Claude stdin unavailable"))?;
        let prompt = json!({"type":"user","message":{"role":"user","content":[{"type":"text","text":launch.prompt}]}});
        let input_result = input.write_all(format!("{prompt}\n").as_bytes()).await;
        drop(input);

        let mut stdout = FramedRead::new(stdout, LinesCodec::new_with_max_length(LINE_CAP));
        let mut stderr = FramedRead::new(stderr, LinesCodec::new_with_max_length(LINE_CAP));
        let mut stdout_live = true;
        let mut stderr_live = true;
        let mut last_error = None;
        let mut reported_init = false;
        while stdout_live || stderr_live {
            tokio::select! {
                biased;
                () = stop.cancelled() => {
                    #[cfg(unix)]
                    child.kill_group();
                    let _ = child.0.start_kill();
                    let _ = tokio::time::timeout(Duration::from_secs(5), child.0.wait()).await;
                    return Ok(WorkerOutcome::Stopped);
                }
                line = stdout.next(), if stdout_live => {
                    let Some(line) = line else {
                        stdout_live = false;
                        continue;
                    };
                    let line = line.map_err(|e| transport(format!("Claude stdout: {e}")))?;
                    let Ok(frame) = serde_json::from_str::<Value>(&line) else { continue };
                    let (observations, outcome) = parse_frame(&frame, &launch, &mut reported_init);
                    for event in observations {
                        if events.send(event).await.is_err() {
                            #[cfg(unix)]
                            child.kill_group();
                            let _ = child.0.start_kill();
                            let _ = tokio::time::timeout(Duration::from_secs(5), child.0.wait()).await;
                            return Ok(WorkerOutcome::Stopped);
                        }
                    }
                    if let Some(outcome) = outcome {
                        #[cfg(unix)]
                        child.kill_group();
                        let _ = tokio::time::timeout(Duration::from_secs(2), child.0.wait()).await;
                        return Ok(outcome);
                    }
                }
                line = stderr.next(), if stderr_live => {
                    match line {
                        Some(Ok(line)) if !line.trim().is_empty() => {
                            last_error = Some(clean(&line, &launch));
                        }
                        Some(Err(error)) => {
                            return Err(transport(format!("Claude stderr: {error}")));
                        }
                        Some(Ok(_)) => {}
                        None => stderr_live = false,
                    }
                }
            }
        }
        #[cfg(unix)]
        child.kill_group();
        let status = child
            .0
            .wait()
            .await
            .map_err(|e| transport(format!("Claude wait: {e}")))?;
        let reason = last_error
            .or_else(|| input_result.err().map(|e| format!("Claude input: {e}")))
            .unwrap_or_else(|| format!("Claude exited with {status} before emitting a result"));
        Ok(rejected(reason, None))
    }

    fn command(&self, launch: &WorkerLaunch) -> Command {
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&launch.worktree)
            .env_clear()
            .envs(std::env::vars_os().filter(|(key, _)| {
                key.to_str().is_some_and(|key| {
                    matches!(
                        key,
                        "PATH"
                            | "HOME"
                            | "USER"
                            | "LOGNAME"
                            | "LANG"
                            | "TERM"
                            | "TMPDIR"
                            | "TZ"
                            | "SSL_CERT_FILE"
                            | "SSL_CERT_DIR"
                    ) || key.starts_with("LC_")
                })
            }))
            .env("CLAUDE_CONFIG_DIR", &launch.account_directory)
            .args([
                "-p",
                "--verbose",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--no-session-persistence",
                "--permission-mode",
                "dontAsk",
                "--disable-slash-commands",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--mcp-config",
                r#"{"mcpServers":{}}"#,
                "--model",
                &launch.model,
            ]);
        let enabled_tools: BTreeSet<&str> = launch
            .tools
            .iter()
            .map(|tool| tool.split_once('(').map_or(tool.as_str(), |(name, _)| name))
            .collect();
        if enabled_tools.is_empty() {
            command.args(["--tools", ""]);
        } else {
            command.arg("--tools").args(enabled_tools);
            command.arg("--allowedTools").args(&launch.tools);
        }
        #[cfg(unix)]
        command.process_group(0);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }
}

impl Harness for Claude {
    fn execute(
        &self,
        launch: WorkerLaunch,
        events: mpsc::Sender<WorkerEvent>,
        stop: CancellationToken,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<WorkerOutcome, HarnessError>> + Send + '_>>
    {
        Box::pin(self.run(launch, events, stop))
    }
}

struct ManagedChild(Child);

impl ManagedChild {
    #[cfg(unix)]
    fn kill_group(&self) {
        use nix::{
            sys::signal::{Signal, killpg},
            unistd::Pid,
        };

        if let Some(pid) = self.0.id().and_then(|pid| i32::try_from(pid).ok()) {
            let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
        }
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.kill_group();
        let _ = self.0.start_kill();
    }
}

#[derive(Deserialize)]
#[serde(tag = "operation", deny_unknown_fields)]
enum Emission {
    #[serde(rename = "plan.step")]
    Checkpoint {
        step: String,
        #[serde(default)]
        criteria: Vec<SpecId>,
        claim: Claim,
    },
    #[serde(rename = "decision.record")]
    Decision {
        scope: String,
        summary: String,
        adr: Option<PathBuf>,
    },
}

fn parse_frame(
    frame: &Value,
    launch: &WorkerLaunch,
    reported_init: &mut bool,
) -> (Vec<WorkerEvent>, Option<WorkerOutcome>) {
    match frame["type"].as_str() {
        Some("system") if frame["subtype"] == "init" && !*reported_init => {
            *reported_init = true;
            (vec![WorkerEvent::Ready], None)
        }
        Some("assistant") => {
            let mut events = Vec::new();
            for item in frame["message"]["content"].as_array().into_iter().flatten() {
                if item["type"] == "text"
                    && let Some(text) = item["text"].as_str()
                {
                    for line in text.lines().filter(|line| !line.trim().is_empty()) {
                        events.push(parse_text(line, launch));
                    }
                }
            }
            (events, None)
        }
        Some("rate_limit_event") => {
            let info = &frame["rate_limit_info"];
            let outcome =
                matches!(info["status"].as_str(), Some("rejected" | "exceeded")).then(|| {
                    WorkerOutcome::RateLimited {
                        reason: "Claude rejected this attempt due to its account usage limit"
                            .into(),
                        until_ms: info["resetsAt"]
                            .as_u64()
                            .map(|seconds| seconds.saturating_mul(1000)),
                    }
                });
            (vec![], outcome)
        }
        Some("result") => {
            let usage = &frame["usage"];
            let cost = frame["total_cost_usd"]
                .as_f64()
                .filter(|value| value.is_finite() && *value >= 0.0)
                .unwrap_or(0.0);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "nonnegative rounded provider currency; conversion saturates"
            )]
            let cost_microusd = (cost * 1_000_000.0).round() as u64;
            let input_tokens = usage["input_tokens"]
                .as_u64()
                .unwrap_or(0)
                .saturating_add(usage["cache_creation_input_tokens"].as_u64().unwrap_or(0))
                .saturating_add(usage["cache_read_input_tokens"].as_u64().unwrap_or(0));
            let usage = Usage {
                input_tokens,
                output_tokens: usage["output_tokens"].as_u64().unwrap_or(0),
                cost_microusd,
            };
            let mut events = vec![WorkerEvent::Usage(usage)];
            let output = frame["result"].as_str();
            if !*reported_init && frame["subtype"] == "success" {
                events.insert(0, WorkerEvent::Ready);
            }
            let outcome = if frame["subtype"] == "success" && frame["is_error"] != true {
                if let Some(text) = output {
                    events.push(WorkerEvent::Output(clean(text, launch)));
                }
                WorkerOutcome::Complete
            } else {
                let reason = frame["errors"]
                    .as_array()
                    .and_then(|errors| errors.first())
                    .and_then(Value::as_str)
                    .or(output)
                    .or_else(|| frame["subtype"].as_str())
                    .unwrap_or("Claude reported an unspecified failure");
                rejected(clean(reason, launch), None)
            };
            (events, Some(outcome))
        }
        _ => (vec![], None),
    }
}

fn parse_text(line: &str, launch: &WorkerLaunch) -> WorkerEvent {
    let line = line.trim().trim_start_matches('`');
    match line
        .strip_prefix("MONST ")
        .and_then(|raw| serde_json::from_str(raw).ok())
    {
        Some(Emission::Checkpoint {
            step,
            criteria,
            claim,
        }) => WorkerEvent::Checkpoint {
            step: clean(&step, launch),
            criteria,
            claim,
        },
        Some(Emission::Decision {
            scope,
            summary,
            adr,
        }) => WorkerEvent::Decision(SessionDecision {
            scope: clean(&scope, launch),
            summary: clean(&summary, launch),
            adr,
        }),
        None => WorkerEvent::Output(clean(line, launch)),
    }
}

fn rejected(reason: String, until_ms: Option<u64>) -> WorkerOutcome {
    let normalized = reason.to_ascii_lowercase();
    let has_429 = normalized.match_indices("429").any(|(index, _)| {
        let before = normalized[..index].chars().next_back();
        let after = normalized[index + 3..].chars().next();
        let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    });
    if [
        "rate limit",
        "rate_limit",
        "usage limit",
        "quota",
        "resource_exhausted",
        "insufficient funds",
        "insufficient account funds",
        "too many requests",
    ]
    .iter()
    .any(|needle| normalized.contains(needle))
        || has_429
    {
        WorkerOutcome::RateLimited { reason, until_ms }
    } else {
        WorkerOutcome::Failed(reason)
    }
}

fn clean(text: &str, launch: &WorkerLaunch) -> String {
    let directory = launch.account_directory.to_string_lossy();
    let text = if directory.is_empty() {
        text.to_owned()
    } else {
        text.replace(directory.as_ref(), "[account directory]")
    };
    let mut hide_next = false;
    let mut result = String::new();
    for word in text.split_whitespace() {
        let token = word.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        let secret = hide_next
            || [
                "sk-ant-",
                "sk-",
                "ghp_",
                "github_pat_",
                "xox",
                "eyJ",
                "AIza",
            ]
            .iter()
            .any(|prefix| token.starts_with(prefix))
            || token.to_ascii_lowercase().starts_with("authorization:");
        hide_next =
            token.eq_ignore_ascii_case("bearer") || token.eq_ignore_ascii_case("authorization:");
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(if secret { "[redacted]" } else { word });
        if result.len() >= OUTPUT_CAP {
            result.truncate(result.floor_char_boundary(OUTPUT_CAP));
            break;
        }
    }
    result
}

fn transport(error: impl Into<String>) -> HarnessError {
    HarnessError::Transport(error.into())
}
