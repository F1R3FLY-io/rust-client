//! HTTP deployment and post-state reads for PoS and vault calls.

use super::NodeHttp;
use crate::f1r3fly_api::deserialize_phlo_price;
use crate::utils::http::{http_error, json, send};
use crate::{
    DeployAdmissionReason, DeployOptions, DeployParameters, Error, ExploratoryValues, F1r3flyApi,
    Result, RhoValue, SignedDeploy, UnsignedDeploy,
};
use f1r3fly_models::rhoapi::{expr::ExprInstance, ETuple, Expr, Par};
use f1r3fly_models::rust::casper::protocol::casper_message::DeployData;
use f1r3fly_models::rust::{deploy_request::DeployRequest, deploy_window};
use serde::Deserialize;

/// One HTTP status snapshot for preparing a deploy. Fetch a fresh one for each call.
pub struct HttpDeployStatus {
    pub parameters: DeployParameters,
    pub shard_id: String,
    pub tip: i64,
}

impl HttpDeployStatus {
    /// Check explicit fees against the same snapshot used for the height and shard.
    pub fn prepare(&self, term: &str, options: &DeployOptions) -> Result<UnsignedDeploy> {
        if self
            .parameters
            .min_phlo_price
            .as_ref()
            .is_some_and(|min| options.phlo_price < *min)
        {
            return Err(Error::invalid("phlo price", "below the node's minimum"));
        }
        self.parameters
            .phlo_limit(Some(options.phlo_limit), options.phlo_limit)?;
        UnsignedDeploy::new(term, options, self.tip, &self.shard_id)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    #[serde(default)]
    shard_id: String,
    #[serde(deserialize_with = "deserialize_phlo_price")]
    min_phlo_price: num_bigint::BigUint,
    max_phlo_limit: Option<i64>,
    native_token_decimals: u32,
    latest_block_number: Option<i64>,
    deploy_lifespan: Option<i64>,
    last_finalized_block_number: Option<i64>,
}

impl NodeHttp {
    /// Read the signing shard, fees and next DAG block number over HTTP.
    pub async fn deploy_status(&self, pin: Option<&str>) -> Result<HttpDeployStatus> {
        let endpoint = self.endpoint.to_string();
        let status: Status = serde_json::from_value(self.get_json("/api/status").await?)
            .map_err(|error| Error::decode("deploy status", error))?;
        let shard_id = match pin {
            Some("") => return Err(Error::invalid("shard ID", "empty pin")),
            Some(expected) if !status.shard_id.is_empty() && expected != status.shard_id => {
                return Err(Error::ShardMismatch {
                    endpoint,
                    expected: expected.to_owned(),
                    advertised: status.shard_id,
                });
            }
            Some(expected) => expected.to_owned(),
            None if status.shard_id.is_empty() => {
                return Err(Error::ShardNotAdvertised { endpoint })
            }
            None => status.shard_id,
        };
        let next = status
            .latest_block_number
            .ok_or_else(|| Error::NodeNotReady {
                endpoint: endpoint.clone(),
                parameter: "latestBlockNumber",
            })?;
        if next <= 0
            || status
                .last_finalized_block_number
                .is_some_and(|height| height >= next)
        {
            return Err(Error::decode("latestBlockNumber", next));
        }
        let tip = next - 1;
        if let Some(lifespan) = status.deploy_lifespan {
            if !deploy_window::is_open(tip, next, lifespan)
                .map_err(|e| Error::decode("deployLifespan", e))?
            {
                return Err(Error::decode(
                    "deployLifespan",
                    "no open window at the DAG tip",
                ));
            }
        }
        let max_phlo_limit = match status.max_phlo_limit {
            Some(cap) if cap <= 0 => return Err(Error::decode("maxPhloLimit", cap)),
            cap => cap.map(|n| n as u64),
        };
        Ok(HttpDeployStatus {
            parameters: DeployParameters {
                endpoint,
                min_phlo_price: Some(status.min_phlo_price),
                max_phlo_limit,
                native_token_decimals: status.native_token_decimals,
            },
            shard_id,
            tip,
        })
    }

    /// Submit the exact signed deploy once. A transport failure leaves its outcome unknown.
    pub async fn submit(&self, deploy: &SignedDeploy) -> Result<String> {
        let signed = DeployData::from_proto(deploy.proto().clone())
            .map_err(|e| Error::invalid("signed deploy", e))?;
        let request = DeployRequest::from_signed(&signed);
        let id = deploy.id();
        let url = self.endpoint.join("/api/deploy");
        // A redirect or a protocol retry could send the signed body a second time.
        let client = self
            .endpoint
            .http_client_builder()?
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|e| Error::invalid("HTTP client", e))?;
        let response = send(client.post(&url).json(&request), &url).await?;
        if !response.status().is_success() {
            return submission_error(id, http_error(response, &url).await);
        }
        let reply: String = json(response, &url, "deploy response").await?;
        let answered = F1r3flyApi::extract_deploy_id(&reply)?;
        if answered != id {
            return Err(Error::decode(
                "deploy response",
                format!("expected {id}, received {answered}"),
            ));
        }
        Ok(id)
    }

    /// Read the deployId channel in the post-state of the specified block.
    pub async fn get_data_at_deploy_id(
        &self,
        deploy_id: &str,
        block_hash: &str,
    ) -> Result<Vec<RhoValue>> {
        let url = self.endpoint.join("/api/data-at-name-by-block-hash");
        let body = serde_json::json!({
            "name": {"UnforgDeploy": {"data": deploy_id}},
            "blockHash": block_hash,
            "usePreStateHash": false,
        });
        let response = send(self.client.post(&url).json(&body), &url).await?;
        if !response.status().is_success() {
            return Err(http_error(response, &url).await);
        }
        let result =
            ExploratoryValues::from_node_json(json(response, &url, "deploy result").await?)?;
        if result.block.hash != block_hash || block_hash.is_empty() {
            return Err(Error::decode("deploy result", "unexpected block hash"));
        }
        Ok(result.values)
    }
}

fn submission_error(id: String, error: Error) -> Result<String> {
    let Error::Http {
        status,
        code: Some(code),
        message,
        ..
    } = &error
    else {
        return Err(error);
    };
    if *status == 409 && code == "duplicate_deploy" {
        return Ok(id);
    }
    if let Some(reason) = DeployAdmissionReason::from_code(code) {
        return Err(Error::DeployAdmissionRefused {
            deploy_id: id,
            reason,
            message: message.clone(),
            retry_after: None,
            congestion: None,
        });
    }
    match code.as_str() {
        "validator_not_bonded" | "rholang_bad_term" | "illegal_argument" => {
            Err(Error::NodeRejected {
                operation: "the deploy",
                message: format!("{code}: {message}"),
            })
        }
        _ => Err(error),
    }
}

/// Adapt only the tuples and scalars returned by the PoS and vault contracts
/// to the existing verdict parsers. HTTP drops Nil from a success tuple.
pub(crate) fn verdict_par(value: RhoValue) -> Result<Par> {
    let expr = match value {
        RhoValue::Tuple(values) => ExprInstance::ETupleBody(ETuple {
            ps: values.into_iter().map(verdict_par).collect::<Result<_>>()?,
            ..Default::default()
        }),
        RhoValue::Bool(b) => ExprInstance::GBool(b),
        RhoValue::String(s) => ExprInstance::GString(s),
        other => return Err(Error::decode("contract verdict", other)),
    };
    Ok(Par {
        exprs: vec![Expr {
            expr_instance: Some(expr),
        }],
        ..Default::default()
    })
}
