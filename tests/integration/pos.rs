//! Group D - what the client reports about the bond set, through a real
//! joiner's whole lifecycle.
//!
//! Serial: every test here moves shard-wide state. The PoS contract's own
//! semantics belong to the node's suites; these assert what the client says
//! about them.

use std::time::Duration;

use libtest_mimic::Trial;

use crate::common::chain;
use crate::common::cli::{Cli, Output};
use crate::common::keys;
use crate::common::node::Node;

/// Matches `epoch-length` in `topology/node.conf`. The PoS contract applies
/// bonds, withdrawals and payouts only at a boundary.
const EPOCH_LENGTH: i64 = 4;

const STAKE: &str = "100";

/// What a PoS call reports when it takes the default limit under the node's
/// default cap.
const DEFAULT_PHLO_LIMIT: &str = "Phlo limit: 10000000 (shard cap: 20000000)";

pub fn trials() -> Vec<Trial> {
    vec![
        Trial::test("pos::genesis_reports_three_bonded_validators", || {
            genesis_reports_three_bonded_validators();
            Ok(())
        }),
        Trial::test("pos::a_joiner_bonds_and_becomes_active", || {
            a_joiner_bonds_and_becomes_active();
            Ok(())
        }),
        Trial::test("pos::unbonding_quarantines_the_stake", || {
            unbonding_quarantines_the_stake();
            Ok(())
        }),
    ]
}

/// The genesis bond set, as the client reports it from a validator and from
/// the observer.
fn genesis_reports_three_bonded_validators() {
    // The client abbreviates keys as <first 8>...<last 8>.
    let validator1 = format!(
        "{}...{}",
        &keys::VALIDATOR1.public[..8],
        &keys::VALIDATOR1.public[keys::VALIDATOR1.public.len() - 8..]
    );

    bonds()
        .expect_success("bonds")
        .expect_contains("3 total")
        .expect_contains(&validator1);

    Cli::new("active-validators")
        .http_at(Node::ReadOnly)
        .run()
        .expect_success("active-validators")
        .expect_contains("3 total")
        .expect_contains(&validator1);

    validator_status(&keys::VALIDATOR1.public)
        .expect_success("validator-status for a genesis validator")
        .expect_contains("BONDED")
        .expect_contains("PROPOSING: blocks at");

    validator_status(keys::NEVER_BONDED_PUBLIC)
        .expect_success("validator-status for an unbonded key")
        .expect_contains("NOT BONDED")
        .expect_contains("NOT PROPOSING: no block");
}

/// Start the joiner, bond it, and watch it enter the active set at the next
/// epoch boundary. A second bond of the same key must be refused.
fn a_joiner_bonds_and_becomes_active() {
    bond_with(&keys::VALIDATOR4, &["--phlo-limit", "20000001"])
        .expect_failure("a bond above the shard's phlo cap")
        .expect_contains("20000001 is above the shard's cap of 20000000");

    let bonded = bond(&keys::VALIDATOR4)
        .expect_success("bond-validator")
        .expect_contains(DEFAULT_PHLO_LIMIT)
        .expect_contains(&format!(
            "Signing for shard: {} (reported by the deploy node)",
            crate::common::SHARD
        ))
        .expect_contains("Bond");
    chain::finalized_on_read_only(&bonded);

    bonds().expect_success("bonds").expect_contains("4 total");

    // Over HTTP alone, so the contract's refusal comes through the HTTP
    // channel read; the gRPC endpoint it is given points at nothing.
    Cli::new("bond-validator")
        .args(["--stake", STAKE])
        .key(&keys::VALIDATOR4)
        .http_at(Node::Validator1)
        .observing(Node::ReadOnly)
        .args(["--submit-http", "--grpc", "http://127.0.0.1:1"])
        .args(["--max-wait", "180"])
        .run()
        .expect_failure("a second bond of the same key, over HTTP")
        .expect_contains("already bonded");

    chain::next_epoch_boundary(Node::ReadOnly, EPOCH_LENGTH, Duration::from_secs(180));

    validator_status(&keys::VALIDATOR4.public)
        .expect_success("validator-status for the joiner")
        .expect_contains("ACTIVE");

    // Active says the joiner may propose; only its blocks say it does.
    chain::until(
        "the joiner to author a block",
        Duration::from_secs(120),
        || {
            validator_status(&keys::VALIDATOR4.public)
                .expect_success("validator-status for the joiner")
                .contains("PROPOSING: blocks at")
        },
    );
}

/// Unbonding takes the joiner out of the bond set and puts its stake into
/// quarantine; the chain must keep finalizing without it.
fn unbonding_quarantines_the_stake() {
    let unbonded = unbond(&keys::VALIDATOR4)
        .expect_success("unbond-validator")
        .expect_contains(DEFAULT_PHLO_LIMIT);
    chain::finalized_on_read_only(&unbonded);

    validator_status(&keys::VALIDATOR4.public)
        .expect_success("validator-status after unbonding")
        .expect_contains("WITHDRAW");

    chain::next_epoch_boundary(Node::ReadOnly, EPOCH_LENGTH, Duration::from_secs(180));

    bonds().expect_success("bonds").expect_contains("3 total");

    // The shard must still make progress with the joiner gone.
    chain::advance(Node::ReadOnly, 2, Duration::from_secs(180));

    unbond(&keys::VALIDATOR4).expect_failure("a second unbond of the same key");
}

fn bonds() -> Output {
    Cli::new("bonds").http_at(Node::ReadOnly).run()
}

fn validator_status(public_key: &str) -> Output {
    Cli::new("validator-status")
        .args(["--public-key", public_key])
        .http_at(Node::ReadOnly)
        .run()
}

fn bond(key: &keys::Key) -> Output {
    bond_with(key, &[])
}

fn bond_with(key: &keys::Key, args: &[&str]) -> Output {
    Cli::new("bond-validator")
        .args(["--stake", STAKE])
        .key(key)
        .at(Node::Validator1)
        .observing(Node::ReadOnly)
        .args(["--max-wait", "180"])
        .args(args.iter().copied())
        .run()
}

fn unbond(key: &keys::Key) -> Output {
    Cli::new("unbond-validator")
        .key(key)
        .at(Node::Validator1)
        .observing(Node::ReadOnly)
        .args(["--max-wait", "180"])
        .run()
}
