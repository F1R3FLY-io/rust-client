/// Errors from CLI commands: library [`crate::Error`]s, boxed alongside the
/// CLI's own messages. Thread-safe so a held error never makes a future `!Send`.
pub type CliError = Box<dyn std::error::Error + Send + Sync>;
pub type CliResult<T = ()> = std::result::Result<T, CliError>;

/// A datum as Rholang source, or why it is not a value.
pub(crate) fn show(par: &f1r3fly_models::rhoapi::Par) -> String {
    match crate::rho_value::RhoValue::try_from(par) {
        Ok(value) => value.to_string(),
        Err(err) => format!("<{err}>"),
    }
}

/// Show the phlo price a deploy will sign, since it may come from the node.
pub(crate) fn print_phlo_price(options: &crate::deploy::DeployOptions) {
    println!("Phlo price: {}", options.phlo_price);
}

/// Show the shard a deploy will be signed for before anything is signed: an
/// unpinned shard is whatever the deploy node reports.
pub(crate) async fn print_signing_shard(api: &crate::f1r3fly_api::F1r3flyApi) -> CliResult {
    let shard = api.signing_shard().await?;
    show_signing_shard(shard, api.shard_is_pinned());
    Ok(())
}

fn show_signing_shard(shard: &str, pinned: bool) {
    let source = if pinned {
        "pinned"
    } else {
        "reported by the deploy node"
    };
    println!("Signing for shard: {shard} ({source})");
}

pub mod config;
pub mod crypto;
pub mod dag;
pub mod events;
pub mod load_test;
pub mod network;
pub mod query;

// Re-export all command functions for convenience
pub use config::*;
pub use crypto::*;
pub use dag::*;
pub use events::*;
pub use load_test::*;
pub use network::*;
pub use query::*;
