# Development
Rust 1.85 or compatible. No third-party crate dependencies.
Run cargo fmt --all -- --check, cargo test --locked --offline, and cargo clippy --all-targets --locked --offline -- -D warnings. Tests use synthetic IDs only. No installed product CLI, server, database or real record processing. CI and production acceptance remain separate.
