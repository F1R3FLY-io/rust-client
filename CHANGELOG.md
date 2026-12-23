# Changelog

All notable changes to the F1r3fly rust-client will be documented in this file.
This changelog is automatically generated from conventional commits.


## [0.3.3] - 2026-12-23

### Bug Fixes

- map deploy queue refusals over HTTP and share shard and tip rules with gRPC
- sign at the DAG tip whenever the node reports pacing, and report a pin mismatch as such
- check the deploy window before signing a sampled tip
- move ecdsa off yanked 0.17.0 to 0.17.1
- run the test shard below the ephemeral port range
- move serde off yanked 1.0.229 to 1.0.230
- bump serde_json to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650)

### CI

- open the release back-merge, require conventional commits and keep earlier changelog sections
- run the library dependency check

### Documentation

- restore the 0.3.1 and 0.3.2 changelog entries the release notes carry

### Features

- submit PoS and transfer deploys over HTTP

### Performance

- derive vault addresses without the Rholang interpreter

### Testing

- submit over HTTP against the integration shard
- assert the live queue validator cause


## [0.3.2] - 2026-12-04

### Bug Fixes

- report pruned state as StatePruned with an archive-node hint
- pin the signing shard exactly and show it before signing
- update node pin for RUSTSEC-2026-0620 and pin-project-lite
- build load-test options per transfer, accept 0-decimal tokens, check prices before signing
- read the deploy queue's refusal cause from gRPC metadata instead of parsing its message (#103, closes #99)

### Documentation

- read the node's deploy parameters before deploying

### Features

- discover the signing shard from the deploy node [**breaking**]
- resolve deploy phlo parameters from the deploy node's gRPC status: the price defaults to the node's minimum, `--max-phlo-price` bounds it, and every deploying command holds its limit to the shard's cap; `NodeHttp::max_phlo_limit` is removed (#105) [**breaking**]

### Miscellaneous

- keep the node pin comment free of advisory history
- keep 0.3.1 until the release PR

### Testing

- run the integration shard as it-shard so deploys exercise discovery
- share one mock gRPC node across block and status tests


## [0.3.1] - 2026-11-24

### Features

