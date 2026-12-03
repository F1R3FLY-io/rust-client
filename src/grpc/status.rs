//! The deploy parameters the node advertises, from `DeployServiceV1.Status`.

use super::{rejected, F1r3flyApi};
use crate::error::{Error, Result};
use crate::f1r3fly_api::DeployParameters;
use f1r3fly_models::casper::v1::status_response;
use f1r3fly_models::casper::Status;

impl F1r3flyApi {
    async fn node_status(&self) -> Result<Status> {
        let mut client = self.deploy_client().await?;
        let response = client
            .status(())
            .await
            .map_err(|status| self.grpc_error(status))?
            .into_inner();

        match response.message {
            Some(status_response::Message::Status(status)) => Ok(status),
            Some(status_response::Message::Error(error)) => {
                Err(rejected("the status request", &error))
            }
            None => Err(Error::decode("status response", "empty message")),
        }
    }

    fn resolve_shard(&self, advertised: String) -> Result<String> {
        if advertised.trim().is_empty() {
            return self
                .configured_shard
                .clone()
                .filter(|pin| !pin.trim().is_empty())
                .ok_or_else(|| Error::NodeNotReady {
                    endpoint: self.endpoint().to_string(),
                    parameter: "shardId",
                });
        }
        if let Some(expected) = &self.configured_shard {
            if expected != &advertised {
                return Err(Error::invalid(
                    "shard ID",
                    format!(
                        "expected {expected:?}, but {} reports {advertised:?}",
                        self.endpoint()
                    ),
                ));
            }
        }
        Ok(advertised)
    }

    pub(super) async fn signing_shard(&self) -> Result<&str> {
        let shard = self
            .observed_shard
            .get_or_try_init(|| async {
                match self.node_status().await {
                    Ok(status) => self.resolve_shard(status.shard_id),
                    // Older nodes may lack the status RPC. Only an explicit pin can
                    // supply their shard; other failures propagate to the caller.
                    Err(Error::Grpc { status, .. })
                        if status.code() == tonic::Code::Unimplemented =>
                    {
                        self.resolve_shard(String::new())
                    }
                    Err(error) => Err(error),
                }
            })
            .await?;
        Ok(shard)
    }

