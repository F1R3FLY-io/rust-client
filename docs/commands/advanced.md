# Advanced Commands

## load-test

Run a load test by sending multiple transfers and tracking finalization and orphan rates.

```bash
node_cli load-test --to-address <ADDR> --readonly-http <URL> --num-tests <N> --amount <AMT> [OPTIONS]
```

| Flag | Default | Description |
|------|---------|-------------|
| `--to-address` | required | Recipient address |
| `--private-key-file` | none | File holding the signing key's hex; must not be readable by group or others. Default: `FIREFLY_PRIVATE_KEY` |
| `--num-tests` | `20` | Number of transfers to send |
| `--amount` | `1` | Amount per transfer in base units (dust). Use `--whole-tokens`/`-d` for whole tokens. |
| `--phlo-limit` | `500000`, capped by the shard | Most phlo each transfer deploy may spend |
| `--phlo-price` | Deploy node's minimum, at least `1` | Price per phlo in the native token's base units; one below the node's minimum is refused before signing |
| `--max-phlo-price` | none | Refuse the node's automatic price when it is above this ceiling, in base units. Cannot be combined with `--phlo-price`. |
| `--shard-id` | the deploy node's shard | Pins the signing shard: the deploy node must report exactly this `casper.shard-name`, or the command fails before signing (env `FIREFLY_SHARD_ID`) |
| `--whole-tokens`, `-d` | `false` | Treat `--amount` as whole tokens, scaled by the native token's decimals from the deploy node's gRPC status |
| `--interval` | `10` | Seconds between deploys |
| `--grpc` | `http://localhost:40401` | Node gRPC endpoint, with no path; deploys go here |
| `--http` | `http://localhost:40403` | Node HTTP endpoint, optionally with a base path, for deploy inclusion lookups |
| `--ca-cert` | none | PEM file of the certificate authorities trusted for `https://` endpoints, in place of the bundled public roots; refused with an `http://` endpoint |
| `--connect-timeout` | `10` | Seconds a connection to a node may take to establish (at least 1) |
| `--timeout` | `30` | Seconds a single request to a node may take (at least 1) |
| `--inclusion-timeout` | `120` | Max seconds for block inclusion |
| `--finalization-timeout` | `120` | Max seconds for finalization |
| `--check-interval` | `1` | Seconds between polls |
| `--chain-depth` | `200` | Depth to check for orphaned blocks |
| `--readonly-http` | required (`FIREFLY_READONLY_HTTP_URL`, or a profile's `readonly_http`) | HTTP endpoint of a read-only node, optionally with a base path, for balance queries |

```
$ node_cli load-test --to-address 11112oRq...r2L --num-tests 3 --amount 100000000 \
    --grpc http://localhost:40412 --http http://localhost:40413 \
    --readonly-http http://localhost:40453

F1R3FLY Load Test
Tests: 3
Amount: 100000000 dust
Interval: 5s

Test 1/3
[17:24:25] Deploying transfer...
[17:24:25] Deploy submitted (87ms)
[17:24:25] Waiting for block inclusion...
[17:24:31] Included in block (6.1s)
[17:24:31] Waiting for block finalization...
[17:24:41] Block finalized (10.2s)
   SUCCESS - Block finalized and on main chain

Test 2/3
...

FINAL RESULTS
Total tests: 3
Finalized:   3
Orphaned:    0
Timeout:     0
```

## watch-events

Monitor real-time node events via WebSocket. Connects to `/ws/events` and streams the node's events. On connect, the node replays any startup events that occurred before the client connected.

The client reads all ten of the node's event types (`F1r3flyEvent`). An event type it does not know is printed as `Unknown event type: <name>`, counted, and matches no `--filter`.

```bash
node_cli watch-events [--http URL] [--filter TYPE] [--retry-forever]
```

| Flag | Default | Description |
|------|---------|-------------|
| `--http` | `http://localhost:40403` | Node HTTP endpoint, optionally with a base path; `https://` connects over `wss` |
| `--ca-cert` | none | PEM file of the certificate authorities trusted for `https://` endpoints, in place of the bundled public roots; refused with an `http://` endpoint |
| `--connect-timeout` | `10` | Seconds a connection to a node may take to establish (at least 1) |
| `--timeout` | `30` | Seconds a single request to a node may take (at least 1) |
| `--filter` | all | `created`, `added`, `finalized`, `transfers`, `genesis`, or `lifecycle` |
| `--retry-forever` | false | Reconnect indefinitely |

### Event types

| Type | Filter | Description |
|------|--------|-------------|
| Block Created | `created` | Block proposed by a validator (hash, block#, timestamp, creator, deploys) |
| Block Added | `added` | Block validated and added to the DAG |
| Block Finalized | `finalized` | Block reached finalized status |
| Transfers Available | `transfers` | Transfer extraction completed (readonly only, after block report) |
| Sent Unapproved Block | `genesis` | Boot broadcasts genesis candidate to validators |
| Sent Approved Block | `genesis` | Boot broadcasts the approved genesis block |
| Block Approval Received | `genesis` | Boot receives a validator's approval of the genesis candidate (hash, sender) |
| Approved Block Received | `genesis` | Validator receives the approved genesis block |
| Entered Running State | `lifecycle` | Node engine transitions to Running |
| Node Started | `lifecycle` | Node HTTP server is ready |

Block events include `Block #` (block number) and `Time` (timestamp). Transfer events show per-deploy transfer details (from/to/amount/success).

### Examples

```
$ node_cli watch-events

 Node Started
 Address: rnode://24f31580...@rnode.validator1?protocol=40400&discovery=40404

 Block Created
 Hash:     25ad58ad271df3e5...
 Block #:  134
 Time:     1776898716907
 Creator:  04fa70d7be5eb750...
 Seq Num:  113
 Parents:  3
 Deploys:  0

 Block Finalized
 Hash:     6dcbb0d170f5be7b...
 Block #:  132
 Time:     1776898685324
 Creator:  0457febafcc25dd3...
 Seq Num:  118
 Parents:  3
 Deploys:  0
```

On readonly nodes, transfer events appear after block finalization:

```
$ node_cli watch-events --http http://localhost:40453

 Transfers Available
 Block:    edc71efd1dd41be6... (#130)
 Deploys:  1
   Deploy: 3044022015f80a59...  (1 transfers)
     1111AtahZeefej4t -> 111127RX5ZgiAdRa : 100000000 (ok)
```

```
$ node_cli watch-events --filter finalized

 Block Finalized
 Hash:     6dcbb0d170f5be7b...
 Block #:  132
 ...
```

Auto-reconnects on disconnect (10 retries by default, indefinitely with `--retry-forever`). Once the stream is open, only `--connect-timeout` bounds it; `--timeout` does not cut it off.

## dag

Interactive DAG visualization using a terminal UI (ratatui). Shows real-time block graph with parent/child relationships.

```bash
node_cli dag [--http URL] [--ca-cert PEM] [--connect-timeout SECS] [--timeout SECS]
```

Blocks are read from, and live events followed on, the one HTTP endpoint (default `http://localhost:40403`), which may carry a base path. The live event stream, once open, is bounded only by `--connect-timeout`.

Interactive -- requires a terminal with TUI support.

## bond-validator

Bond a new validator to the network. Deploys a bonding contract via the PoS system.

```bash
node_cli bond-validator --stake <AMOUNT> --private-key-file <PATH> [OPTIONS]
```

| Flag | Default | Description |
|------|---------|-------------|
| `--stake` | required | Stake in base units: a decimal integer up to 2^256 − 1, without leading zeros |
| `--private-key-file` | none | File holding the signing key's hex of the validator being bonded; must not be readable by group or others. Default: `FIREFLY_PRIVATE_KEY` |
| `--grpc` | `http://localhost:40401` | gRPC endpoint, with no path, of the node to submit the deploy to — must be a **bonded validator** |
| `--submit-http` | false | Use the bonded validator's [HTTP API](../architecture.md#http-submission) for the entire bond operation. No gRPC endpoint is needed. Omit `--propose`. |
| `--http` | `http://localhost:40403` | That node's HTTP endpoint, optionally with a base path |
| `--ca-cert` | none | PEM file of the certificate authorities trusted for `https://` endpoints, in place of the bundled public roots; refused with an `http://` endpoint |
| `--connect-timeout` | `10` | Seconds a connection to a node may take to establish (at least 1) |
| `--timeout` | `30` | Seconds a single request to a node may take (at least 1) |
| `--propose` | false | Propose block after bonding; `--grpc` must then be the node's internal API |
| `--max-wait` | `300` | Max seconds to wait for finalization |
| `--observer` | none | HTTP endpoint, optionally with a base path, of a second node polled alongside the deploy node for the verdict; without it, only the deploy node is polled |
| `--phlo-limit` | lesser of `10000000` and the shard's cap | Most phlo the bond deploy may spend; refused before signing when above the cap |
| `--phlo-price` | Deploy node's minimum, at least `1` | Price per phlo in the native token's base units: a decimal integer from 1 to 2^256 − 1, without leading zeros; one below the node's minimum is refused before signing |
| `--max-phlo-price` | none | Refuse the node's automatic price when it is above this ceiling, in base units. Cannot be combined with `--phlo-price`. |
| `--shard-id` | the deploy node's shard | Pins the signing shard: the deploy node must report exactly this `casper.shard-name`, or the command fails before signing (env `FIREFLY_SHARD_ID`) |

**Submit to a bonded validator.** Any other node — including a bootstrap or
ceremony-master node, and the validator being bonded, which is not yet in the
bond set — accepts the deploy and strands it, because nothing can ever include
it (f1r3node-rust#427). The command then runs out `--max-wait` and reports a
timeout.

**The phlo limit stays within the shard's cap.** The node refuses a deploy
whose phlo limit is above the shard's `maxPhloLimit` (see `status`), so both
commands read the cap from the deploy node's status over the selected transport before signing.
Without `--phlo-limit` they use the lesser of 10,000,000 and the cap, and a
`--phlo-limit` above the cap is refused with both values. A node that
advertises no cap, because it has not adopted the shard's parameters yet or is
older than the cap, is an error: its status does not say which.

**Fund the validator's vault first.** The bond is paid for by the key being
bonded, and the vault must hold `phlo limit × phlo price` **plus** the stake at
submission. `bond-validator` defaults to a phlo limit of 10,000,000 and the
deploy node's advertised minimum phlo price (at least 1). An under-funded vault
does not reject the deploy: it is included in a block and fails there with
`systemDeployError: "Deploy payment failed: Insufficient funds"`. See
[Bonding a validator](../guides/bonding-a-validator.md) for the full sequence.

```
$ node_cli bond-validator --stake 1000 --private-key-file validator.hex

Bonding validator with stake: 1000
Phlo limit: 10000000 (shard cap: 20000000)
Phlo price: 1
Signing for shard: root (reported by the deploy node)
Deploy ID:    3045022100...
Block hash:   a1b2c3d4...
Total time:   25.30s
Bonding complete. Verify with: node_cli bonds --http <read-only node>
```

The command exits non-zero when the PoS contract rejects the bond:

```
$ node_cli bond-validator --stake 1000 --private-key-file already-bonded.hex

Bonding validator with stake: 1000
Phlo limit: 10000000 (shard cap: 20000000)
Phlo price: 1
Signing for shard: root (reported by the deploy node)
Deploy ID: 3045022100e415...
Block hash: 63fb62fd...
Total time: 21.14s
 PoS rejected the call: Public key is already bonded.
```

It also exits non-zero, without claiming a rejection, when the deploy finalized but its verdict could not be read: `Bond verdict could not be read: deploy <id> finalized in block <hash>, but its result could not be read: <error>`. Check the outcome with `validator-status`; do not bond again.

A bond joins the active set at an epoch boundary only while the shard's `number-of-active-validators` has room; past that limit it stays bonded but not active.

**Warning:** Only bond validators that are actually running nodes. Bonding a non-running validator breaks consensus.

## unbond-validator

Withdraw a validator's bond. Deploys the PoS `withdraw` call signed by the validator's key; no node needs to run for that key.

```bash
node_cli unbond-validator --private-key-file <PATH> [OPTIONS]
```

| Flag | Default | Description |
|------|---------|-------------|
| `--private-key-file` | none | File holding the signing key's hex of the validator to unbond; must not be readable by group or others. Default: `FIREFLY_PRIVATE_KEY` |
| `--grpc` | `http://localhost:40401` | gRPC endpoint, with no path, of the node to submit the deploy to — must be a **bonded validator** |
| `--submit-http` | false | Use the bonded validator's [HTTP API](../architecture.md#http-submission) for the entire withdrawal. No gRPC endpoint is needed. |
| `--http` | `http://localhost:40403` | That node's HTTP endpoint, optionally with a base path |
| `--ca-cert` | none | PEM file of the certificate authorities trusted for `https://` endpoints, in place of the bundled public roots; refused with an `http://` endpoint |
| `--connect-timeout` | `10` | Seconds a connection to a node may take to establish (at least 1) |
| `--timeout` | `30` | Seconds a single request to a node may take (at least 1) |
| `--max-wait` | `300` | Max seconds to wait for finalization |
| `--observer` | none | HTTP endpoint, optionally with a base path, of a second node polled alongside the deploy node for the verdict; without it, only the deploy node is polled |
| `--phlo-limit` | lesser of `10000000` and the shard's cap | Most phlo the withdrawal deploy may spend; refused before signing when above the cap |
| `--phlo-price` | Deploy node's minimum, at least `1` | Price per phlo in the native token's base units: a decimal integer from 1 to 2^256 − 1, without leading zeros; one below the node's minimum is refused before signing |
| `--max-phlo-price` | none | Refuse the node's automatic price when it is above this ceiling, in base units. Cannot be combined with `--phlo-price`. |
| `--shard-id` | the deploy node's shard | Pins the signing shard: the deploy node must report exactly this `casper.shard-name`, or the command fails before signing (env `FIREFLY_SHARD_ID`) |

The same routing rule as `bond-validator` applies: submit to a bonded
validator, or the deploy is accepted and never included.

The withdrawal takes effect in stages, each at an epoch boundary:

1. The deploy records the withdrawal request. The validator stays bonded and active.
2. At the next epoch boundary, the validator leaves the bond set and the active set.
3. At the first epoch boundary at or after the quarantine end, the stake and accumulated rewards are paid to the validator's vault.

The quarantine end is `quarantine-length + epoch-length * (1 + B / epoch-length)`, where `B` is the block that holds the deploy. `validator-status` shows the request with its quarantine end, and then the pending payout.

```
$ node_cli unbond-validator --private-key-file validator.hex

Requesting withdrawal for validator: 0429af984ed4da1a...455f1727
Phlo limit: 10000000 (shard cap: 20000000)
Phlo price: 1
Signing for shard: root (reported by the deploy node)
Deploy ID: 3044022065871c6d...
Block hash: b0737488...
Total time: 23.32s
Withdrawal requested. The validator leaves the bond set at the next epoch boundary.
Track progress with: node_cli validator-status -k 0429af984ed4da1a...455f1727 --http <read-only node>
```

The command exits non-zero when the PoS contract rejects the call, for example `PoS rejected the call: User is not bonded`, and when the verdict could not be read.

## network-health

Check network health across multiple nodes.

```bash
node_cli network-health [--http URL]...
```

| Flag | Default | Description |
|------|---------|-------------|
| `--http` | single-host Docker shard | HTTP endpoint of a node to check, optionally with a base path; repeat it for each node. With none, checks `http://localhost:` 40403 (Bootstrap), 40413 (Validator1), 40423 (Validator2), 40433 (Validator3) and 40453 (Observer) |
| `--ca-cert` | none | PEM file of the certificate authorities trusted for `https://` endpoints, in place of the bundled public roots; refused with an `http://` endpoint |
| `--connect-timeout` | `10` | Seconds a connection to a node may take to establish (at least 1) |
| `--timeout` | `30` | Seconds a single request to a node may take (at least 1) |
| `--verbose`, `-v` | false | Print more details |
| `--debug` | false | Print the underlying HTTP requests and responses |

```
$ node_cli network-health --http http://localhost:40413

Node (http://localhost:40413): HEALTHY (4 peers)

Network Health Summary:
   Healthy nodes: 1/1
   Total peer entries: 4
   Average peers per node: 4.0
   All queried nodes are HEALTHY!
```

## PoS Query Commands

Query Proof-of-Stake contract state. All are built on exploratory deploys, which
only a **read-only node** serves — against any other node they fail with
`Exploratory deploy can only be executed on read-only node`.

### Endpoint and transport

The read-only node exposes both a gRPC and an HTTP API, and these commands do
not all use the same one. Passing the gRPC endpoint to an HTTP command fails with
`error sending request for url (…/api/explore-deploy)`, which does not name the
real problem. An HTTP endpoint may carry a base path; a gRPC endpoint takes
none. These commands have no default endpoint, since a node's default ports are
a validator's, which refuses them. The endpoint is required: the flag, its
environment variable, or a profile's `readonly_grpc`/`readonly_http`
([Configuration](../configuration.md)). On the
system-integration single-host Docker shard the read-only node is HTTP
`http://localhost:40453` and gRPC `http://localhost:40452`.

| Command | Transport | Flag | Environment variable |
|---|---|---|---|
| `bonds` | HTTP | `--http` | `FIREFLY_READONLY_HTTP_URL` |
| `active-validators` | HTTP | `--http` | `FIREFLY_READONLY_HTTP_URL` |
| `validator-status` | HTTP | `--http` | `FIREFLY_READONLY_HTTP_URL` |
| `network-consensus` | HTTP | `--http` | `FIREFLY_READONLY_HTTP_URL` |
| `epoch-rewards` | HTTP | `--http` | `FIREFLY_READONLY_HTTP_URL` |
| `epoch-info` | gRPC | `--grpc` | `FIREFLY_READONLY_GRPC_URL` |
| `wallet-balance` | HTTP | `--http` | `FIREFLY_READONLY_HTTP_URL` |
| `exploratory-deploy` | gRPC | `--grpc` | `FIREFLY_READONLY_GRPC_URL` |

Each also takes `--ca-cert` for `https://` endpoints, and `--connect-timeout`
(default 10) and `--timeout` (default 30) in seconds.

### epoch-info

```bash
node_cli epoch-info --grpc URL
```

```
$ node_cli epoch-info --grpc http://localhost:40452

Current Epoch Status:
   Current Block: 403
   Current Epoch: 40
   Epoch Length: 10 blocks
   Progress: 3/10 blocks (30.0%)
   Remaining: 7 blocks

   Recent Block Activity:
      Block 403: finalized
      Block 402: finalized
      Block 401: finalized
```

### epoch-rewards

```bash
node_cli epoch-rewards --http URL
```

```
$ node_cli epoch-rewards --http http://localhost:40453

Current Epoch Rewards (3 validators):

   0457feba...b4ae661c : 1621929
   04837a4c...b2df065f : 1621929
   04fa70d7...00f60420 : 1621929

   Total: 4865787
```

### validator-status

```bash
node_cli validator-status -k <PUBLIC_KEY> --http URL [--window HEIGHTS]
```

Reports the validator's state as of the last finalized block:

- `BONDED` with the stake, then `ACTIVE` or `NOT ACTIVE`. The active set is recomputed at each epoch boundary, up to the shard's `number-of-active-validators`, so a bond outside it is not guaranteed to activate.
- `PROPOSING` or `NOT PROPOSING`: whether the key authored a block in the node's most recent `--window` heights (default 50), counting each height once, with the latest block's age and whether it is finalized. Bonded and active say a validator may propose; only this says it does. The window is the one the node served: it serves at most `api-server.max-blocks-limit` + 1 heights (101 by default) and none older than a snapshot it restored from, and the line says when it served fewer than asked.
- `WITHDRAWAL REQUESTED` after `unbond-validator`, with the block at or after which stake and rewards become payable.
- `WITHDRAWING` after the validator leaves the bond set, until the payout.

```
$ node_cli validator-status -k 0457febafcc25dd3...b4ae661c --http http://localhost:40453

BONDED: stake 1000
ACTIVE: participating in consensus
PROPOSING: blocks at 50 of the last 50 heights (#524-#573); latest #573, 4s ago, not yet finalized

As of block: 571 (last finalized)
```

`/api/status`'s `isValidator` does not answer this: it reports whether the node proposes automatically, not whether it has authored a block.

### network-consensus

```bash
node_cli network-consensus --http URL
```

```
$ node_cli network-consensus --http http://localhost:40453

Network Consensus Health:
   As of block: 573 (last finalized)
   Total Bonded Validators: 3
   Active Validators: 3
   Bonded, Not Active: 0
   Pending Withdrawals: 0
   Withdrawing: 0
   Withdrawal Quarantine Length: 10 blocks
   Consensus Status: Healthy
   Participation Rate: 100.0%
```