- report blocks the node names but does not hold: `get_blocks_by_height` returns `BlocksByHeight`, listing pruned and not-yet-held blocks the node used to omit, and `get-blocks-by-height` prints them (#97)

### Bug Fixes

- retain refusal and lookup errors for unknown deploy outcomes
- reconcile retry refusals and queue verdicts
- classify deploy queue refusals and the Rejected state
- classify oversized, expired and out-of-window deploy refusals
- distinguish deploy admission refusals from unknown outcomes
- keep bond and unbond phlo limits within the shard's cap: without `--phlo-limit` they use the lesser of 10,000,000 (was 5,000,000,000) and the cap from `/api/status`, and a limit above the cap is refused before signing; `status` shows the cap (#95, closes #92)
- bound streamed block calls, tip sampling included, by the configured request timeout instead of a fixed 2 seconds (#93, closes #89)
- the `dag` view reports a block it cannot read instead of dropping the error, and retries only reads that can succeed (#97)
- suggest an archive node for `block_pruned` and a retry for `block_unavailable` (#97)

### Security

- update `url` to 2.5.9 for RUSTSEC-2026-0592 (#98)

### Deps

- pin the node crates and test image to node `dev` `aca631e2e`, which caps deploy phlo limits and reports missing blocks (#94, #95, #97)

### Testing

- publish the test shard on ports Docker assigns, and move the deploy queue test's ports below the ephemeral range (#100)
- keep only test-specific node overrides in the test shard's config (#94)


## [0.3.0] - 2026-11-18

### Bug Fixes

- complete uint256 response compatibility and release readiness [**breaking**]
- align deploy signing and phlo prices with node #881 and #947
- accept exact integer strings from node APIs
- align fees and RPC values with uint256 node protocol

### CI

- open an issue when the nightly run against node :dev fails

### Documentation

- document uint256 price and amount input; drop release notes from standing docs

### Refactoring

- decode node integers and uint256 amounts in one place

### Testing

- check signing against the wallet SDK node vectors


## [0.2.9] - 2026-10-30

### Bug Fixes

- never release a version twice, and let dev declare the next version
- never overwrite a saved key, and check profile fields reach their arguments
- refuse a key file together with FIREFLY_PRIVATE_KEY
- refuse a CA on plaintext, removed env vars and defaults that cannot work
- patch pulldown-cmark advisory RUSTSEC-2026-0414
- normalize external signatures and resolve resends of expired deploys
- make an unreadable result of a finalized deploy non-retryable
- dump node logs by compose service name
- name the read-only requirement when the report never arrives
- warn once per node while finalization status is unavailable
- wait for the node's transfer report instead of reporting none
- take the first terminal verdict from either node
- read block-approval-received and report unknown event types
- give epoch-info and epoch-rewards only the port each reads
- preserve signed amounts in failed transfer reports
- preserve BigInt token and stake amounts
- patch rustls, rustls-webpki, tokio and webpki-roots advisories

### Documentation

- signing keys, configuration profiles and generated test keys
- stop printing a funded private key in the README
- correct the bonding path and the query port split

### Features

- validator-status reports whether the validator is proposing
- return query results as values, and balances from the node's balance endpoint [**breaking**]
- resolve settings from flags, environment and config profiles, with config show
- take signing keys from a key file or the environment, never a flag [**breaking**]
- bound every request with connect and request timeouts, and accept HTTP base paths
- reach nodes by URL, with TLS and an optional observer [**breaking**]

### Miscellaneous

- remove an unreferenced committed node certificate

### Refactoring

- one Send + Sync error type for the library [**breaking**]
- parse the PoS tuple once and share the BigInt canonical check

### Testing

- wait for the read-only node to settle a deploy before reading its state
- generate every key per run instead of committing them
- point the transfer-report fixture at --http

### Build

- move ratatui to 0.30, off the unsound lru 0.12
- pin node crates to the dev commit CI tests against


## [0.2.7] - 2026-09-16

### Bug Fixes

- release the dependency set CI tested
- report the errored execution instead of a bare timeout
- let deploy-and-wait commands set the observer HTTP port
- bump rustls to 0.23.45 (RUSTSEC-2026-0285)
- fail the CLI transfer when the vault rejects it
- report activation, withdrawal and deploy results truthfully
- report PoS rejections and errored deploys
- read PoS query results instead of block header bonds
- patch h2 and chacha20 advisories

### Documentation

- document the integration suite and fix the observer variable name

### Features

- withdraw a validator's bond
- make the observer HTTP port explicit [**breaking**]

### Refactoring

- drop the block-level finalization fallback

### Testing

- drop two unused keys
- retire the smoke suites for the integration suite
- cover PoS through a real joiner, and the rest of the CLI
- cover transfers, and name a node that died
- cover the deploy lifecycle
- add the shard harness and the routing group
- own the shard the suite runs against

### Style

- format the integration suite


## [0.2.6] - 2026-08-04

### CI

- drop vestigial two-node-type wording from smoke tests
- retire the Scala smoke leg and stop swallowing test failures


## [0.2.5] - 2026-07-30

### Bug Fixes

- keep transfer/deploy futures Send in wait_for_deploy_finalization


## [0.2.4] - 2026-07-29

### Bug Fixes

- point TO_ADDR at a valid REV address
- transfer() fails on deploy errors and vault rejections
- fund vault transfers with 500k phlo instead of the 50k default

### Testing

- live smoke coverage for on-chain transfer success; fail deploys on tip-lookup errors


## [0.2.3] - 2026-07-28

### CI

- add clippy, cargo-deny, and markdown link checks

### Documentation

- remove stale dependencies section from README

### Miscellaneous

- point f1r3node deps at f1r3node-rust v0.4.23


## [0.2.2] - 2026-07-28

### Bug Fixes

- pass private key to generate-vault-address command
- fall back to deploy node on observer errors
- derive native token decimals from node status
- run cargo fmt and export FIREFLY_PRIVATE_KEY in smoke test
- remove hardcoded private key from client source

### CI

- pin rust node image to v0.4.23; use valid unbonded key in smoke tests
- fix smoke compose paths/ports; release patch-only on main

### Documentation

- update --amount docs for base units default, add --whole-tokens flag

### Miscellaneous

- deprecate staging branch; releases from main only


## [0.2.1] - 2026-05-14

### Documentation

- add CONTRIBUTING and PR template; ci: pin all branches to :dev image

### Features

- deploy-status command and sig-level finalization polling (#20)
- expand extract_par_data to handle URIs, bytes, and collections

### Miscellaneous

- increase default timeouts


## [0.1.3] - 2026-04-23

### Bug Fixes

- address PR review feedback
- tolerate Scala node in status, WS events, and smoke tests

### CI

- revert Rust CI to standalone node

### Features

- update for API redesign, add integration tests, CI shard
- display native token metadata in status command
- support all 9 event types, rename watch-blocks to watch-events

### Deps

- switch from path to git tag rust-v0.4.13

### Style

- apply cargo fmt


## [0.1.2] - 2026-04-10

### Refactoring

- client library restructure, new commands, docs (#16)


## [0.1.1] - 2026-03-30

### CI

- install protobuf-compiler for models build.rs
- add arch-specific RUSTFLAGS for gxhash (aes+neon on arm64)
- add build, test, and release workflows


## [0.1.0] - 2026-03-17

### Bug Fixes

- update epoch-rewards smoke test to verify parsed output
- use HTTP API for epoch-rewards to parse full response data
- use correct URI rho:vault:system in test_systemvault.rho

### Documentation

- add API changelog for Jan-Mar 2026
- omit branch in library dependency example
- add library usage documentation to README

### Features

- align with f1r3node PR #398 - RevAddress → VaultAddress rename

### Refactoring

- address PR #10 review feedback

### Smoke_test

- build release first, portable timeout for macOS


