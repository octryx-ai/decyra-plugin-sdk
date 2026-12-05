#!/usr/bin/env bash
# The CI gate, locally: format, lints (host and wasm32-wasip2), the probe
# component, tests.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p decyra-plugin -p probe-plugin --target wasm32-wasip2 --locked -- -D warnings
cargo build -p probe-plugin --target wasm32-wasip2 --release --locked
cargo test --workspace --locked
oversized=$(find crates examples -name '*.rs' -exec awk 'END { if (NR > 300) print FILENAME ": " NR }' {} \;)
if [[ -n "$oversized" ]]; then
  echo "files over 300 lines:"; echo "$oversized"; exit 1
fi
echo "all checks passed"
