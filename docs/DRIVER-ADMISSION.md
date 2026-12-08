# PostgreSQL driver admission checkpoint — 2026-12-08

Status: NOT ADMITTED. No dependency code executed, no toolchain change, no driver added.

Candidate metadata-only postgres 0.19.15 (default features false), 83 third-party packages. Local archive SHA-256 matches candidate Cargo.lock checksum for 83/83; no missing/ambiguous archives or mismatches. Candidate lock SHA-256 dd7c0db508f1b16804450f6ce1a9af11685c4831b0c89432c2e51f07f06b50b6. Local agreement is not independently verified provenance. Eleven archives contain build.rs; static keyword triage found process launch, environment and filesystem operations in compiler/build probes, not a malware determination. Four procedural macro packages previously identified. Declared license expressions include MIT, Apache-2.0, Unicode-3.0 and other alternatives; actual license text/notice obligations not yet reviewed.

Targeted public RustSec checks (2026-12-08, not a full advisory audit):
- tokio-postgres 0.7.19 meets >=0.7.18: https://rustsec.org/advisories/RUSTSEC-2026-0178.html
- postgres-protocol 0.6.13 meets >=0.6.12: https://rustsec.org/advisories/RUSTSEC-2026-0180
- tokio 1.54.1 meets >=1.54.1: https://rustsec.org/advisories/RUSTSEC-2026-0384
- tokio 1.54.1 meets >=1.53.3: https://rustsec.org/advisories/RUSTSEC-2026-0386
- ctutils 0.4.9 meets >=0.4.4: https://rustsec.org/advisories/RUSTSEC-2026-0385.html
- bytes 1.12.2 meets >=1.11.1: https://rustsec.org/advisories/RUSTSEC-2026-0007.html

Rust 1.85 remains pinned. sha2 0.11 requires 1.88 and ctutils 0.4.9 requires 1.87; installed 1.99.1 reports version only. No cargo-audit/deny/vet found on PATH. Require independent package provenance, full lockfile advisory scan, build script/macro and source review, licenses/notices, explicitly qualified compiler and connection/authentication/TLS semantics, isolated build and differential adapter tests before admission. Candidate has no approved production TLS plan.

Independent progress: src/storage_contract.rs validates already-decoded rows, explicit sorted child scopes, title and timestamp bounds, revision, pagination shape and cursor, child filter, mutation receipts and graph edge endpoint consistency. Seven tests added (86 total). This is not a driver, wire decoder, JSON parser, principal verification or authorization boundary. It cannot verify household or graph distance/authenticity from decoded rows alone.
