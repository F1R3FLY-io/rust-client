//! F1r3fly API client types and re-exports
//!
//! The gRPC client is split across `grpc/` submodules:
//! - `grpc::deploy` prepare, submit, deploy, propose
//! - `grpc::query` exploratory_deploy, get_data_at_deploy_id
//! - `grpc::blocks` show_main_chain, get_blocks_by_height, is_finalized, tip sampling
//! - `grpc::status` the deploy parameters the node advertises
//!
//! The HTTP client is [`crate::node_http::NodeHttp`]. Values in results decode
//! to [`RhoValue`].

use f1r3fly_models::rhoapi::Par;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::rho_value::RhoValue;

pub use crate::grpc::F1r3flyApi;

/// A block a read ran against.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockRef {
    #[serde(rename = "blockHash")]
    pub hash: String,
    #[serde(rename = "blockNumber")]
    pub number: i64,
}

/// What an exploratory deploy returned over gRPC.
#[derive(Debug, Clone)]
pub struct ExploratoryResult {
    /// The data the term sent to the first name it declares, as in
    /// `new return in { return!(...) }`.
    pub data: Vec<Par>,
    pub block: BlockRef,
    pub cost: u64,
}

impl ExploratoryResult {
    pub fn values(&self) -> Result<Vec<RhoValue>> {
        self.data.iter().map(RhoValue::try_from).collect()
    }

    /// The one value the term returned.
    pub fn value(&self) -> Result<RhoValue> {
        match self.data.as_slice() {
            [par] => RhoValue::try_from(par),
            data => Err(Error::decode(
                "exploratory deploy result",
                format!("expected one value, got {}", data.len()),
            )),
        }
    }
}

/// What an exploratory deploy returned over HTTP, already decoded. The node's
/// HTTP encoding loses information; [`crate::rho_value`] lists what.
#[derive(Debug, Clone)]
pub struct ExploratoryValues {
    pub values: Vec<RhoValue>,
    pub block: BlockRef,
    pub cost: u64,
}

impl ExploratoryValues {
    /// Decode a `/api/explore-deploy` response.
    pub(crate) fn from_node_json(json: serde_json::Value) -> Result<Self> {
        #[derive(Deserialize)]
        struct Response {
            expr: Vec<serde_json::Value>,
            block: BlockRef,
            cost: u64,
        }
        let response: Response = serde_json::from_value(json)
            .map_err(|e| Error::decode("exploratory deploy response", e))?;
        Ok(ExploratoryValues {
            values: response
                .expr
                .iter()
                .map(RhoValue::from_node_json)
                .collect::<Result<_>>()?,
            block: response.block,
            cost: response.cost,
        })
    }

    /// The one value the term returned.
    pub fn value(&self) -> Result<&RhoValue> {
        match self.values.as_slice() {
            [value] => Ok(value),
            values => Err(Error::decode(
                "exploratory deploy result",
                format!("expected one value, got {}", values.len()),
            )),
        }
    }
}

/// The blocks a node serves for a height range, and the blocks its DAG names
/// in that range whose content it does not hold.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BlocksByHeight {
    pub blocks: Vec<f1r3fly_models::casper::LightBlockInfo>,
    /// Deleted by the node's retention: at or below `prune_floor`, and gone
    /// from this node for good. Another node, such as an archive, may hold
    /// them.
    pub pruned: Vec<MissingBlock>,
    /// Above `prune_floor` and not held yet; a later request may serve them.
    pub unavailable: Vec<MissingBlock>,
    /// The node's prune floor when it answered. The node reports it only with
    /// a missing block, so it is `None` when none is missing.
    pub prune_floor: Option<i64>,
}

/// A block the node's DAG names but whose content the node does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingBlock {
    pub hash: String,
    pub height: i64,
}

/// A block as the node's block listings describe it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BlockSummary {
    #[serde(rename = "blockHash")]
    pub hash: String,
    #[serde(rename = "blockNumber")]
    pub number: i64,
    /// The author's public key, as hex.
    pub sender: String,
    /// Milliseconds since the Unix epoch, as the author stamped it.
    pub timestamp: i64,
    #[serde(rename = "isFinalized")]
    pub finalized: bool,
}

/// A vault's native-token balance at one block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balance {
    pub address: String,
    pub dust: num_bigint::BigUint,
    pub block: BlockRef,
}

