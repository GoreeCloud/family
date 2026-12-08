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

## Registry, advisory and compiler qualification follow-up
All 83 locked archives previously matched the local lock. HTTPS public crates.io sparse-index metadata matched all 83 version/checksum pairs; none yanked. There are 82 distinct names; wasi appears twice and neither version has a matching entry in the inspected snapshot. See qualification/postgres-0.19.15-evidence.json (review evidence, not an active dependency lock).

Retrieved RustSec advisory-db commit 35cac1c5054654c38bccc4e77818412dd03f1f3d, inspected 1609 advisory entries by locked package name, 36 matching entries. Each locked version met a sufficient simple >= patched-version branch. This is point-in-time review, not a general semver audit tool or proof of absence of vulnerabilities. OSV batch request returned URLError; no OSV pass claimed.

Linux x86_64 metadata resolves 61 third-party packages, seven build-script targets and one procedural macro target (async-trait). Reviewed build-script execution surfaces and scanned async-trait source for filesystem/process/network leads. Compiler probes, OUT_DIR generation and cleanup are expected observed behaviors; no complete source audit or macro dependency audit claimed. License declarations inventoried; license text/notice and publisher/source provenance remain outstanding.

Official Rust 1.99.1 release: https://blog.rust-lang.org/2026/10/15/Rust-1.99.1/. Installed alternate compiler reported commit 58cf8f9c35b355199727627d07ae34a4e2846d67. Existing dependency-free Family core: 109/109 tests, fmt and strict Clippy passed offline on both 1.85 and 1.99.1. Candidate compiler CI is separate from the minimum-version check, not a toolchain upgrade or driver compile.

GoreeCloud Database documents PostgreSQL/FastAPI development support, but not production project provisioning/identity; Open Sync documents no connected Rust PostgreSQL adapter. Mesh remains a required integration boundary. No reuse of unqualified identity or competing sync backend.

Driver remains NOT ADMITTED. No candidate package code, build scripts or macro executed. Next qualify source/license provenance, isolated build, TLS/local socket and actual identity/cancellation/adapter behavior before real data. Do not substitute shared development tokens or trust authentication for production.
