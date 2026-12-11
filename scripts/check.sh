#!/usr/bin/env bash
# The gate. One definition, called by `just check` and by CI, so a green run
# locally means a green run there.
set -euo pipefail
cd "$(dirname "$0")/.."

./scripts/check-leaks.sh
./scripts/check-boundary.sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