/// A phlo price as nodes report it: a canonical uint256 decimal string
/// (f1r3node-rust #947, #881) or the JSON number older nodes sent.
fn json_phlo_price(value: &serde_json::Value) -> Result<num_bigint::BigUint, String> {
    crate::amount::json_uint256(value).map_err(|e| format!("invalid phlo price: {e}"))
}

pub(crate) fn deserialize_phlo_price<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<num_bigint::BigUint, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    json_phlo_price(&value).map_err(serde::de::Error::custom)
}

fn deserialize_optional_phlo_price<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<num_bigint::BigUint>, D::Error> {
    match Option::<serde_json::Value>::deserialize(d)? {
        Some(value) => json_phlo_price(&value)
            .map(Some)
            .map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// Node status from `/api/status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeStatus {
    pub version: serde_json::Value,
    pub address: String,
    #[serde(rename = "networkId")]
    pub network_id: String,
    #[serde(rename = "shardId")]
    pub shard_id: String,
    pub peers: i32,
    pub nodes: i32,
    #[serde(
        rename = "minPhloPrice",
        serialize_with = "crate::amount::serialize",
        deserialize_with = "deserialize_phlo_price"
    )]
    pub min_phlo_price: num_bigint::BigUint,
    #[serde(rename = "nativeTokenName", default)]
    pub native_token_name: String,
    #[serde(rename = "nativeTokenSymbol", default)]
    pub native_token_symbol: String,
    #[serde(rename = "nativeTokenDecimals", default)]
    pub native_token_decimals: Option<u32>,
    #[serde(rename = "peerList", default)]
    pub peer_list: Vec<serde_json::Value>,
    // Numeric and bool fields use Option so a missing field is distinguishable
    // from a real zero/false value.
    #[serde(rename = "lastFinalizedBlockNumber", default)]
    pub last_finalized_block_number: Option<i64>,
    #[serde(rename = "isValidator", default)]
    pub is_validator: Option<bool>,
    #[serde(rename = "isReadOnly", default)]
    pub is_read_only: Option<bool>,
    #[serde(rename = "isReady", default)]
    pub is_ready: Option<bool>,
    #[serde(rename = "currentEpoch", default)]
    pub current_epoch: Option<i64>,
    #[serde(rename = "epochLength", default)]
    pub epoch_length: Option<i32>,
    #[serde(rename = "maxPhloLimit", default)]
    pub max_phlo_limit: Option<i64>,
}

/// The deploy parameters a node advertises over `DeployServiceV1.Status`:
/// the values its admission and validity enforce for a new deploy.
#[derive(Debug, Clone)]
pub struct DeployParameters {
    /// The endpoint that answered.
    pub endpoint: String,
    /// The lowest price per phlo the node admits, when it advertises one.
    pub min_phlo_price: Option<num_bigint::BigUint>,
    /// The largest phlo limit the shard admits, when the node advertises one.
    pub max_phlo_limit: Option<u64>,
    /// Decimals of the native token, for whole-token amounts.
    pub native_token_decimals: u32,
}

impl DeployParameters {
    /// The phlo limit for a deploy: `requested`, or else `default`, held to
    /// the shard's cap when the node advertises one. Without a cap the limit is
    /// used as given, and a node that enforces one refuses the deploy itself.
    pub fn phlo_limit(&self, requested: Option<u64>, default: u64) -> Result<u64> {
        match self.max_phlo_limit {
            Some(cap) => crate::deploy::capped_phlo_limit(requested, default, cap),
            None => Ok(requested.unwrap_or(default)),
        }
    }

    /// The shard's phlo limit cap. A node that has not adopted the shard's
    /// parameters yet, or is older than the cap, advertises none.
    pub fn phlo_limit_cap(&self) -> Result<u64> {
        self.max_phlo_limit.ok_or_else(|| Error::NodeNotReady {
            endpoint: self.endpoint.clone(),
            parameter: "maxPhloLimit",
        })
    }
}

