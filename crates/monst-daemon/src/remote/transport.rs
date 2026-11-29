use std::{net::SocketAddr, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use iroh::{
    Endpoint, RelayMode, SecretKey,
    endpoint::{Connection, presets},
};
use monst_net::transport::{ALPN, MAX_REPLY_BYTES, MAX_REQUEST_BYTES};
use tokio::{task::JoinSet, time::timeout};
use tokio_util::sync::CancellationToken;

use super::service::Service;

const MAX_CONNECTIONS: usize = 64;

pub async fn bind(key: SecretKey, port: u16, relay_mode: RelayMode) -> Result<Endpoint> {
    Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(relay_mode)
        .bind_addr(SocketAddr::from(([0; 4], port)))?
        .bind()
        .await
        .context("Bind the remote iroh endpoint")
}

pub async fn run(endpoint: &Endpoint, service: Arc<Service>, shutdown: CancellationToken) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            () = shutdown.cancelled() => break,
            incoming = endpoint.accept(), if clients.len() < MAX_CONNECTIONS => {
                let Some(incoming) = incoming else { break };
                let service = service.clone();
                clients.spawn(async move {
                    if let Ok(Ok(connection)) = timeout(Duration::from_secs(8), incoming).await {
                        handle(&connection, &service).await;
                    }
                });
            }
            _ = clients.join_next(), if !clients.is_empty() => {}
        }
    }
    endpoint.close().await;
    clients.shutdown().await;
}

