# trailchart development tasks.

# Run the full gate: formatting, lints, tests.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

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
