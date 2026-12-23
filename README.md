# F1r3fly Node CLI

Rust crate for interacting with F1r3fly blockchain nodes. Usable as a **library** or **CLI tool**.

## Quick Start

Node endpoints are URLs: `http://` is plaintext, `https://` is TLS (add `--ca-cert <PEM>` to trust a private CA; it is refused if any endpoint of the command is `http://`). An HTTP endpoint may carry a base path, such as `https://proxy.example/node1`; a gRPC endpoint may not. `--connect-timeout` (default 10) and `--timeout` (default 30) bound, in seconds, connecting and each request. Commands default to a node's own ports, gRPC `http://localhost:40401` and HTTP `http://localhost:40403`, except `propose` (internal gRPC, `http://localhost:40402`) and commands that need a read-only node, which require the endpoint flag. Every setting can also come from an environment variable or a named profile in a config file; see [Configuration](docs/configuration.md). The examples below target the system-integration single-host Docker shard.

```bash
# Build
cargo build --release

# Check node status and native token info
cargo run --release -- status --http http://localhost:40413

# Deploy to validator1 and wait for the result, also polling the read-only observer
cargo run --release -- deploy-and-wait -f contract.rho \
  --grpc http://localhost:40412 --http http://localhost:40413 \
  --observer http://localhost:40453

# Read-only query
cargo run --release -- exploratory-deploy -f query.rho --grpc http://localhost:40452

# Query native token metadata from on-chain contract
cargo run --release -- exploratory-deploy -f rho_examples/query_token_metadata.rho --grpc http://localhost:40452
```

## Local development

Commands that sign need a key. It is never a flag value: pass `--private-key-file <PATH>` (env `FIREFLY_PRIVATE_KEY_FILE`), a file holding the key's hex that group and others cannot read, or set `FIREFLY_PRIVATE_KEY` to the hex. With neither, the command exits with an error.

```bash
node_cli generate-key-pair --save --output-dir ~/.keys    # private_key.hex, mode 0600
export FIREFLY_PRIVATE_KEY_FILE=~/.keys/private_key.hex
```

Local dev/test Docker setups fund a well-known development key, which ships in
those Docker configs — take it from the node setup you are running against
(`.env.node` in system-integration, `docker/.env` in f1r3node-rust) rather than
from here. Never reuse a key from a README against anything real.

## Documentation

### Commands
- [deploy](docs/commands/deploy.md) -- submit Rholang code to the blockchain
- [deploy-and-wait](docs/commands/deploy-and-wait.md) -- deploy, wait for finalization, read result
- [exploratory-deploy](docs/commands/exploratory-deploy.md) -- read-only Rholang execution
- [estimate-cost](docs/commands/estimate-cost.md) -- estimate phlogiston cost before deploying
- [get-deploy](docs/commands/get-deploy.md) -- get deploy execution details
- [deploy-status](docs/commands/deploy-status.md) -- canonical finalization status of a deploy signature
- [get-data](docs/commands/get-data.md) -- read deploy result data
- [propose](docs/commands/propose.md) -- manually propose a block
- [is-finalized](docs/commands/is-finalized.md) -- check block finalization
- [transfer](docs/commands/transfer.md) -- transfer native tokens
- [Node inspection](docs/commands/inspection.md) -- status, blocks, bonds, balance, etc.
- [Key management](docs/commands/keys.md) -- generate keys, addresses
- [Configuration](docs/configuration.md) -- config file profiles, environment variables, signing keys, `config show`
- [Advanced](docs/commands/advanced.md) -- load-test, watch-events, dag, bond-validator, unbond-validator, PoS queries

### Guides
- [Bonding a validator](docs/guides/bonding-a-validator.md) -- fund, bond, activate, unbond, payout

### Library

Use `default-features = false` for the SDK without the CLI and terminal UI.
Vault addresses, transfers and deploy signing remain available. Neither build
requires the Rholang interpreter.

- [Getting started](docs/library/getting-started.md) -- ConnectionManager API, config, examples
- [Events](docs/library/events.md) -- WebSocket deploy finalization
- [Architecture](docs/architecture.md) -- module structure, deploy flow, node endpoints

