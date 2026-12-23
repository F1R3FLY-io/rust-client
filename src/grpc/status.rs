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

    /// The shard to sign for, given what the node advertises. Compared exactly,
    /// as the node compares a deploy's shard with its own.
    fn resolve_shard(&self, advertised: &str) -> Result<String> {
        if advertised.is_empty() {
            return self
                .configured_shard
                .clone()
                .ok_or_else(|| Error::ShardNotAdvertised {
                    endpoint: self.endpoint().to_string(),
                });
        }
        if let Some(expected) = &self.configured_shard {
            if expected != advertised {
                return Err(Error::ShardMismatch {
                    endpoint: self.endpoint().to_string(),
                    expected: expected.clone(),
                    advertised: advertised.to_string(),
                });
            }
        }
        Ok(advertised.to_string())
    }

    pub(super) async fn signing_status(&self) -> Result<Status> {
        match self.node_status().await {
            // A legacy node without Status still requires an explicit shard pin.
            Err(Error::Grpc { status, .. }) if status.code() == tonic::Code::Unimplemented => {
                Ok(Status::default())
            }
            result => result,
        }
    }

    /// Resolve the signing shard once, then check fresh status responses
    /// against it before using any shard-specific parameters.
    pub(super) async fn check_shard(&self, advertised: &str) -> Result<&str> {
        let current = self.resolve_shard(advertised)?;
        let first = self
            .observed_shard
            .get_or_init(|| async { current.clone() })
            .await;
        if *first != current {
            return Err(Error::ShardChanged {
                endpoint: self.endpoint().to_string(),
                previous: first.clone(),
                current,
            });
        }
        Ok(first)
    }

    /// The shard this client signs deploys for: the pin, checked against the
    /// deploy node, or else the shard the deploy node reports. Resolved once and
    /// shared by clones.
    pub async fn signing_shard(&self) -> Result<&str> {
        let shard = self
            .observed_shard
            .get_or_try_init(|| async {
                self.resolve_shard(&self.signing_status().await?.shard_id)
            })
            .await?;
        Ok(shard)
    }

    /// The price and phlo cap this node enforces, read over the same gRPC
    /// connection deploys use. Remember its advertised shard for signing, and
    /// refuse a shard that changed since the client resolved it.
    pub async fn deploy_parameters(&self) -> Result<DeployParameters> {
        let status = self.node_status().await?;
        if !status.shard_id.is_empty() {
            self.check_shard(&status.shard_id).await?;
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
    use crate::deploy::{DeployOptions, UnsignedDeploy};
    use crate::endpoint::Endpoint;
    use crate::grpc::mock_node::{ends, MockNode, PROMPT_TIP, TIP};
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
    async fn each_preparation_refreshes_status_and_uses_the_session_shard() {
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
            assert_eq!(
                mock.status_calls.load(Ordering::Relaxed),
                2 + usize::from(prefetch_fees)
            );
        }
    }

    fn pacing(next: Option<i64>) -> StatusResponse {
        answering(Status {
            shard_id: "city-A".into(),
            latest_block_number: next,
            deploy_lifespan: next.map(|_| 12),
            ..Default::default()
        })
    }

    async fn assert_prepared_at(api: &F1r3flyApi, height: i64) {
        let options = DeployOptions {
            timestamp: Some(123),
            ..Default::default()
        };
        assert_eq!(
            ends(api.prepare("Nil", &options)).await.unwrap(),
            UnsignedDeploy::new("Nil", &options, height, "city-A").unwrap()
        );
    }

    #[tokio::test]
    async fn a_fresh_client_replaces_expired_samples_with_the_dag_tip() {
        // Both streams succeed at TIP. At exactly TIP + lifespan the window is closed.
        let mock = MockNode::blocks([PROMPT_TIP; 4]).with_status(pacing(Some(TIP + 12)));
        let api = mock.serve(std::time::Duration::from_secs(2)).await;
        assert_prepared_at(&api, TIP + 11).await;

        // A later status without pacing fields still benefits from the corrected floor.
        mock.set_status(pacing(None));
        assert_prepared_at(&api.clone(), TIP + 11).await;
    }

    /// A sample that is still open but behind the DAG tip would leave the deploy
    /// only part of its window.
    #[tokio::test]
    async fn preparation_names_the_dag_tip_whenever_the_node_reports_it() {
        for (next, expected) in [
            (Some(TIP + 1), TIP),
            (Some(TIP + 11), TIP + 10),
            (None, TIP),
        ] {
            let mock = MockNode::blocks([PROMPT_TIP; 2]).with_status(pacing(next));
            let api = mock.serve(std::time::Duration::from_secs(2)).await;
            assert_prepared_at(&api, expected).await;
        }
    }

    #[tokio::test]
    async fn preparation_never_adopts_another_shards_tip() {
        let mock = MockNode::blocks([PROMPT_TIP; 4]).with_status(pacing(Some(TIP + 1)));
        let api = mock.serve(std::time::Duration::from_secs(2)).await;
        api.deploy_parameters().await.unwrap();
        mock.set_status(answering(Status {
            shard_id: "city-B".into(),
            latest_block_number: Some(TIP + 100),
            deploy_lifespan: Some(12),
            ..Default::default()
        }));
        assert!(matches!(
            api.prepare("Nil", &DeployOptions::default()).await,
            Err(Error::ShardChanged { .. })
        ));
        mock.set_status(pacing(Some(TIP + 1)));
        assert_prepared_at(&api, TIP).await;
    }

    /// A node that disagrees with the pin never changed shard; the pin is wrong
    /// for it, so a new client would fail the same way.
    #[tokio::test]
    async fn a_pinned_client_reports_a_mismatch_not_a_change() {
        let mock = MockNode::blocks([PROMPT_TIP; 4]).with_status(answering(Status {
            latest_block_number: Some(TIP + 1),
            deploy_lifespan: Some(12),
            ..Default::default()
        }));
        let api = mock
            .serve(std::time::Duration::from_secs(2))
            .await
            .with_shard_id("city-A");
        assert_prepared_at(&api, TIP).await;
        mock.set_status(answering(Status {
            shard_id: "city-B".into(),
            latest_block_number: Some(TIP + 1),
            deploy_lifespan: Some(12),
            ..Default::default()
        }));
        assert!(matches!(
            api.prepare("Nil", &DeployOptions::default()).await,
            Err(Error::ShardMismatch { ref expected, ref advertised, .. })
                if expected == "city-A" && advertised == "city-B"
        ));
    }

    #[tokio::test]
    async fn a_missing_shard_requires_a_pin_and_a_reported_shard_must_match_it() {
        let legacy = node(answering(Status::default())).await;
        assert!(matches!(
            legacy.signing_shard().await,
            Err(Error::ShardNotAdvertised { .. })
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
            Err(Error::ShardMismatch {
                ref expected,
                ref advertised,
                ..
            }) if expected == "other" && advertised == "actual"
        ));
        assert_eq!(api.signing_shard().await.unwrap(), "actual");
    }

    /// A node without the status call can only be signed for with a pin.
    #[tokio::test]
    async fn a_node_without_the_status_call_needs_a_pin() {
        let api = MockNode::default()
            .serve(std::time::Duration::from_secs(2))
            .await;

        assert!(matches!(
            ends(api.signing_shard()).await,
            Err(Error::ShardNotAdvertised { .. })
        ));
        assert_eq!(
            ends(api.with_shard_id("legacy").signing_shard())
                .await
                .unwrap(),
            "legacy"
        );
    }

    /// The node compares a deploy's shard with its own exactly, so the client
    /// does too: a pin differing only in whitespace is a different shard.
    #[tokio::test]
    async fn a_pin_is_compared_exactly() {
        let api = node(answering(Status {
            shard_id: "city-A".into(),
            ..Default::default()
        }))
        .await;
        assert!(!api.shard_is_pinned());

        let pinned = api.clone().with_shard_id("city-A");
        assert!(pinned.shard_is_pinned());
        assert_eq!(pinned.signing_shard().await.unwrap(), "city-A");
        assert!(matches!(
            api.with_shard_id(" city-A ").signing_shard().await,
            Err(Error::ShardMismatch { .. })
        ));
    }

    #[tokio::test]
    async fn a_changed_shard_requires_a_new_client() {
        let mock = MockNode::status(answering(Status {
            shard_id: "city-A".into(),
            ..Default::default()
        }));
        let api = mock.serve(std::time::Duration::from_secs(2)).await;
        ends(api.deploy_parameters()).await.unwrap();

        mock.set_status(answering(Status {
            shard_id: "city-B".into(),
            ..Default::default()
        }));
        assert!(matches!(
            ends(api.deploy_parameters()).await,
            Err(Error::ShardChanged {
                ref previous,
                ref current,
                ..
            }) if previous == "city-A" && current == "city-B"
        ));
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
