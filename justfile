# trailchart development tasks.

# Run the full gate: layering, formatting, lints, tests.
check:
    ./scripts/check.sh

# Assert the module layering: state <- protocol <- store <- {cli, server}.
boundary:
    ./scripts/check-boundary.sh

# Fail if a private address, an absolute home path or a token-shaped string is in
# the tree, plus every string in your denylist (TT_LEAK_DENYLIST). The gate runs
# this too; `leaks-history` is the one you run before publishing.
leaks:
    ./scripts/check-leaks.sh

# The same checks, over every commit message and diff. Not in the gate: it is a
# pre-publish check, and a rewrite is the only fix when it fires.
leaks-history:
    ./scripts/check-leaks.sh --history

# Run the test suite.
test:
    cargo test --workspace

# Start a real server and drive the real CLI against a temp database.
e2e:
    ./scripts/e2e.sh

# Build the release binaries.
release:
    cargo build --release

# Install the binaries and the `tt` alias into ~/.local/bin.
install: release
    install -m755 target/release/trailchart target/release/trailchartd ~/.local/bin/
    ln -sf trailchart ~/.local/bin/tt

# Run Clippy with warnings denied.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Format all Rust files.
fmt:
    cargo fmt --all

# Clean build artifacts.
clean:
    cargo clean
