pub mod chain;
pub mod cli;
pub mod contracts;
pub mod keys;
pub mod node;
pub mod shard;

use std::sync::OnceLock;
use tokio::runtime::Runtime;

/// The shard's `casper.shard-name`, as `topology/node.conf` sets it.
pub const SHARD: &str = "it-shard";

/// One runtime for the whole suite: the trials are synchronous, and the client
/// library is not.
pub fn rt() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| Runtime::new().expect("tokio runtime"))
}
