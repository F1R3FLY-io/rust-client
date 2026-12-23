//! HTTP-only deploys against a local node behind a path prefix.

use axum::{
    body::Bytes,
    extract::State,
    http::{Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    Json, Router,
};
use f1r3fly_models::rust::deploy_request::DeployRequest;
use node_cli::{
    ConnectionConfig, DeployAdmissionReason, DeployOptions, Endpoint, Error,
    F1r3flyConnectionManager, QueueCongestion, SignedDeploy, SigningKey, UnsignedDeploy,
};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PRICE: &str = "18446744073709551617";

#[derive(Clone, Default)]
struct Node {
    status: Option<Value>,
    refusal: Option<(u16, &'static str)>,
    finalization: Option<(u16, Value)>,
    data: Option<(u16, Value)>,
    posts: Arc<Mutex<Vec<Value>>>,
    polls: Arc<Mutex<usize>>,
    reads: Arc<Mutex<Vec<Value>>>,
}

fn verdict(success: bool) -> Value {
    let mut parts = vec![json!({"ExprBool":{"data":success}})];
    if !success {
        parts.push(json!({"ExprString":{"data":"refused by contract"}}));
    }
    json!({
        "expr":[{"ExprTuple":{"data":parts}}],
        "block":{"blockHash":"abcd","blockNumber":101},
        "cost":0
    })
}

fn reply((code, body): (u16, Value)) -> Response {
    (StatusCode::from_u16(code).unwrap(), Json(body)).into_response()
}

async fn answer(State(node): State<Node>, method: Method, uri: Uri, body: Bytes) -> Response {
    let path = uri.path().strip_prefix("/gateway/api/").unwrap();
    match (method, path) {
        (Method::GET, "status") => Json(node.status.unwrap_or_else(status_body)).into_response(),
        (Method::POST, "deploy") => {
            let request: Value = serde_json::from_slice(&body).unwrap();
            let id = request["signature"].as_str().unwrap().to_string();
            node.posts.lock().unwrap().push(request);
            match node.refusal {
                Some((307, _)) => (
                    StatusCode::TEMPORARY_REDIRECT,
                    [("location", "/gateway/api/deploy")],
                )
                    .into_response(),
                Some((408, _)) => std::future::pending().await,
                Some((200, _)) => Json("another deploy").into_response(),
                Some((code, "deploy_queue_full")) => (
                    StatusCode::from_u16(code).unwrap(),
                    [("retry-after", "12")],
                    Json(json!({
                        "error":"deploy_queue_full",
                        "message":"deploy queue is full: the validator is taking fewer deploys than arrive",
                        "cause":"validator"
                    })),
                )
                    .into_response(),
                Some((code, error)) => reply((code, json!({"error":error,"message":"refused"}))),
                None => Json(format!("Success!\nDeployId is: {id}")).into_response(),
            }
        }
        (Method::POST, "data-at-name-by-block-hash") => {
            node.reads
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&body).unwrap());
            reply(node.data.unwrap_or_else(|| (200, verdict(true))))
        }
        (Method::GET, path) => {
            let posts = node.posts.lock().unwrap();
            let id = posts[0]["signature"].as_str().unwrap();
            if path == format!("deploy-finalization-status/{id}") {
                let mut polls = node.polls.lock().unwrap();
                *polls += 1;
                if let Some(response) = node.finalization {
                    return reply(response);
                }
                if *polls == 1 {
                    return Json(json!({"state":"Pending","rejection_count":0})).into_response();
                }
                return Json(
                    json!({"state":"Finalized","latest_block_hash":"abcd","rejection_count":0}),
                )
                .into_response();
            }
            assert_eq!(path, format!("deploy/{id}"));
            Json(json!({
                "deployId":id, "blockHash":"abcd", "blockNumber":101, "timestamp":1,
                "cost":123, "errored":false, "isFinalized":true
            }))
            .into_response()
        }
        other => panic!("unexpected request: {other:?}"),
    }
}

fn status_body() -> Value {
    json!({
        "shardId":"test", "minPhloPrice":PRICE, "maxPhloLimit":60000,
        "nativeTokenDecimals":3, "latestBlockNumber":101, "deployLifespan":12,
        "lastFinalizedBlockNumber":8
    })
}

fn key() -> SigningKey {
    SigningKey::from_hex(&"01".repeat(32)).unwrap()
}

fn signed() -> SignedDeploy {
    let options = DeployOptions {
        phlo_price: PRICE.parse().unwrap(),
        timestamp: Some(123),
        expiration: Some(9876543210),
        ..Default::default()
    };
    UnsignedDeploy::new("Nil", &options, 100, "test")
        .unwrap()
        .sign(key().secret_key())
}

