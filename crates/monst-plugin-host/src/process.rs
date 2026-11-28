use std::{ffi::OsString, path::PathBuf, process::Stdio};

use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

use crate::{RegisterRequest, Registration, contract::MAX_EVENT_BYTES};

const MAX_FRAME_BYTES: usize = MAX_EVENT_BYTES + 1024;

/// Launch settings for a trusted native extension.
///
/// The host runs the program directly with a cleared environment, discards
/// stderr, and uses stdin and stdout for one UTF-8 JSON-RPC 2.0 message per
/// newline. Native extensions run with the daemon user's OS privileges.
///
/// The host calls `monst/register` with a [`RegisterRequest`] as `params`
/// and expects a [`Registration`] as `result`. It calls `monst/event` with a
/// [`crate::PluginEvent`] as `params` and expects a JSON `null` result. Each
/// response must carry the request ID. Frames are limited to 65 KiB.
#[derive(Clone, Debug)]
pub struct JsonRpcProcess {
    program: PathBuf,
    args: Vec<OsString>,
    directory: Option<PathBuf>,
}

impl JsonRpcProcess {
    /// Configure the executable to start on registration.
    #[must_use]
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            directory: None,
        }
    }

    /// Append one argument passed directly to the program.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Set the child's working directory. The default is the daemon's directory.
    #[must_use]
    pub fn current_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }
}

pub(crate) struct Process {
    child: Child,
    #[cfg(unix)]
    group: Option<nix::unistd::Pid>,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    sequence: u64,
}

impl Process {
    pub(crate) async fn start(
        config: JsonRpcProcess,
        request: RegisterRequest,
    ) -> Result<(Self, Registration), String> {
        let mut process = Self::spawn(config)?;
        let request = serde_json::to_string(&request).map_err(|error| error.to_string())?;
        let result = process.call("monst/register", &request).await?;
        let registration = serde_json::from_value(result).map_err(|error| error.to_string())?;
        Ok((process, registration))
    }

    fn spawn(config: JsonRpcProcess) -> Result<Self, String> {
        let mut command = Command::new(config.program);
        command
            .args(config.args)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        if let Some(directory) = config.directory {
            command.current_dir(directory);
        }
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command
            .spawn()
            .map_err(|error| format!("could not start process: {error}"))?;
        let input = child.stdin.take().ok_or("missing plugin stdin pipe")?;
        let output = child.stdout.take().ok_or("missing plugin stdout pipe")?;
        #[cfg(unix)]
        let group = child
            .id()
            .and_then(|pid| i32::try_from(pid).ok())
            .map(nix::unistd::Pid::from_raw);
        Ok(Self {
            child,
            #[cfg(unix)]
            group,
            input,
            output: BufReader::new(output),
            sequence: 0,
        })
    }

    pub(crate) async fn on_event(&mut self, event: &str) -> Result<(), String> {
        if self.call("monst/event", event).await?.is_null() {
            Ok(())
        } else {
            Err("monst/event response must have a null result".into())
        }
    }

    async fn call(&mut self, method: &'static str, params: &str) -> Result<Value, String> {
        let id = self
            .sequence
            .checked_add(1)
            .ok_or("JSON-RPC request IDs exhausted")?;
        self.sequence = id;
        let header = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":"#);
        let write_error = |error| format!("could not write JSON-RPC request: {error}");
        self.input
            .write_all(header.as_bytes())
            .await
            .map_err(write_error)?;
        self.input
            .write_all(params.as_bytes())
            .await
            .map_err(write_error)?;
        self.input.write_all(b"}\n").await.map_err(write_error)?;
        self.input.flush().await.map_err(write_error)?;

        let mut frame = Vec::new();
        (&mut self.output)
            .take(MAX_FRAME_BYTES as u64 + 1)
            .read_until(b'\n', &mut frame)
            .await
            .map_err(|error| format!("could not read JSON-RPC response: {error}"))?;
        if frame.len() > MAX_FRAME_BYTES {
            return Err("JSON-RPC response exceeded the frame size limit".into());
        }
        if frame.last() != Some(&b'\n') {
            return Err("plugin closed stdout before a complete JSON-RPC response".into());
        }
        let mut response: serde_json::Map<String, Value> = serde_json::from_slice(&frame)
            .map_err(|error| format!("invalid JSON-RPC response: {error}"))?;
        if response.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
            || response.get("id").and_then(Value::as_u64) != Some(id)
        {
            return Err("JSON-RPC response version or request ID did not match".into());
        }
        match (response.remove("result"), response.remove("error")) {
            (Some(result), None) => Ok(result),
            (None, Some(error)) => {
                let code = error
                    .get("code")
                    .and_then(Value::as_i64)
                    .ok_or("invalid JSON-RPC error code")?;
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .ok_or("invalid JSON-RPC error message")?;
                Err(format!("{method} returned error {code}: {message}"))
            }
            _ => Err("JSON-RPC response must contain exactly one of result or error".into()),
        }
    }

    pub(crate) async fn exit_reason(&mut self) -> String {
        match self.child.wait().await {
            Ok(status) => format!("plugin exited with {status}"),
            Err(error) => format!("could not wait for plugin process: {error}"),
        }
    }

    pub(crate) async fn stop(&mut self) {
        self.kill();
        let _ = self.child.wait().await;
    }

    fn kill(&mut self) {
        #[cfg(unix)]
        if let Some(group) = self.group.take() {
            use nix::sys::signal::{Signal, killpg};
            let _ = killpg(group, Signal::SIGKILL);
        }
        let _ = self.child.start_kill();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill();
    }
}
