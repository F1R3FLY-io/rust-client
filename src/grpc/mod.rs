//! gRPC client for the f1r3fly node

mod blocks;
mod deploy;
#[cfg(test)]
mod mock_node;
pub mod query;
mod status;

use crate::endpoint::Endpoint;
use crate::error::{Error, Result};
use f1r3fly_models::casper::v1::deploy_service_client::DeployServiceClient;
use f1r3fly_models::casper::v1::propose_service_client::ProposeServiceClient;
use secp256k1::SecretKey;
use std::sync::atomic::AtomicI64;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;
use tonic::transport::Channel;

const TIP_FLOOR_UNSET: i64 = -1;

/// Client for a node's gRPC API. Cloning shares its connection.
#[derive(Clone)]
pub struct F1r3flyApi {
    pub(crate) endpoint: Endpoint,
    channel: Arc<OnceCell<Channel>>,
    pub(crate) signing_key: Option<SecretKey>,
    pub(crate) tip_floor: Arc<AtomicI64>,
    pub(crate) exploratory_retry_budget: Option<Duration>,
    configured_shard: Option<String>,
    observed_shard: Arc<OnceCell<String>>,
}

impl F1r3flyApi {
    /// A client for `endpoint` that reads and sends signed deploys. It signs
    /// nothing until [`with_signing_key`](Self::with_signing_key) gives it a key.
    /// gRPC is served at the host's root, so an endpoint with a base path is
    /// refused.
    pub fn new(endpoint: Endpoint) -> Result<Self> {
        if endpoint.has_path() {
            return Err(Error::invalid(
                "gRPC endpoint",
                format!("{endpoint}: gRPC is served at the root, so it takes no path"),
            ));
        }
        Ok(F1r3flyApi {
            endpoint,
            channel: Arc::default(),
            signing_key: None,
            tip_floor: Arc::new(AtomicI64::new(TIP_FLOOR_UNSET)),
            exploratory_retry_budget: None,
            configured_shard: None,
            observed_shard: Arc::default(),
        })
    }

    /// Sign deploys with `signing_key`.
    pub fn with_signing_key(mut self, signing_key: &crate::SigningKey) -> Self {
        self.signing_key = Some(*signing_key.secret_key());
        self
    }

    /// Pin the signing shard. The deploy node's advertised shard must then be
    /// exactly this one, so an endpoint cannot choose where a deploy is valid.
    /// Without a pin the client signs for the shard the deploy node reports.
    pub fn with_shard_id(mut self, shard_id: impl Into<String>) -> Self {
        let pin = Some(shard_id.into());
        if self.configured_shard != pin {
            self.configured_shard = pin;
            self.observed_shard = Arc::default();
        }
        self
    }

    /// Whether the signing shard is pinned rather than taken from the node.
    pub fn shard_is_pinned(&self) -> bool {
        self.configured_shard.is_some()
    }

    /// Cap how long exploratory deploys may spend retrying capacity
    /// rejections. Without a budget the full [`crate::utils::http::EXPLORATORY_RETRY_BACKOFF`]
    /// schedule is used.
    pub fn with_exploratory_retry_budget(mut self, budget: Duration) -> Self {
        self.exploratory_retry_budget = Some(budget);
        self
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// The channel to the node, connected on first use. A failed connection
    /// is not kept, so the next call tries again.
    async fn channel(&self) -> Result<Channel> {
        self.channel
            .get_or_try_init(|| async {
                let url = self.endpoint.to_string();
                let mut endpoint = tonic::transport::Endpoint::from_shared(url.clone())
                    .map_err(|e| Error::transport(&url, e))?
                    .connect_timeout(self.endpoint.connect_timeout())
                    .timeout(self.endpoint.request_timeout());
                if let Some(tls) = self.endpoint.grpc_tls() {
                    endpoint = endpoint
                        .tls_config(tls)
                        .map_err(|e| Error::transport(&url, e))?;
                }
                endpoint
                    .connect()
                    .await
                    .map_err(|e| Error::transport(url, e))
            })
            .await
            .cloned()
    }

    pub(crate) async fn deploy_client(&self) -> Result<DeployServiceClient<Channel>> {
        Ok(DeployServiceClient::new(self.channel().await?))
    }

    pub(crate) async fn propose_client(&self) -> Result<ProposeServiceClient<Channel>> {
        Ok(ProposeServiceClient::new(self.channel().await?))
    }

    pub(crate) fn grpc_error(&self, status: tonic::Status) -> Error {
        Error::grpc(self.endpoint.to_string(), status)
    }
}

/// The node's refusal, as the `messages` of its `ServiceError`.
pub(crate) fn rejected(
    operation: &'static str,
    error: &f1r3fly_models::servicemodelapi::ServiceError,
) -> Error {
    Error::NodeRejected {
        operation,
        message: error.messages.join("; "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_grpc_endpoint_takes_no_path() {
        let endpoint = Endpoint::parse("https://proxy.example/node1").unwrap();
        assert!(matches!(
            F1r3flyApi::new(endpoint),
            Err(Error::InvalidInput {
                what: "gRPC endpoint",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_silent_node_fails_a_grpc_call_within_its_timeouts() {
        let api = F1r3flyApi::new(crate::endpoint::tests::silent_listener().await).unwrap();
        let started = Instant::now();
        assert!(api.show_main_chain(1).await.is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