    /// The price and phlo cap this node enforces, read over the same gRPC
    /// connection deploys use. Remember its advertised shard for signing.
    pub async fn deploy_parameters(&self) -> Result<DeployParameters> {
        let status = self.node_status().await?;
        if !status.shard_id.trim().is_empty() {
            let first = self
                .observed_shard
                .get_or_try_init(|| async { self.resolve_shard(status.shard_id.clone()) })
                .await?;
            if first != &status.shard_id {
                return Err(Error::invalid(
                    "shard ID",
                    format!(
                        "{} changed from {first:?} to {:?}; reconnect before signing",
                        self.endpoint(),
                        status.shard_id
                    ),
                ));
            }
        }

        let min_phlo_price = if status.min_phlo_price.is_empty() {
            None
        } else {
            Some(
                crate::amount::uint256(&status.min_phlo_price)
                    .map_err(|error| Error::decode("minPhloPrice", error))?,
            )
        };
        let max_phlo_limit = match status.max_phlo_limit {
            None => None,
            Some(cap) if cap <= 0 => return Err(Error::decode("maxPhloLimit", cap)),
            Some(cap) => Some(cap as u64),
        };

        Ok(DeployParameters {
            endpoint: self.endpoint().to_string(),
            min_phlo_price,
            max_phlo_limit,
            native_token_decimals: status.native_token_decimals,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::endpoint::Endpoint;
    use crate::grpc::mock_node::{ends, MockNode};
    use f1r3fly_models::casper::v1::StatusResponse;
    use f1r3fly_models::casper::Status;
    use f1r3fly_models::servicemodelapi::ServiceError;

    async fn node(response: StatusResponse) -> F1r3flyApi {
        MockNode::status(response)
            .serve(std::time::Duration::from_secs(2))
            .await
    }

    fn answering(status: Status) -> StatusResponse {
        StatusResponse {
            message: Some(status_response::Message::Status(status)),
        }
    }

    #[tokio::test]
    async fn repeated_preparations_sign_for_the_session_shard_with_one_status_request() {
        use crate::deploy::DeployOptions;
        use crate::grpc::mock_node::PROMPT_TIP;
        use std::sync::atomic::Ordering;

        for (shard, prefetch_fees) in [("city-A", true), ("city-B", false)] {
            let mock = MockNode::blocks([PROMPT_TIP; 4]).with_status(answering(Status {
                shard_id: shard.to_string(),
                ..Default::default()
            }));
            let api = mock.serve(std::time::Duration::from_secs(2)).await;
            if prefetch_fees {
                ends(api.deploy_parameters()).await.unwrap();
            }
            let clone = api.clone();
            let options = DeployOptions::default();
            let (left, right) =
                tokio::join!(api.prepare("Nil", &options), clone.prepare("Nil", &options));
            let key = secp256k1::SecretKey::from_byte_array([1; 32]).unwrap();
            for deploy in [left, right] {
                assert_eq!(deploy.unwrap().sign(&key).proto().shard_id, shard);
            }
            assert_eq!(mock.status_calls.load(Ordering::Relaxed), 1);
        }
    }

    #[tokio::test]
    async fn a_missing_shard_requires_a_pin_and_a_reported_shard_must_match_it() {
        let legacy = node(answering(Status::default())).await;
        assert!(matches!(
            legacy.signing_shard().await,
            Err(Error::NodeNotReady {
                parameter: "shardId",
                ..
            })
        ));
        assert_eq!(
            legacy
                .with_shard_id("explicit")
                .signing_shard()
                .await
                .unwrap(),
            "explicit"
        );

        let api = node(answering(Status {
            shard_id: "actual".into(),
            ..Default::default()
        }))
        .await;
        let pinned = api.clone().with_shard_id("other");
        assert!(matches!(
            pinned.signing_shard().await,
            Err(Error::InvalidInput {
                what: "shard ID",
                ..
            })
        ));
        assert_eq!(api.signing_shard().await.unwrap(), "actual");
    }

    #[tokio::test]
    async fn deploy_parameters_come_from_the_grpc_status() {
        let api = node(answering(Status {
            min_phlo_price: "18446744073709551617".to_string(),
            max_phlo_limit: Some(20_000_000),
            native_token_decimals: 18,
            ..Default::default()
        }))
        .await;

        let parameters = ends(api.deploy_parameters()).await.unwrap();
        assert_eq!(
            parameters.min_phlo_price,
            Some(18_446_744_073_709_551_617u128.into())
        );
        assert_eq!(parameters.max_phlo_limit, Some(20_000_000));
        assert_eq!(parameters.phlo_limit_cap().unwrap(), 20_000_000);
        assert_eq!(parameters.native_token_decimals, 18);
        assert_eq!(parameters.endpoint, api.endpoint().to_string());
    }

    #[tokio::test]
    async fn a_status_without_the_phlo_fields_leaves_them_unset() {
        let api = node(answering(Status::default())).await;

        let parameters = ends(api.deploy_parameters()).await.unwrap();
        assert_eq!(parameters.min_phlo_price, None);
        assert_eq!(parameters.max_phlo_limit, None);
        assert!(matches!(
            parameters.phlo_limit_cap(),
            Err(Error::NodeNotReady {
                parameter: "maxPhloLimit",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_malformed_status_is_refused() {
        for status in [
            Status {
                min_phlo_price: "-1".to_string(),
                ..Default::default()
            },
            Status {
                max_phlo_limit: Some(-1),
                ..Default::default()
            },
        ] {
            let api = node(answering(status)).await;
            assert!(matches!(
                ends(api.deploy_parameters()).await,
                Err(Error::Decode { .. })
            ));
        }
    }

    #[tokio::test]
    async fn a_node_refusal_is_reported_as_such() {
        let api = node(StatusResponse {
            message: Some(status_response::Message::Error(ServiceError {
                messages: vec!["not ready".to_string()],
            })),
        })
        .await;

        assert!(matches!(
            ends(api.deploy_parameters()).await,
            Err(Error::NodeRejected {
                operation: "the status request",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_silent_node_fails_the_status_call_within_its_timeout() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let endpoint = Endpoint::parse(&format!("http://127.0.0.1:{port}"))
            .unwrap()
            .with_request_timeout(std::time::Duration::from_millis(300));
        let api = F1r3flyApi::new(endpoint).unwrap();

        let started = std::time::Instant::now();
        assert!(ends(api.deploy_parameters()).await.is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }
}