async fn handle(connection: &Connection, service: &Service) {
    let peer = connection.remote_id().to_string();
    while let Ok(Ok((mut send, mut receive))) =
        timeout(Duration::from_secs(30), connection.accept_bi()).await
    {
        let reply = timeout(Duration::from_secs(12), async {
            let mut request = receive.read_to_end(MAX_REQUEST_BYTES).await.ok()?;
            let mut reply = service.request(&peer, &request).await;
            request.fill(0);
            if reply.len() > MAX_REPLY_BYTES {
                return None;
            }
            let result = send.write_all(&reply).await;
            reply.fill(0);
            result.ok()?;
            send.finish().ok()
        })
        .await;
        if !matches!(reply, Ok(Some(()))) {
            break;
        }
    }
    connection.close(0u8.into(), b"stream closed");
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use anyhow::{Result, bail};
    use iroh::{EndpointAddr, RelayMap};
    use iroh_relay::server::{RelayConfig, Server, ServerConfig};
    use monst_net::{
        InvitationCode,
        remote::{Device, ErrorCode, Invitation, Pairing, Project, ProjectId, Response, Role},
        transport::Client,
    };
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    use super::*;
    use crate::{bridge::Disabled, devices, storage::Storage};

    fn setup(endpoint: &Endpoint, root: &Path) -> Result<Arc<Service>> {
        let registry = devices::open(root, endpoint.clone())?;
        let service = Service::new(
            endpoint.id().to_string(),
            registry,
            Storage::open(root.join("service.json"))?,
            Box::new(Disabled),
        );
        Ok(Arc::new(service))
    }

    async fn exchange<T: DeserializeOwned>(
        client: &Client,
        address: &EndpointAddr,
        value: Value,
    ) -> Result<Response<T>> {
        let request = serde_json::to_vec(&value)?;
        let reply = client.request(address.clone(), &request).await?;
        Ok(serde_json::from_slice(&reply)?)
    }

    fn successful<T>(response: Response<T>) -> Result<T> {
        match response {
            Response::Ok { data } => Ok(data),
            Response::Error { code, .. } => bail!("Unexpected response: {code:?}"),
            _ => bail!("Unknown response"),
        }
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn direct_transport_pairs_authorizes_and_rejects_revoked_identity() -> Result<()> {
        let root = tempfile::tempdir()?;
        let endpoint = bind(devices::daemon_key(root.path())?, 0, RelayMode::Disabled).await?;
        let address = endpoint.addr();
        assert!(address.ip_addrs().next().is_some());
        assert!(address.relay_urls().next().is_none());
        let service = setup(&endpoint, root.path())?;
        let id = ProjectId("local".to_owned());
        service
            .register(id.clone(), "Local".to_owned())
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        let invite = service
            .bootstrap(300)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        let stop = CancellationToken::new();
        let server = tokio::spawn({
            let endpoint = endpoint.clone();
            let stop = stop.clone();
            async move { run(&endpoint, service, stop).await }
        });

        let admin = Client::with_key(SecretKey::from_bytes(&[2; 32]), RelayMode::Disabled).await?;
        let peer = Client::with_key(SecretKey::from_bytes(&[3; 32]), RelayMode::Disabled).await?;
        let projects = json!({ "op": "projects" });
        assert!(matches!(
            exchange::<Vec<Project>>(&peer, &address, projects.clone()).await?,
            Response::Error {
                code: ErrorCode::Unauthorized,
                ..
            }
        ));
        let parsed: InvitationCode = invite.code.parse()?;
        assert!(parsed.daemon().id == address.id);
        let paired = successful(
            exchange::<Pairing>(
                &admin,
                parsed.daemon(),
                json!({"op":"pair","label":"Admin fixture","invitation":invite.code}),
            )
            .await?,
        )?;
        assert_eq!(paired.device.role, Role::Admin);
        let invite = successful(
            exchange::<Invitation>(
                &admin,
                &address,
                json!({"op":"issue_invitation","role":"viewer","ttl_seconds":90}),
            )
            .await?,
        )?;
        let pair_peer = json!({"op":"pair","label":"Peer fixture","invitation":invite.code});
        let paired = successful(exchange::<Pairing>(&peer, &address, pair_peer.clone()).await?)?;
        assert_eq!(paired.device.role, Role::Viewer);
        assert!(matches!(
            exchange::<Pairing>(&peer, &address, pair_peer).await?,
            Response::Error {
                code: ErrorCode::InvitationUsed,
                ..
            }
        ));
        let visible =
            successful(exchange::<Vec<Project>>(&peer, &address, projects.clone()).await?)?;
        assert_eq!(visible.first().map(|project| &project.id), Some(&id));
        assert!(matches!(
            exchange::<Value>(
                &peer,
                &address,
                json!({"op":"intent","project_id":"local","request_id":"check",
                       "action":"start","target":{"kind":"task","id":"E5.TS1.T1"}})
            )
            .await?,
            Response::Error {
                code: ErrorCode::Forbidden,
                ..
            }
        ));
        assert!(matches!(
            exchange::<Value>(
                &admin,
                &address,
                json!({"op":"snapshot","project_id":"local"})
            )
            .await?,
            Response::Error {
                code: ErrorCode::BridgeUnavailable,
                ..
            }
        ));
        successful(
            exchange::<Device>(
                &admin,
                &address,
                json!({"op":"revoke_device","device_id":paired.device.id}),
            )
            .await?,
        )?;
        assert!(matches!(
            exchange::<Vec<Project>>(&peer, &address, projects).await?,
            Response::Error {
                code: ErrorCode::Revoked,
                ..
            }
        ));
        peer.close().await;
        admin.close().await;
        stop.cancel();
        server.await?;

        let reloaded_key = devices::daemon_key(root.path())?;
        assert!(reloaded_key.public() == address.id);
        let restored = Storage::open(root.path().join("service.json"))?;
        assert_eq!(
            restored.project(&id)?.context("restored project")?.label,
            "Local"
        );
        Ok(())
    }

    #[tokio::test]
    async fn relay_only_transport_carries_authorized_application_frames() -> Result<()> {
        let mut config = ServerConfig::default();
        config.relay = Some(RelayConfig::new(([127, 0, 0, 1], 0)));
        let relay = Server::spawn(config).await?;
        let relay_address = relay.http_addr().context("local relay address")?;
        let relay_url = format!("http://{relay_address}").parse::<iroh::RelayUrl>()?;
        let mode = RelayMode::Custom(RelayMap::from(relay_url));
        let root = tempfile::tempdir()?;
        let server_endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(devices::daemon_key(root.path())?)
            .alpns(vec![ALPN.to_vec()])
            .relay_mode(mode.clone())
            .clear_ip_transports()
            .bind()
            .await?;
        timeout(Duration::from_secs(8), server_endpoint.online()).await?;
        let address = server_endpoint.addr();
        assert!(address.ip_addrs().next().is_none());
        assert!(address.relay_urls().next().is_some());
        let service = setup(&server_endpoint, root.path())?;
        let invite = service
            .bootstrap(300)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        let stop = CancellationToken::new();
        let server = tokio::spawn({
            let stop = stop.clone();
            async move { run(&server_endpoint, service, stop).await }
        });

        let device = Client::with_key(SecretKey::from_bytes(&[9; 32]), mode).await?;
        let paired = successful(
            exchange::<Pairing>(
                &device,
                &address,
                json!({"op":"pair","label":"Relay fixture","invitation":invite.code}),
            )
            .await?,
        )?;
        assert_eq!(paired.device.role, Role::Admin);
        let projects = successful(
            exchange::<Vec<Project>>(&device, &address, json!({"op":"projects"})).await?,
        )?;
        assert_eq!(projects, []);
        device.close().await;
        stop.cancel();
        server.await?;
        relay.shutdown().await?;
        Ok(())
    }
}
