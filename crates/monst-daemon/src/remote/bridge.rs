use std::{future::Future, net::IpAddr, pin::Pin, time::Duration};

use anyhow::{Context, Result, ensure};
use monst_net::remote::bridge::{AuthorizedRequest, HttpReply, Reply, VERSION};

const MAX_REPLY_BYTES: usize = 128 * 1024;

#[derive(Debug, thiserror::Error)]
#[error("The local session bridge is unavailable")]
pub struct Unavailable;

type BridgeResult<'a> = Pin<Box<dyn Future<Output = Result<Reply, Unavailable>> + Send + 'a>>;

pub trait SessionBridge: Send + Sync {
    fn request(&self, request: AuthorizedRequest) -> BridgeResult<'_>;
}

pub struct Disabled;

impl SessionBridge for Disabled {
    fn request(&self, _: AuthorizedRequest) -> BridgeResult<'_> {
        Box::pin(async { Err(Unavailable) })
    }
}

pub struct HttpBridge {
    endpoint: reqwest::Url,
    authorization: reqwest::header::HeaderValue,
    client: reqwest::Client,
}

impl HttpBridge {
    pub fn new(address: &str, token: &str) -> Result<Self> {
        let endpoint = reqwest::Url::parse(address).context("Parse local session bridge URL")?;
        let host = endpoint
            .host_str()
            .unwrap_or_default()
            .trim_matches(['[', ']']);
        ensure!(
            endpoint.scheme() == "http"
                && host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
                && endpoint.port().is_some()
                && endpoint.username().is_empty()
                && endpoint.password().is_none()
                && endpoint.query().is_none()
                && endpoint.fragment().is_none(),
            "The session bridge requires a loopback HTTP URL with an explicit port"
        );
        let token = token.trim();
        ensure!(
            (32..=512).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_graphic()),
            "The session bridge requires a 32–512 character bearer token"
        );
        let mut authorization = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))?;
        authorization.set_sensitive(true);
        // The iroh dependency enables reqwest’s provider-neutral rustls feature.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(8))
            .build()?;
        Ok(Self {
            endpoint,
            authorization,
            client,
        })
    }
}

impl SessionBridge for HttpBridge {
    fn request(&self, request: AuthorizedRequest) -> BridgeResult<'_> {
        Box::pin(async move {
            let mut response = self
                .client
                .post(self.endpoint.clone())
                .header(reqwest::header::AUTHORIZATION, self.authorization.clone())
                .json(&request)
                .send()
                .await
                .map_err(|_| Unavailable)?
                .error_for_status()
                .map_err(|_| Unavailable)?;
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| Unavailable)? {
                if body.len().saturating_add(chunk.len()) > MAX_REPLY_BYTES {
                    return Err(Unavailable);
                }
                body.extend_from_slice(&chunk);
            }
            let response: HttpReply = serde_json::from_slice(&body).map_err(|_| Unavailable)?;
            if response.version != VERSION {
                return Err(Unavailable);
            }
            Ok(response.reply)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_refuses_nonlocal_or_credential_exposing_urls() {
        let token = "synthetic-bridge-key-for-test-only";
        for address in [
            "https://127.0.0.1:8000/remote",
            "http://localhost:8000/remote",
            "http://192.0.2.10:8000/remote",
            "http://127.0.0.1/remote",
            "http://user@127.0.0.1:8000/remote",
            "http://127.0.0.1:8000/remote?secret=bad",
        ] {
            assert!(HttpBridge::new(address, token).is_err(), "{address}");
        }
        assert!(HttpBridge::new("http://127.0.0.1:8000/remote", "short").is_err());
    }

    #[tokio::test]
    async fn loopback_bridge_sends_authorized_typed_intent() -> Result<()> {
        use monst_net::remote::{
            Action, Intent, Outcome, OutcomeState, ProjectId, RequestId, Role, Target, TargetId,
            TargetKind,
            bridge::{Actor, Operation},
        };
        use tokio::{
            io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
        };

        let token = "synthetic-bridge-key-for-test-only";
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let service = HttpBridge::new(
            &format!("http://{}/internal/remote", listener.local_addr()?),
            token,
        )?;
        let runtime = tokio::spawn(async move {
            let (stream, _) = listener.accept().await?;
            let mut stream = BufReader::new(stream);
            let mut start = String::new();
            stream.read_line(&mut start).await?;
            assert_eq!(start, "POST /internal/remote HTTP/1.1\r\n");
            let mut content_length = None;
            let mut authorized = false;
            loop {
                let mut line = String::new();
                if stream.read_line(&mut line).await? == 0 {
                    anyhow::bail!("Incomplete fixture request");
                }
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.trim().split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        content_length = Some(value.trim().parse::<usize>()?);
                    }
                    if name.eq_ignore_ascii_case("authorization") {
                        authorized = value.trim() == format!("Bearer {token}");
                    }
                }
            }
            assert!(authorized);
            let mut body = vec![0; content_length.context("fixture body length")?];
            stream.read_exact(&mut body).await?;
            let request: AuthorizedRequest = serde_json::from_slice(&body)?;
            assert_eq!(request.version, VERSION);
            assert_eq!(request.actor.device_id, "synthetic-device");
            assert_eq!(request.actor.role, Role::Operator);
            assert_eq!(request.project_id.0, "fixture");
            let Operation::Intent { intent } = request.operation else {
                anyhow::bail!("Expected a typed start intent");
            };
            assert_eq!(intent.action, Action::Start);
            let body = serde_json::to_vec(&HttpReply {
                version: VERSION,
                reply: Reply::Outcome(Outcome {
                    request_id: intent.request_id,
                    state: OutcomeState::Pending,
                    message: None,
                }),
            })?;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let mut stream = stream.into_inner();
            stream.write_all(header.as_bytes()).await?;
            stream.write_all(&body).await?;
            Result::<()>::Ok(())
        });
        let id = RequestId("fixture-command".into());
        let reply = service
            .request(AuthorizedRequest::new(
                Actor {
                    device_id: "synthetic-device".into(),
                    role: Role::Operator,
                },
                ProjectId("fixture".into()),
                Operation::Intent {
                    intent: Intent {
                        request_id: id.clone(),
                        action: Action::Start,
                        target: Some(Target {
                            kind: TargetKind::Task,
                            id: TargetId("E5.TS1.T1".into()),
                        }),
                        reason: None,
                    },
                },
            ))
            .await?;
        let Reply::Outcome(outcome) = reply else {
            anyhow::bail!("Expected a typed outcome");
        };
        assert_eq!(outcome.request_id, id);
        assert_eq!(outcome.state, OutcomeState::Pending);
        runtime.await??;
        Ok(())
    }
}