### Testing
- [Testing guide](docs/testing.md) -- unit tests, and the integration suite that runs against a shard it creates

## Environment Variables

| Variable | Required | Default | Description |
|----------|----------|---------|-------------|
| `FIREFLY_PRIVATE_KEY_FILE` | One of these two | -- | File holding the signing key's hex; refused if group or others can read it |
| `FIREFLY_PRIVATE_KEY` | One of these two | -- | Signing key (64 hex chars) |
| `FIREFLY_GRPC_URL` | No | `http://localhost:40401` | Deploy node's gRPC endpoint |
| `FIREFLY_HTTP_URL` | No | `http://localhost:40403` | Deploy node's HTTP endpoint |
| `FIREFLY_OBSERVER_URL` | No | none | HTTP endpoint of a second node polled for the deploy's verdict; without it, only the deploy node is polled |
| `FIREFLY_CA_CERT` | No | none | PEM file of the certificate authorities trusted for every `https://` endpoint, in place of the bundled public roots |
| `FIREFLY_CONNECT_TIMEOUT` | No | `10` | Seconds a connection may take to establish (at least 1) |
| `FIREFLY_REQUEST_TIMEOUT` | No | `30` | Seconds a single request may take (at least 1) |
| `FIREFLY_FINALIZATION_TIMEOUT` | No | `90` | Max seconds to wait for a deploy to finalize |
| `FIREFLY_SHARD_ID` | No | the deploy node's shard | Pinned signing shard: the node's `casper.shard-name`; set but empty is an error |

