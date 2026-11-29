//! One bounded bidirectional QUIC stream per application request.

use std::{path::Path, time::Duration};

use iroh::{Endpoint, endpoint::presets};
use tokio::time::timeout;

use crate::{EndpointAddr, EndpointId, Error, RelayMode, SecretKey};

pub const ALPN: &[u8] = b"monst/remote/1";
pub const MAX_REQUEST_BYTES: usize = 16 * 1024;
pub const MAX_REPLY_BYTES: usize = 256 * 1024;

pub struct Client {
    endpoint: Endpoint,
}

impl Client {
    /// Opens a client endpoint from its durable device key.
    ///
    /// # Errors
    ///
    /// Returns an error for unavailable identity storage or a failed endpoint bind.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling a bind may leave a complete identity file for the next attempt.
    pub async fn bind(identity_path: &Path) -> Result<Self, Error> {
        Self::with_key(load_identity(identity_path)?, RelayMode::Default).await
    }

    /// Opens an endpoint with explicit key and relay configuration.
    ///
    /// # Errors
    ///
    /// Returns an error if iroh fails to bind.
    ///
    /// # Cancellation safety
    ///
    /// Cancelling a bind drops the incomplete endpoint.
    pub async fn with_key(key: SecretKey, relay_mode: RelayMode) -> Result<Self, Error> {
        let endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(key)
            .relay_mode(relay_mode)
            .bind()
            .await
            .map_err(|_| Error::Transport)?;
        Ok(Self { endpoint })
    }

    /// The public Ed25519 identity used for the device's QUIC handshakes.
    #[must_use]
    pub fn id(&self) -> EndpointId {
        self.endpoint.id()
    }

    /// Exchanges a bounded request and response with the pinned daemon identity.
    ///
    /// # Errors
    ///
    /// Returns a frame, transport, or timeout error. Application errors are in the response.
    ///
    /// # Cancellation safety
    ///
    /// Cancellation can occur after the server receives the request. Reconcile a mutation by its
    /// original request identity before deciding whether to submit again.
    pub async fn request(&self, daemon: EndpointAddr, payload: &[u8]) -> Result<Vec<u8>, Error> {
        if payload.len() > MAX_REQUEST_BYTES {
            return Err(Error::FrameTooLarge);
        }
        timeout(Duration::from_secs(22), async {
            let connection = self
                .endpoint
                .connect(daemon, ALPN)
                .await
                .map_err(|_| Error::Transport)?;
            let result = async {
                let (mut send, mut recv) =
                    connection.open_bi().await.map_err(|_| Error::Transport)?;
                send.write_all(payload)
                    .await
                    .map_err(|_| Error::Transport)?;
                send.finish().map_err(|_| Error::Transport)?;
                recv.read_to_end(MAX_REPLY_BYTES)
                    .await
                    .map_err(|_| Error::Transport)
            }
            .await;
            connection.close(0u8.into(), b"request completed");
            result
        })
        .await
        .map_err(|_| Error::Timeout)?
    }

    /// Closes this endpoint and its connections.
    ///
    /// # Cancellation safety
    ///
    /// Closing starts asynchronously. Call again to wait for shutdown after cancellation.
    pub async fn close(&self) {
        self.endpoint.close().await;
    }
}

/// Loads or initializes a persistent Ed25519 identity.
///
/// # Errors
///
/// Returns an error for invalid or inaccessible identity storage.
pub fn load_identity(path: &Path) -> Result<SecretKey, Error> {
    let seed = monst_keys::load_or_create_seed(path)?;
    Ok(SecretKey::from_bytes(&seed))
}