impl Node {
    #[cfg(feature = "cli")]
    async fn cli(&self, args: &[&str]) -> std::process::Output {
        let manager = self.serve().await;
        tokio::time::timeout(
            Duration::from_secs(15),
            tokio::process::Command::new(env!("CARGO_BIN_EXE_node_cli"))
                .args(args)
                .args([
                    "--submit-http",
                    "--http",
                    &manager.http().endpoint().to_string(),
                    "--check-interval",
                    "0",
                    "--max-wait",
                    "2",
                ])
                .env_clear()
                .env("FIREFLY_PRIVATE_KEY", "01".repeat(32))
                .env("NO_PROXY", "127.0.0.1")
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap()
    }

    async fn serve(&self) -> F1r3flyConnectionManager {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http = Endpoint::parse(&format!(
            "http://{}/gateway",
            listener.local_addr().unwrap()
        ))
        .unwrap()
        .with_request_timeout(Duration::from_secs(1));
        let app = Router::new().fallback(answer).with_state(self.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let mut config =
            ConnectionConfig::new(Endpoint::parse("http://127.0.0.1:1").unwrap(), http, key());
        config.poll_interval_secs = 0;
        config.finalization_timeout_secs = 2;
        F1r3flyConnectionManager::new(config).unwrap()
    }
}

#[tokio::test]
async fn unusable_status_cannot_supply_a_signing_height_or_price() {
    for (field, value) in [
        ("latestBlockNumber", Value::Null),
        ("latestBlockNumber", json!(0)),
        ("deployLifespan", Value::Null),
        ("deployLifespan", json!(1)),
        ("maxPhloLimit", json!(-1)),
        ("minPhloPrice", json!("1.5")),
        ("shardId", json!("")),
    ] {
        let mut status = status_body();
        status[field] = value;
        let node = Node {
            status: Some(status),
            ..Default::default()
        };
        assert!(
            node.serve().await.http().deploy_status(None).await.is_err(),
            "{field}"
        );
    }
}

#[cfg(feature = "cli")]
#[tokio::test]
async fn contract_commands_sign_from_http_status_without_a_grpc_server() {
    for (args, term) in [
        (&["bond-validator", "--stake", "23"][..], "23n"),
        (&["unbond-validator"], "withdraw"),
        (
            &[
                "transfer",
                "--amount",
                "2",
                "--whole-tokens",
                "--to-address",
                "111127RX5ZgiAdRaQy4AWy57RdvAAckdELReEBxzvWYVvdnR32PiHA",
            ],
            "2000",
        ),
    ] {
        let node = Node::default();
        let output = node.cli(args).await;
        assert!(output.status.success(), "{args:?} {output:?}");
        let posts = node.posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        let data = &posts[0]["data"];
        assert_eq!(data["shardId"], "test");
        assert_eq!(data["validAfterBlockNumber"], 100);
        assert_eq!(data["phloPrice"], PRICE);
        assert_eq!(data["phloLimit"], 60000);
        assert!(data["term"].as_str().unwrap().contains(term));
        assert_eq!(node.reads.lock().unwrap().len(), 1);
    }
}

#[cfg(feature = "cli")]
#[tokio::test]
async fn a_fresh_refusal_stops_before_polling_or_reading_the_contract() {
    let node = Node {
        refusal: Some((400, "illegal_argument")),
        ..Default::default()
    };
    let output = node.cli(&["unbond-validator", "--shard-id", "test"]).await;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("illegal_argument"));
    assert_eq!(node.posts.lock().unwrap().len(), 1);
    assert_eq!(*node.polls.lock().unwrap(), 0);
    assert!(node.reads.lock().unwrap().is_empty());
}

#[cfg(feature = "cli")]
#[tokio::test]
async fn finalization_alone_never_confirms_a_bond() {
    let mut empty = verdict(true);
    empty["expr"] = json!([]);
    for (data, reason) in [
        (verdict(false), "refused by contract"),
        (empty, "nothing on the deployId channel"),
    ] {
        let node = Node {
            data: Some((200, data)),
            ..Default::default()
        };
        let output = node.cli(&["bond-validator", "--stake", "23"]).await;
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(reason),
            "{output:?}"
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains("Bonding complete"));
        assert_eq!(node.posts.lock().unwrap().len(), 1);
    }
}