A deploy is valid only on the shard it is signed for. Without a pin, the client signs for the shard the deploy node reports over the selected transport, prints it (`Signing for shard: … (reported by the deploy node)`) and reuses it on that connection. Pin the shard (`--shard-id`, `FIREFLY_SHARD_ID`, a profile's `shard_id`) wherever the endpoint is not fully trusted: a pinned client refuses, before signing, a node that reports any other shard, so an endpoint cannot choose where a deploy is valid. A node that does not report a shard can only be signed for with a pin.

The library's `ConnectionConfig::from_env` reads these, and fails if both key variables are set. The CLI reads the same variables as fallbacks for its flags (except `FIREFLY_FINALIZATION_TIMEOUT`), also refuses a key file together with `FIREFLY_PRIVATE_KEY`, and adds `FIREFLY_INTERNAL_GRPC_URL`, `FIREFLY_READONLY_GRPC_URL`, `FIREFLY_READONLY_HTTP_URL`, `FIREFLY_CONFIG` and `FIREFLY_PROFILE`; see [Configuration](docs/configuration.md).

An unset variable takes its default; a set but malformed one, such as a URL without an `http` or `https` scheme, is an error. So is `FIREFLY_CA_CERT` with any `http://` endpoint, and any removed variable (`FIREFLY_HOST`, `FIREFLY_GRPC_PORT`, `FIREFLY_HTTP_PORT`, `FIREFLY_OBSERVER_HOST`, `FIREFLY_OBSERVER_GRPC_PORT`, `FIREFLY_OBSERVER_HTTP_PORT`); the error names its replacement.

## Deploy through an HTTP gateway

Use `--submit-http` with `bond-validator`, `unbond-validator` or `transfer`
when the gateway exposes only a bonded validator's HTTP API. The default
submission transport remains gRPC.

```bash
node_cli bond-validator --stake 1000 --private-key-file validator.hex \
  --submit-http --http https://gateway.example/node --shard-id root
```

The client reads the shard, fees, native token decimals and next block number
from `/api/status`. It submits the signed deploy once and reads the contract
verdict after finalization. A timeout can leave the outcome unknown. Check the
printed signed ID with `deploy-status` before deciding whether to submit again.
See the [HTTP deploy flow](docs/architecture.md#http-submission) for required routes.

## Deploy admission refusals

For nodes with [bounded admission (#789)](https://github.com/F1R3FLY-io/f1r3node-rust/pull/789), `submit` returns `Error::DeployAdmissionRefused` with the original signed deploy ID when the gRPC service-error message starts with one of these codes, or, with `--submit-http` (`NodeHttp::submit`), when the HTTP error body's `error` is one of them. The node did not accept the deploy.

| Reason | Code | `is_retryable()` | Meaning |
|---|---|---|---|
| `PoolBusy` | `deploy_pool_busy` | Yes | The node's retained record or byte budget is full |
| `AdmissionBusy` | `deploy_admission_busy` | Yes | The submission limit is reached, or admission state kept changing |
| `OutsideWindow` | `invalid_deploy_window` | Yes | The validity height is too far ahead; it becomes valid as the chain advances |
| `TooLarge` | `deploy_too_large` | No | The deploy record is larger than the node's whole byte budget |
| `Expired` | `deploy_expired` | No | The validity window or expiration timestamp has closed |

For a retryable reason, wait and resubmit the same `SignedDeploy`. For `TooLarge` or `Expired`, the same deploy cannot be accepted; build a new one. `deploy` always creates a newly signed deploy. No automatic submission retry is added.

When a signed deploy is resent, the node can return `AdmissionBusy` or `Expired` before checking for a duplicate. A disconnected or stopped queue can also refuse the resend before checking the signature. For these refusals and older nodes' generic refusals, `submit_and_wait` checks the original deploy ID for inclusion on the deploy node and the configured observer. If either already has the deploy in a block, the client waits for its verdict. Transport timeouts leave the outcome unknown.

### Deploy queue

A [deploy queue (#990)](https://github.com/F1R3FLY-io/f1r3node-rust/pull/990) can serve a validator's client ports. It answers the node's own refusals as above, and its capacity and availability refusals as gRPC statuses, which `submit` also returns as `Error::DeployAdmissionRefused`. `retry_after` carries the queue's `retry-after` wait. A refusal describes the current submission attempt. The queue can already hold the same signature from an earlier attempt.

| Reason | Code | gRPC status | `is_retryable()` | Client action |
|---|---|---|---|---|
| `QueueFull` | `deploy_queue_full` | `RESOURCE_EXHAUSTED` | No | Wait `retry_after`, then sign a new deploy with a current `validAfterBlockNumber`. With `congestion == ValidatorIdle`, send it to another validator instead of waiting |
| `DeployerShareFull` | `deploy_queue_full` | `RESOURCE_EXHAUSTED` | Yes | This deployer holds its share of the queue; wait `retry_after`. If the window has closed meanwhile, the queue answers `deploy_expired` |
| `QueueNodeUnavailable` | `node_unavailable` | `UNAVAILABLE` | Yes | Wait `retry_after` and send the same deploy again |
| `QueueStopped` | `deploy_queue_stopped` | `UNAVAILABLE` | Yes | Send the same deploy again later |

`congestion` names what holds a full queue back: `Validator`, `ValidatorIdle`, `Shard` (finality trails the tip) or `Storage`. The client reads the gRPC `cause` metadata first. An unknown nonempty value gives `QueueFull` with no congestion detail. The client recognizes legacy refusal messages when the metadata is missing, empty or unreadable. Both capacity refusals share `deploy_queue_full`, so `DeployAdmissionReason::from_code` returns `None` for that code alone. Use the typed `reason` returned by `submit` for retry decisions. Over HTTP the queue sends the same refusals as error bodies (`deploy_queue_full` with HTTP 503 and a `cause` field, `node_unavailable`, `deploy_queue_stopped`) and the wait as a `Retry-After` header, and `NodeHttp::submit` returns the same `Error::DeployAdmissionRefused`. Other gRPC statuses, including a plain `UNAVAILABLE` from a dropped connection and the queue's `INTERNAL` store error, stay `Error::Grpc` with an unknown outcome.

A queue's status answer adds `queue_state` and `detail` to `DeployFinalizationStatus`. A terminal `Rejected` means that the queue's validator refused the deploy when the queue released it. If the same poll finds a canonical verdict for that signature on the other endpoint, `submit_and_wait` and `deploy_and_wait` use it. Otherwise they return `Error::DeployRejected` with the queue's detail.
