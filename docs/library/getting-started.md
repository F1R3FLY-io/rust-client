# Library Usage

For a library consumer, disable the default `cli` feature in `Cargo.toml`.

```toml
[dependencies]
node_cli = { git = "https://github.com/F1R3FLY-io/rust-client.git", default-features = false }
```

This configuration includes HTTP and gRPC queries, deploy preparation, signing,
submission, finalization, vault address derivation and transfers. No extra
feature is needed for vault operations. The default build still provides the
`node_cli` binary.

Both builds use the node's protocol types and hash functions. The protocol
models still depend on the Rholang parser through `rspace_plus_plus`. The
interpreter crate (`rholang`) is absent from both builds.

## ConnectionManager

The primary library API. Handles deploy orchestration, finalization, and data reads.

```rust
use node_cli::{ConnectionConfig, Endpoint, F1r3flyConnectionManager, SigningKey};

#[tokio::main]
async fn main() -> node_cli::Result<()> {
    // From environment variables
    let manager = F1r3flyConnectionManager::from_env()?;

    // Or explicit config
    let config = ConnectionConfig::new(
        Endpoint::parse("http://localhost:40401")?,
        Endpoint::parse("http://localhost:40403")?,
        SigningKey::from_file(std::path::Path::new("deployer.hex"))?,
    );
    let manager = F1r3flyConnectionManager::new(config)?;

    Ok(())
}
```

The manager builds its gRPC and HTTP clients once and reuses their connections
across calls.

### Signing keys

`SigningKey::from_file(path)` reads a file holding the key's 64 hex characters;
on Unix it refuses a file that group or others can read, as ssh does.
`SigningKey::from_hex(hex)` takes the hex directly. `public_key()` and
`secret_key()` expose the key's parts. Its `Debug` output is
`SigningKey(<redacted>)`, so a configuration holding one can be logged, and
dropping it overwrites its bytes (best effort: copies made while signing may
remain in memory). `from_env` reads `FIREFLY_PRIVATE_KEY_FILE` or
`FIREFLY_PRIVATE_KEY`, exactly one of them; both set is an error.

### With observer node

```rust
let config = ConnectionConfig::new(
    Endpoint::parse("http://localhost:40412")?,
    Endpoint::parse("http://localhost:40413")?,
    key,
)
.with_observer(Endpoint::parse("http://localhost:40453")?);
```

`with_observer` takes the HTTP endpoint of a second node, such as the shard's
read-only node, which is polled alongside the deploy node for the deploy's
verdict. Without an observer, only the deploy node is polled.

### Connecting over TLS

An `https://` endpoint connects over TLS; `http://` is plaintext. An `https`
endpoint trusts the bundled public root certificates unless it is given its own
certificate authorities, in which case it trusts only those:

```rust
let grpc = Endpoint::parse("https://node.example:40401")?
    .with_ca_certificates(std::fs::read("ca.pem")?)?;
```

gRPC, HTTP and WebSocket connections all honor the scheme and the endpoint's
certificate authorities. `with_ca_certificates` refuses an `http://` endpoint,
since it is plaintext. `from_env` applies `FIREFLY_CA_CERT` to every endpoint it
reads, so it fails if any of them is `http://`.

Each endpoint also carries a connect timeout and a request timeout
(`endpoint::DEFAULT_CONNECT_TIMEOUT`, 10 s, and `DEFAULT_REQUEST_TIMEOUT`, 30 s);
an open WebSocket stream is bounded only by the connect timeout. An HTTP
endpoint may carry a base path, for a node served under a prefix behind a
proxy; requests and the event WebSocket go under it. A gRPC endpoint takes no
path, and `F1r3flyApi::new` refuses one (check with `has_path()`).

```rust
use std::time::Duration;

let http = Endpoint::parse("https://proxy.example/node1")?
    .with_connect_timeout(Duration::from_secs(5))
    .with_request_timeout(Duration::from_secs(60));
```

### Deploy and wait