/// Deploy execution detail from the node's `/api/deploy/{id}` endpoint.
/// Unified DeployResponse — full view includes all fields,
/// summary view omits Optional fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployDetail {
    #[serde(rename = "deployId")]
    pub deploy_id: String,
    #[serde(rename = "blockHash")]
    pub block_hash: String,
    #[serde(rename = "blockNumber")]
    pub block_number: i64,
    pub timestamp: i64,
    pub cost: u64,
    pub errored: bool,
    #[serde(rename = "isFinalized")]
    pub is_finalized: bool,
    #[serde(default)]
    pub deployer: Option<String>,
    #[serde(default)]
    pub term: Option<String>,
    #[serde(rename = "systemDeployError", default)]
    pub system_deploy_error: Option<String>,
    #[serde(
        rename = "phloPrice",
        default,
        serialize_with = "crate::amount::option::serialize",
        deserialize_with = "deserialize_optional_phlo_price"
    )]
    pub phlo_price: Option<num_bigint::BigUint>,
    #[serde(rename = "phloLimit", default)]
    pub phlo_limit: Option<i64>,
    #[serde(rename = "sigAlgorithm", default)]
    pub sig_algorithm: Option<String>,
    #[serde(rename = "validAfterBlockNumber", default)]
    pub valid_after_block_number: Option<i64>,
}

impl DeployDetail {
    /// Why the deploy's execution failed, or `None` when it succeeded.
    pub fn execution_failure(&self) -> Option<String> {
        execution_failure(self.errored, self.system_deploy_error.as_deref())
    }

    /// A finalized deploy's detail with only its outcome set.
    #[cfg(test)]
    pub(crate) fn finalized(deploy_id: &str, errored: bool) -> Self {
        DeployDetail {
            deploy_id: deploy_id.to_string(),
            block_hash: "abcd".to_string(),
            block_number: 12,
            timestamp: 0,
            cost: 252_435,
            errored,
            is_finalized: true,
            deployer: None,
            term: None,
            system_deploy_error: None,
            phlo_price: None,
            phlo_limit: None,
            sig_algorithm: None,
            valid_after_block_number: None,
        }
    }
}

/// A system deploy (payment, refund) can fail without the user deploy being
/// flagged `errored`, so either signal is a failed execution.
fn execution_failure(errored: bool, system_deploy_error: Option<&str>) -> Option<String> {
    match system_deploy_error.filter(|error| !error.is_empty()) {
        Some(error) => Some(error.to_string()),
        None if errored => Some("execution errored".to_string()),
        None => None,
    }
}

/// Canonical-state finalization status for a deploy, from
/// `/api/deploy-finalization-status/{sig}`.
///
/// `state` is one of:
/// - `"Finalized"` — clean inclusion in canonical-finalized block. Terminal.
/// - `"Failed"` — Rholang execution itself failed. Terminal.
/// - `"Pending"` — not yet canonical-finalized, not expired. Keep polling.
/// - `"Expired"` — `valid_after_block_number + deploy_lifespan` elapsed
///   (LFB-anchored) without a clean canonical inclusion. Terminal.
/// - `"Rejected"` — a deploy queue accepted the deploy, and the node refused
///   it when the queue released it; `detail` says why. Terminal. A node never
///   answers it.
///
/// A deploy queue also reports `queue_state` (`queued`, `submitted`,
/// `in-block`, or the terminal state in lower case) and `detail`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployFinalizationStatus {
    pub state: String,
    pub rejection_count: u32,
    pub latest_block_hash: Option<String>,
    /// Where a deploy queue holds the deploy; absent from a node's answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_state: Option<String>,
    /// The node's error kind and message for a `Rejected` deploy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl DeployFinalizationStatus {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self.state.as_str(),
            "Finalized" | "Failed" | "Expired" | "Rejected"
        )
    }
}

/// Result of a full deploy-and-wait operation: a finalized deploy.
///
/// Both reads happen after finalization, so a failed read is a
/// [`crate::Error::DeployResultUnreadable`]: the deploy itself is final.
#[derive(Debug)]
pub struct DeployResult {
    pub deploy_id: String,
    pub block_hash: String,
    /// The deploy's execution as the deploy node recorded it: block, cost and
    /// whether it failed.
    pub detail: crate::error::Result<DeployDetail>,
    /// Data on the deploy's `deployId` channel. `Ok` with no elements when the
    /// deploy wrote nothing.
    pub data: crate::error::Result<Vec<f1r3fly_models::rhoapi::Par>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposeResult {
    Proposed(String),
    Skipped(String),
}

#[cfg(test)]
mod tests {
    use super::execution_failure;
    use crate::f1r3fly_api::{DeployDetail, NodeStatus};
    use num_bigint::BigUint;
    use serde_json::json;

