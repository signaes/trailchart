#!/usr/bin/env bash
# The gate. One definition, called by `just check` and by CI, so a green run
# locally means a green run there.
set -euo pipefail
cd "$(dirname "$0")/.."

./scripts/check-leaks.sh
./scripts/check-boundary.sh
./scripts/check-trailers.sh
cargo fmt --all --check
# Twice, on purpose: the default features are what users install, and `--all-features`
# is the only way the server half is ever compiled or tested. A gate that checks one of
# them leaves the other to rot quietly.
cargo clippy --workspace --all-targets -- -D warnings
cargo machete
cargo audit
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