#[cfg(feature = "cli")]
#[tokio::test]
async fn a_wrong_shard_or_fee_stops_the_command_before_submission() {
    for (flag, value) in [
        ("--shard-id", "other"),
        ("--phlo-price", "2"),
        ("--max-phlo-price", "2"),
        ("--phlo-limit", "60001"),
    ] {
        let node = Node::default();
        let output = node.cli(&["unbond-validator", flag, value]).await;
        assert!(!output.status.success(), "{flag}");
        assert!(node.posts.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn the_node_verifies_the_same_deploy_and_the_client_reads_its_finalized_channel() {
    for refusal in [None, Some((409, "duplicate_deploy"))] {
        let node = Node {
            refusal,
            ..Default::default()
        };
        let manager = node.serve().await;
        let deploy = signed();
        let result = manager.submit_http_and_wait(&deploy).await.unwrap();
        assert_eq!(result.deploy_id, deploy.id());
        assert_eq!(result.detail.unwrap().cost, 123);
        node_cli::pos::parse_pos_call_result(&result.data.unwrap()).unwrap();
        let posts = node.posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        let body = &posts[0];
        assert_eq!(body["data"]["phloPrice"], PRICE);
        assert_eq!(body["data"]["expiration_timestamp"], 9876543210_i64);
        assert_eq!(body["signature"], deploy.id());
        assert_eq!(body["deployer"], manager.get_public_key_hex());
        assert_eq!(body["sigAlgorithm"], "secp256k1");
        serde_json::from_value::<DeployRequest>(body.clone())
            .unwrap()
            .to_signed()
            .unwrap();
        assert_eq!(*node.polls.lock().unwrap(), 2);
        assert_eq!(
            *node.reads.lock().unwrap(),
            [json!({
                "name":{"UnforgDeploy":{"data":deploy.id()}},
                "blockHash":"abcd","usePreStateHash":false
            })]
        );
    }
}

#[tokio::test]
async fn each_http_refusal_preserves_its_meaning_and_never_resubmits() {
    use DeployAdmissionReason::*;
    for (status, code, expected) in [
        (503, "deploy_pool_busy", Some(PoolBusy)),
        (503, "deploy_admission_busy", Some(AdmissionBusy)),
        (413, "deploy_too_large", Some(TooLarge)),
        (400, "deploy_expired", Some(Expired)),
        (400, "invalid_deploy_window", Some(OutsideWindow)),
        (503, "validator_not_bonded", None),
        (400, "rholang_bad_term", None),
        (400, "illegal_argument", None),
    ] {
        let node = Node {
            refusal: Some((status, code)),
            ..Default::default()
        };
        let error = node
            .serve()
            .await
            .http()
            .submit(&signed())
            .await
            .unwrap_err();
        match (expected, error) {
            (
                Some(expected),
                Error::DeployAdmissionRefused {
                    deploy_id, reason, ..
                },
            ) => {
                assert_eq!(reason, expected);
                assert_eq!(deploy_id, signed().id());
            }
            (None, Error::NodeRejected { message, .. }) => assert!(message.contains(code)),
            (_, other) => panic!("{code}: {other:?}"),
        }
        assert_eq!(node.posts.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn a_full_deploy_queue_keeps_its_cause_and_wait() {
    let node = Node {
        refusal: Some((503, "deploy_queue_full")),
        ..Default::default()
    };
    let error = node
        .serve()
        .await
        .http()
        .submit(&signed())
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            Error::DeployAdmissionRefused {
                reason: DeployAdmissionReason::QueueFull,
                congestion: Some(QueueCongestion::Validator),
                retry_after: Some(wait),
                ..
            } if wait == Duration::from_secs(12)
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_timeout_redirect_or_wrong_deploy_id_never_replays_a_post() {
    for status in [408, 307, 200] {
        let node = Node {
            refusal: Some((status, "")),
            ..Default::default()
        };
        let error = node
            .serve()
            .await
            .submit_http_and_wait(&signed())
            .await
            .unwrap_err();
        assert!(matches!(
            (status, error),
            (408, Error::Transport { .. })
                | (307, Error::Http { status: 307, .. })
                | (200, Error::Decode { .. })
        ));
        assert_eq!(node.posts.lock().unwrap().len(), 1);
        assert_eq!(*node.polls.lock().unwrap(), 0);
    }
}

#[tokio::test]
async fn only_a_finalized_verdict_with_a_block_allows_reading_data() {
    for (code, body) in [
        (404, json!({})),
        (200, json!({})),
        (200, json!({"state":"Finalized","rejection_count":0})),
        (200, json!({"state":"Failed","rejection_count":0})),
        (200, json!({"state":"Expired","rejection_count":0})),
        (200, json!({"state":"Rejected","rejection_count":0})),
    ] {
        let node = Node {
            finalization: Some((code, body.clone())),
            ..Default::default()
        };
        let error = node
            .serve()
            .await
            .submit_http_and_wait(&signed())
            .await
            .unwrap_err();
        assert!(matches!(
            (code, body["state"].as_str(), error),
            (404, _, Error::NodeTooOld { .. })
                | (200, None, Error::FinalizationTimeout { .. })
                | (_, Some("Finalized"), Error::Decode { .. })
                | (_, Some("Failed"), Error::DeployFailed { .. })
                | (_, Some("Expired"), Error::DeployExpired { .. })
                | (_, Some("Rejected"), Error::DeployRejected { .. })
        ));
        assert!(node.reads.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn failed_data_reads_keep_the_finalized_deploy_id() {
    let mut wrong_block = verdict(true);
    wrong_block["block"]["blockHash"] = json!("eeee");
    for data in [
        (404, json!({})),
        (200, json!({"expr":"bad"})),
        (200, wrong_block),
    ] {
        let node = Node {
            data: Some(data),
            ..Default::default()
        };
        let result = node
            .serve()
            .await
            .submit_http_and_wait(&signed())
            .await
            .unwrap();
        assert!(
            matches!(result.data, Err(Error::DeployResultUnreadable { deploy_id, .. }) if deploy_id == signed().id())
        );
        assert_eq!(node.posts.lock().unwrap().len(), 1);
    }
}