```rust
use node_cli::DeployOptions;

let result = manager
    .deploy_and_wait("new x in { x!(1) }", &DeployOptions::default())
    .await?;

println!("Deploy: {}", result.deploy_id);
println!("Block:  {}", result.block_hash);
let detail = result.detail?;            // block, cost, and whether execution failed
println!("Cost:   {}", detail.cost);
let pars = result.data?;                // empty when the deploy wrote nothing
```

`DeployOptions` carries what the deploy signs besides its term: `phlo_limit`
(default `deploy::DEFAULT_PHLO_LIMIT`, 50,000), `phlo_price` (`BigUint`, default 1),
`expiration` (Unix ms, or `None`) and `timestamp` (`None` for automatic; set it
for contracts such as `insertSigned` that check the deploy's timestamp). The
deployer's vault must cover `phlo_limit × phlo_price`, so set the limit to what
the deploy needs rather than to something very large:

```rust
let options = DeployOptions::default().with_phlo_limit(500_000);
let result = manager.deploy_and_wait("new x in { x!(1) }", &options).await?;
```

Prices must be in `1..=2^256 - 1`, and the maximum charge
`phlo_limit × phlo_price` must also fit uint256. Use `1u8.into()` for a literal
price, or parse a decimal string into `BigUint` for larger values. The CLI's
`--phlo-price` accepts the same positive range. Prices are encoded as exactly
32 unsigned big-endian bytes before signing.

`DeployOptions` does not ask the node for anything, so a library caller that
wants the node's own terms reads them first. `F1r3flyApi::deploy_parameters`
returns `DeployParameters` from the node's gRPC `Status`, on the connection
deploys use: `min_phlo_price` (when advertised), `max_phlo_limit` (the shard's
cap, when advertised) and `native_token_decimals`. `phlo_limit(requested,
default)` holds a limit to the cap:

```rust
let parameters = manager.api().deploy_parameters().await?;
let mut options = DeployOptions::default()
    .with_phlo_limit(parameters.phlo_limit(None, 500_000)?);
if let Some(minimum) = parameters.min_phlo_price {
    options.phlo_price = minimum.max(1u8.into());
}
```

The node refuses a deploy priced below its minimum or limited above its cap.

Prices a node reports are uint256 too: `NodeStatus.min_phlo_price` is a
`BigUint` and `DeployDetail.phlo_price` an `Option<BigUint>`. Stored deploys
with the old price encoding are rejected; the client never rewrites or
re-signs them. Reading legacy JSON integers in responses does not enable the
old transaction format.

A deploy is valid only on the shard it is signed for. Without a pin the client
signs for the shard the deploy node reports, resolved on first use and shared by
clones; `F1r3flyApi::signing_shard` returns it before anything is signed.
`with_shard_id` (or `ConnectionConfig.shard_id`, env `FIREFLY_SHARD_ID`) pins it:
the node must then report exactly that `casper.shard-name`, or signing fails with
`ShardMismatch`, so an endpoint that is not fully trusted cannot choose where a
deploy is valid.

### Sign now, send later

A deploy's ID is its signature, so it is known before any node sees the deploy.
Sign it, keep the bytes, and send them as often as needed with
`submit_and_wait`, so a deploy whose fate is unknown after a timeout or a crash
can be resent without deploying twice. While the deploy's validity window is
open, a node that already holds it answers with the same ID. Once the window
closes the node refuses it as expired, and `submit_and_wait` then looks the
deploy up on the deploy node and the observer: a deploy in a block is waited on
as usual, one in neither is reported refused. The low-level
`F1r3flyApi::submit` makes only the first promise.

```rust
let api = manager.api();
let unsigned = api.prepare("new x in { x!(1) }", &DeployOptions::default()).await?;
let signed = unsigned.sign(&secret_key);            // or with_signature(..) from a hardware key
store(signed.id(), signed.to_bytes());              // the ID is final from here on

let stored = node_cli::SignedDeploy::from_bytes(&bytes)?;   // verified on load
let result = manager.submit_and_wait(&stored).await?;
```

`UnsignedDeploy::digest()` is what an external signer signs (DER secp256k1
ECDSA); `with_signature(public_key, der)` verifies the signature before
accepting it, and replaces an upper-half S value, which signers such as cloud
KMS can produce and nodes reject, with its lower-half equivalent.
`SignedDeploy::from_bytes` rejects an upper-half S signature instead, since
normalizing it would change the ID it was stored under. Automatic timestamps never repeat within a process, so two
identical deploys sent at once get different IDs.

### Read-only query

```rust
let result = manager.query(r#"new x in { x!(1 + 1) }"#).await?;   // ExploratoryResult
let two = result.value()?.as_i64();                               // Some(2)
```

Results are values, not text. `value()` decodes the single datum a term
returned, `values()` all of them, into a `RhoValue`: an enum with one variant
per Rholang value kind, accessors such as `as_i64`, `as_str`, `as_amount`
(uint256), `elements` and `get` (a map entry by string key), and a `Display`
that prints Rholang source. A process or an unevaluated expression is an error,
not a value.

### Estimate cost

```rust
// Without deployer identity — may underestimate identity-dependent terms
let cost = manager.estimate_cost(r#"new x in { x!(1 + 1) }", None).await?;

// With deployer public key — accurate for identity-dependent contracts
let cost = manager.estimate_cost(r#"new x in { x!(1 + 1) }", Some(&deployer_pubkey_hex)).await?;
println!("Estimated cost: {} phlogiston", cost);
```

### Transfer

```rust
// amount is in base units (dust); use the CLI --whole-tokens flag for whole-token amounts
let transfer = manager.transfer("1111recipient...", 100_000_000u64.into()).await?;
println!("TX: {} in block {}", transfer.deploy_id, transfer.block_hash);
```

Transfers, from the library and the CLI alike, use `vault::TRANSFER_PHLO_LIMIT`
(500k): the RevVault transfer contract costs ~250k phlo, above the 50k default
deploy limit. Bonds and withdrawals use `pos::POS_CALL_PHLO_LIMIT` (5B).

## F1r3flyApi (Low-Level)

For single gRPC operations without orchestration. Without a signing key the
client reads and sends pre-signed deploys:

```rust
use node_cli::{Endpoint, F1r3flyApi, SigningKey};

let api = F1r3flyApi::new(Endpoint::parse("http://localhost:40401")?)?
    .with_signing_key(&SigningKey::from_file(std::path::Path::new("deployer.hex"))?);

// Deploy only (no waiting)
let deploy_id = api.deploy("new x in { x!(1) }", &DeployOptions::default()).await?;

// Exploratory deploy (read-only): the returned Pars, the block read, the cost
let result = api.exploratory_deploy("new x in { x!(1) }", None, false).await?;
let values = result.values()?;

// Read data at deploy ID
let pars = api.get_data_at_deploy_id(&deploy_id, &block_hash).await?;

// Check finalization
let finalized = api.is_finalized(&block_hash, 12, 5).await?;
```

`F1r3flyApi` is gRPC only. A node's HTTP API is `NodeHttp`:

```rust
use node_cli::NodeHttp;

let http = NodeHttp::new(Endpoint::parse("http://localhost:40403")?)?;

let detail = http.get_deploy_detail(&deploy_id).await?;        // Option<DeployDetail>
let status = http.deploy_finalization_status(&deploy_id).await?;
let cost = http.estimate_cost(term, Some(&deployer_pubkey_hex), None).await?;
let result = http.explore_deploy(term).await?;                 // ExploratoryValues; retries 503 capacity rejections
let balance = http.balance("1111...", None).await?;            // Balance { address, dust, block }
let status_json = http.get_json("/api/status").await?;
```

Over HTTP the node encodes values itself and loses information:

- map keys arrive as strings;
- `Nil` is dropped as a result, as a collection element, and as either side of
  a map entry, which drops the entry;
- a PathMap arrives as a list, and a zipper as a tuple;
- a `Par` holding data alongside processes arrives as its data alone, where
  gRPC refuses it as not a value.

Read values over gRPC when that matters.

It also has `get_deploy`, `get_deploy_block_hash` and `get_text`.

## Types

```rust
use node_cli::{DeployResult, DeployDetail, ProposeResult};

// DeployResult — from deploy_and_wait and submit_and_wait: a finalized deploy
pub struct DeployResult {
    pub deploy_id: String,
    pub block_hash: String,
    pub detail: node_cli::Result<DeployDetail>,  // execution; Err when the read failed
    pub data: node_cli::Result<Vec<Par>>,        // deployId channel; Err when the read failed
}

// DeployDetail — from get_deploy_detail (HTTP)
pub struct DeployDetail {
    pub block_hash: String,
    pub block_number: i64,
    pub cost: u64,
    pub errored: bool,
    pub system_deploy_error: Option<String>,
    // ... plus deployer, term, phlo, sig, timestamp
}

// ProposeResult — from propose
pub enum ProposeResult {
    Proposed(String),  // block hash
    Skipped(String),   // reason (e.g., NoNewDeploys)
}
```

## Errors

Every library call returns `node_cli::Result<T>`, whose error is
`node_cli::Error`. It is `Send + Sync`, so futures that hold one stay `Send`,
and it is `#[non_exhaustive]`, so a `match` needs a wildcard arm. Branch on the
variant rather than the message:

| Variant | Meaning | Retry? |
|---|---|---|
| `Transport` | The request did not reach the node or the answer did not come back | For reads, yes. For a deploy, resend the same `SignedDeploy` with `submit_and_wait`; a new deploy could execute twice |
| `Http` | The node answered HTTP with an error status; `code` carries its error code, such as `readonly_node_required` | Depends on `code` |
| `Grpc` | A gRPC call ended with a non-OK status | Depends on the status |
| `NodeRejected` | The node handled the request and refused it, such as a deploy with a bad signature | No |
| `DeployAdmissionRefused` | The node or its deploy queue did not accept the deploy; `reason`, `retry_after` and `congestion` say why | When `reason.is_retryable()`, resend the same `SignedDeploy` after `retry_after`; otherwise sign a new deploy |
| `DeployOutcomeUnknown` | A resend was refused and the inclusion lookup failed. `refusal` retains the original reason and retry metadata, and `lookup` retains the lookup error | Reconcile by the original `deploy_id` before signing a new deploy |
| `Decode` | The node's answer did not have the expected shape | No |
| `InvalidInput`, `MissingConfig` | An argument or environment variable was wrong or missing | No |
| `Io` | A local file could not be read or written | No |
| `DeployFailed`, `DeployExpired`, `DeployRejected` | The deploy's terminal verdict | No; a new deploy is a new transaction |
| `DeployResultUnreadable` | The deploy finalized, but its result could not be read | Read the result again by deploy ID; never resubmit, its effects are final |
| `FinalizationTimeout` | No verdict within the wait; the deploy may still finalize | Wait again, do not redeploy |
| `ConflictingVerdicts`, `NodeTooOld` | The nodes disagree, or cannot serve the call | No |
| `ContractRejected` | The vault or PoS contract executed the call and refused it | No |

```rust
match manager.transfer("1111recipient...", amount).await {
    Ok(transfer) => println!("sent in {}", transfer.block_hash),
    Err(node_cli::Error::ContractRejected { reason, .. }) => eprintln!("refused: {reason}"),
    // The transfer may have landed: look before sending it again.
    Err(node_cli::Error::Transport { .. }) => { /* check the recipient's balance */ }
    Err(other) => return Err(other),
}
```

## Configuration

| Field | Default | Description |
|-------|---------|-------------|
| `grpc` | `http://localhost:40401` | Deploy node's gRPC endpoint |
| `http` | `http://localhost:40403` | Deploy node's HTTP endpoint: finalization status and deploy details |
| `observer` | none | HTTP endpoint of a second node polled for the deploy's verdict |
| `signing_key` | required | `SigningKey` that signs deploys |
| `finalization_timeout_secs` | `90` | Max seconds to wait for a deploy to finalize |
| `poll_interval_secs` | `2` | Seconds between finalization status polls |
| `shard_id` | `None` | Pinned signing shard (`Some`), which the deploy node must report exactly; `None` signs for the shard it reports |

The defaults are `connection_manager::DEFAULT_GRPC_URL` and `DEFAULT_HTTP_URL`.
Certificate authorities for `https` endpoints are set on each `Endpoint` with
`with_ca_certificates`, or by `FIREFLY_CA_CERT` for `from_env`. Timeouts are set
on each `Endpoint` with `with_connect_timeout` and `with_request_timeout`, or by
`FIREFLY_CONNECT_TIMEOUT` and `FIREFLY_REQUEST_TIMEOUT` (whole seconds, at least
1; defaults 10 and 30) for `from_env`. `from_env` fails if a removed variable
(`FIREFLY_HOST`, `FIREFLY_GRPC_PORT`, `FIREFLY_HTTP_PORT`,
`FIREFLY_OBSERVER_HOST`, `FIREFLY_OBSERVER_GRPC_PORT`,
`FIREFLY_OBSERVER_HTTP_PORT`) is set, naming its replacement.

### Exact token amounts

Vault transfer arguments and `TransferResult.amount_dust` use
`num_bigint::BigUint`. Parse raw units with `vault::parse_amount(text)`;
convert decimal tokens with `vault::tokens_to_dust(text, decimals)`.
`vault::dust_to_tokens(&amount, decimals)` and
`TransferResult::amount_tokens(decimals)` return exact decimal strings.
These conversions return errors for excess precision or amounts above
`2^256 - 1`. The fixed-eight-decimal `DUST_FACTOR` export has been removed.

`pos::PosSnapshot` bond values and `pos::Withdrawal.stake` also use `BigUint`.
`vault::build_transfer_rholang` and `pos::build_bond_rholang` take borrowed
`BigUint` amounts and return `node_cli::Result<String>` after checking bounds.
Quarantine heights remain ordinary integers.

The HTTP value decoder accepts canonical decimal strings for `ExprInt.data`
and `ExprUint64.data`, as returned by node PR
[#896](https://github.com/F1R3FLY-io/f1r3node-rust/pull/896).
It also accepts legacy JSON integer values without floating-point conversion.
The `Int` and `Uint64` variants retain their checked 64-bit ranges, including
inside nested collections. This transport change does not widen stake limits.

`minPhloPrice` in `/api/status` and `phloPrice` in deploy responses arrive as
canonical decimal strings from node PRs
[#947](https://github.com/F1R3FLY-io/f1r3node-rust/pull/947) and
[#881](https://github.com/F1R3FLY-io/f1r3node-rust/pull/881). The client reads
both the string form and the JSON number older nodes sent, holding the result
as `num_bigint::BigUint` so prices above 64 bits stay exact. Prices above
uint256 are rejected.

A signed deploy carries its phlo price as 32 big-endian bytes, the node's
`TokenAmount` wire form introduced by node PR
[#881](https://github.com/F1R3FLY-io/f1r3node-rust/pull/881). The signed
digest still covers the same projection: signature, deployer, algorithm and
language fields are empty when the bytes are hashed.

Transfer reports describe attempted amounts, including rejected transfers.
With the `cli` feature, `commands::events::TransferEvent.amount` uses signed
`num_bigint::BigInt` to preserve negative and oversized attempts. Outgoing
amounts and stored balances still use unsigned uint256 validation.
Transfer responses accept canonical decimal strings and legacy JSON integers:
unsigned values must fit `u64` when supplied as numbers, while reported failed
attempts also accept negative `i64` numbers. Larger values must use strings.
Floating-point numbers are rejected without rounding.
