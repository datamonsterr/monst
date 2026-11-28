use std::{
    io::{self, Write},
    net::SocketAddr,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use bytes::Bytes;
use clap::{Args, Subcommand};
use futures_util::StreamExt;
use http::{Method, Request, header};
use http_body_util::{BodyExt, Full};
use hyper_util::rt::TokioIo;
use monst_proto::sessions::{
    CommandReceipt, CommandRequest, ProjectKey, RequestKey, RunKey, SessionCommand, SessionFrame,
    SessionSnapshot, TaskKey,
};
use serde::de::DeserializeOwned;
use tokio::net::TcpStream;

#[derive(Args)]
pub(crate) struct SessionArgs {
    /// Address of the local session daemon.
    #[arg(long, global = true, default_value = "127.0.0.1:7824")]
    daemon: SocketAddr,
    /// Project to inspect or operate.
    #[arg(long, global = true, default_value = "local")]
    project: ProjectKey,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read the latest session graph state.
    List,
    /// Stream typed snapshots and session events as newline-delimited JSON.
    Watch,
    /// Stage an approved task.
    Start {
        task: TaskKey,
        #[arg(long)]
        request_id: RequestKey,
    },
    /// Pause an active worker.
    Pause {
        run: RunKey,
        #[arg(long)]
        request_id: RequestKey,
    },
    /// Resume a paused or recoverable worker.
    Resume {
        run: RunKey,
        #[arg(long)]
        request_id: RequestKey,
    },
    /// Cancel a session.
    Cancel {
        run: RunKey,
        #[arg(long)]
        request_id: RequestKey,
    },
    /// Revalidate and integrate a queued worktree.
    Integrate {
        run: RunKey,
        #[arg(long)]
        request_id: RequestKey,
    },
    /// Reconcile a previously submitted command by its original request ID.
    Receipt { request_id: RequestKey },
}

impl SessionArgs {
    pub(crate) async fn run(self) -> Result<()> {
        ensure!(
            self.daemon.ip().is_loopback(),
            "the session CLI requires a loopback daemon"
        );
        let path = format!("/api/projects/{}/sessions", self.project);
        if let Command::Watch = self.command {
            return watch(self.daemon, &path).await;
        }
        match self.command {
            Command::List => {
                output(&json::<SessionSnapshot>(self.daemon, Method::GET, &path, None).await?)
            }
            Command::Receipt { request_id } => output(
                &json::<CommandReceipt>(
                    self.daemon,
                    Method::GET,
                    &format!("{path}/commands/{request_id}"),
                    None,
                )
                .await?,
            ),
            action => {
                let request = action.intent().context("expected a session mutation")?;
                let payload = Bytes::from(serde_json::to_vec(&request)?);
                output(
                    &json::<CommandReceipt>(
                        self.daemon,
                        Method::POST,
                        &format!("{path}/commands"),
                        Some(payload),
                    )
                    .await?,
                )
            }
        }
    }
}

impl Command {
    fn intent(self) -> Option<CommandRequest> {
        let (request_id, command) = match self {
            Self::Start { task, request_id } => (request_id, SessionCommand::Start { task }),
            Self::Pause { run, request_id } => (request_id, SessionCommand::Pause { run }),
            Self::Resume { run, request_id } => (request_id, SessionCommand::Resume { run }),
            Self::Cancel { run, request_id } => (request_id, SessionCommand::Cancel { run }),
            Self::Integrate { run, request_id } => (request_id, SessionCommand::Integrate { run }),
            _ => return None,
        };
        Some(CommandRequest {
            request_id,
            command,
        })
    }
}

async fn json<T: DeserializeOwned>(
    daemon: SocketAddr,
    method: Method,
    path: &str,
    body: Option<Bytes>,
) -> Result<T> {
    tokio::time::timeout(Duration::from_secs(10), async {
        let stream = TcpStream::connect(daemon)
            .await
            .context("contact the local session daemon")?;
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .context("contact the local session daemon")?;
        tokio::spawn(async move {
            let _ = conn.await;
        });

        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, daemon.to_string());
        let payload = if let Some(bytes) = body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Full::new(bytes)
        } else {
            Full::new(Bytes::new())
        };
        let response = sender
            .send_request(builder.body(payload)?)
            .await
            .context("contact the local session daemon")?;
        let status = response.status();
        let bytes = response.into_body().collect().await?.to_bytes();
        if !status.is_success() {
            let message = String::from_utf8_lossy(&bytes);
            anyhow::bail!("session daemon returned {status}: {message}");
        }
        serde_json::from_slice(&bytes).context("decode the session response")
    })
    .await
    .context("contact the local session daemon")?
}

async fn watch(daemon: SocketAddr, path: &str) -> Result<()> {
    let address = format!("ws://{daemon}{path}/events");
    let (mut stream, _) = tokio::time::timeout(
        Duration::from_secs(10),
        tokio_tungstenite::connect_async(address),
    )
    .await
    .context("connect to session events")??;
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    loop {
        tokio::select! {
            result = &mut interrupt => { result?; break; }
            frame = stream.next() => {
                let Some(frame) = frame else { break };
                let frame = frame?;
                if frame.is_close() { break; }
                if frame.is_text()
                    && let Ok(text) = frame.to_text()
                {
                    output(&serde_json::from_str::<SessionFrame>(text)?)?;
                }
            }
        }
    }
    Ok(())
}

fn output(value: &impl serde::Serialize) -> Result<()> {
    let mut writer = io::stdout().lock();
    serde_json::to_writer(&mut writer, value)?;
    writeln!(writer)?;
    writer.flush()?;
    Ok(())
}
