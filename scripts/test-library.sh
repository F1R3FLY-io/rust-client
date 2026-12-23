#!/usr/bin/env bash
# Check the normal dependency graph separately from the test harness.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
consumer=$(mktemp -d target/sdk-consumer.XXXXXXXX)
trap 'rm -rf -- "$consumer"' EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cp Cargo.lock "$consumer/"
cat > "$consumer/Cargo.toml" <<'TOML'
[workspace]

[package]
name = "sdk-consumer"
version = "0.1.0"
edition = "2021"

[dependencies]
node_cli = { path = "../..", default-features = false }

[dev-dependencies]
axum = { version = "0.8", default-features = false, features = ["http1", "http2", "tokio"] }
tokio = { version = "1", features = ["macros", "net", "rt"] }
tonic = "0.14"

[[test]]
name = "queue_refusals"
path = "../../tests/queue_refusals.rs"
TOML

manifest="$consumer/Cargo.toml"
cargo tree --manifest-path "$manifest" --edges normal --prefix none --format '{p}' |
    sed 's/ (\*)$//' | sort -u > "$consumer/packages"
if grep -E '^(rholang|rho-pure-eval|clap|ratatui|crossterm) ' "$consumer/packages"; then
    echo "Unexpected interpreter or CLI dependency in the SDK" >&2
    exit 1
fi
echo "Normal dependencies excluding the consumer: $(( $(wc -l < "$consumer/packages") - 1 ))"
cargo test --locked --manifest-path "$manifest"