    #[test]
    fn phlo_prices_read_strings_numbers_and_big_integers_exactly() {
        let big: BigUint = BigUint::from(1u32) << 200;
        let big_text = big.to_string();
        let status_with = |min: serde_json::Value| {
            json!({
                "version": "0", "address": "a", "networkId": "n", "shardId": "root",
                "peers": 0, "nodes": 0, "minPhloPrice": min
            })
        };
        let detail_with = |price: serde_json::Value| {
            json!({
                "phloPrice": price,
                "deployId": "d", "blockHash": "b", "blockNumber": 1,
                "timestamp": 0, "cost": 0, "errored": false, "isFinalized": true
            })
        };
        for (text, value) in [
            ("1", BigUint::from(1u32)),
            ("0", BigUint::from(0u32)),
            (big_text.as_str(), big.clone()),
            (
                "115792089237316195423570985008687907853269984665640564039457584007913129639935",
                BigUint::from(2u32).pow(256) - 1u32,
            ),
        ] {
            let status: NodeStatus = serde_json::from_value(status_with(json!(text))).unwrap();
            assert_eq!(status.min_phlo_price, value);
            let detail: DeployDetail = serde_json::from_value(detail_with(json!(text))).unwrap();
            assert_eq!(detail.phlo_price, Some(value));
        }
        for (number, value) in [
            (json!(1), BigUint::from(1u32)),
            (json!(u64::MAX), BigUint::from(u64::MAX)),
        ] {
            let status: NodeStatus = serde_json::from_value(status_with(number.clone())).unwrap();
            assert_eq!(status.min_phlo_price, value);
            let detail: DeployDetail = serde_json::from_value(detail_with(number)).unwrap();
            assert_eq!(detail.phlo_price, Some(value));
        }
    }

    #[test]
    fn phlo_prices_reject_malformed_strings() {
        let status_with = |min: serde_json::Value| {
            json!({
                "version": "0", "address": "a", "networkId": "n", "shardId": "root",
                "peers": 0, "nodes": 0, "minPhloPrice": min
            })
        };
        let detail_with = |price: serde_json::Value| {
            json!({
                "phloPrice": price,
                "deployId": "d", "blockHash": "b", "blockNumber": 1,
                "timestamp": 0, "cost": 0, "errored": false, "isFinalized": true
            })
        };
        for text in [
            "",
            "01",
            "+1",
            "-1",
            " 1",
            "1 ",
            "1.0",
            "1e3",
            "0x1",
            "115792089237316195423570985008687907853269984665640564039457584007913129639936",
        ] {
            assert!(
                serde_json::from_value::<NodeStatus>(status_with(json!(text))).is_err(),
                "{text:?} decoded as a phlo price"
            );
            assert!(
                serde_json::from_value::<DeployDetail>(detail_with(json!(text))).is_err(),
                "{text:?} decoded as a phlo price"
            );
        }
    }

    #[test]
    fn an_absent_phlo_price_stays_absent() {
        let detail: DeployDetail = serde_json::from_value(json!({
            "deployId": "d", "blockHash": "b", "blockNumber": 1,
            "timestamp": 0, "cost": 0, "errored": false, "isFinalized": true
        }))
        .unwrap();
        assert_eq!(detail.phlo_price, None);
    }

    #[test]
    fn a_system_deploy_error_is_a_failure_even_when_not_flagged_errored() {
        assert_eq!(
            execution_failure(false, Some("Deploy payment failed: Insufficient funds")),
            Some("Deploy payment failed: Insufficient funds".to_string())
        );
    }

    #[test]
    fn an_errored_flag_alone_is_a_failure() {
        assert_eq!(
            execution_failure(true, None),
            Some("execution errored".to_string())
        );
        assert_eq!(
            execution_failure(true, Some("")),
            Some("execution errored".to_string())
        );
    }

    #[test]
    fn no_flag_and_no_error_is_success() {
        assert_eq!(execution_failure(false, None), None);
        assert_eq!(execution_failure(false, Some("")), None);
    }
}
