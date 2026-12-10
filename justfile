# trailchart development tasks.

# Run the full gate: formatting, lints, tests.
check:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

# Run the test suite.
test:
    cargo test --workspace

# Run Clippy with warnings denied.
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Format all Rust files.
fmt:
    cargo fmt --all

# Clean build artifacts.
clean:
    cargo clean
