# Development
Rust 1.85 or compatible. No third-party crate dependencies in the core. The [PostgreSQL adapter](../adapters/postgres/README.md) is separate: it has its own lock, needs Rust 1.89 or later and has its own live tests.
Run cargo fmt --all -- --check, cargo test --locked --offline, and cargo clippy --all-targets --locked --offline -- -D warnings. Tests use synthetic IDs only. No installed product CLI, server, database or real record processing. CI and production acceptance remain separate.

Hosted CI uses a pinned checkout action, Rust 1.85.0 with rustfmt and clippy, offline locked tests and read-only repository permissions. Hosted success must be independently read back.

Hosted checks also run the database contract on the pinned PostgreSQL 18.7 image. To run it yourself, see storage/postgres/README.md. No production database access is required. The initial 26-check run passed on PostgreSQL 18.7; tested schema/seed/runner hashes are recorded in the project execution receipt.

The subsequent hardening fixture passed 35 checks against the same PostgreSQL 18.7 image, including concurrent permission revocation. The fixture remains isolated and separate from hosted Rust CI.

Driver-facing SQL page functions and typed Rust dispatch: 39 Rust tests, 47 PostgreSQL fixture checks. Dependency admission remains blocked; see API-CONTRACT.md.

The [web app](../web/app/README.md) needs Node 24, or 22.18 and later, and has its own locked packages and checks.
