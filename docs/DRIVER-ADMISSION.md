# PostgreSQL driver admission

**Status, 2026-12-26: admitted for development and tests only. NOT ADMITTED for production or real family data.** The sections from December 8 are kept as they were written.

## Admission for development — 2026-12-26

| Question | Answer |
| --- | --- |
| What | `postgres` 0.19.15 without default features, exactly pinned, only in [adapters/postgres](../adapters/postgres/README.md). The core still has no third-party packages |
| Same packages as reviewed | The adapter's lock holds the same 83 third-party packages, versions and checksums as [the candidate lock](qualification/postgres-0.19.15-candidate.lock) |
| Known vulnerabilities | RustSec database at commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`: 1,674 entries, 36 for these packages, none open. The same check reports known entries when older versions are put in |
| Compiler | Rust 1.99.1, and 1.88 as the oldest supported; 1.89 since 2027-01-02, for the lock of the witness store. The core keeps 1.85 |
| Tested live | PostgreSQL 18.7 in a throwaway container without a network, SCRAM-SHA-256 through a local socket, bound parameters, deadlines, lost answers, and two parents deciding at once |

**Still blocking production:** source and license review of every indirect package, real accounts from GoreeCloud Identity, connections across machines with TLS, reuse of connections, the storage operations outside parenting plans, a witness for records, and an independent review.

## Checkpoint — 2026-12-08

Status then: not admitted for production. Initial metadata-only checkpoint below is historical; see the later successful isolated build. No driver added to the active Family manifest or toolchain change.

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

## Isolated development build — 2026-12-08
The candidate lock is preserved as qualification/postgres-0.19.15-candidate.lock, NOT the active Cargo.lock. See qualification/postgres-0.19.15-source-license-evidence.json for 61 Linux package license-file hashes, source metadata and four driver crate comparisons. All 86 packaged src/ files matched the complete corresponding src/ trees in the four stated upstream GitHub commits. These comparisons do not cover every transitive crate, manifests outside src, publisher identity or every license obligation.

A fresh owner-private staging directory was populated from the 83 cached archives, each verified against the previously public-index-checked lock checksum. Extraction rejected absolute/traversal paths, nonregular entries and duplicate files; file and aggregate byte caps applied. Cargo directory source replacement used per-file SHA256 manifests and original package checksums. The source/lock/vendor/toolchain were read-only inside Bubblewrap 0.10.0; isolated namespaces, cleared environment, dropped capabilities, private temporary HOME/CARGO_HOME, no host home, mounted network service socket or host network. Only dedicated target output was writable on the host. The system /usr was read-only. The build used a 150-second outer timeout, two jobs and offline/locked Cargo. Initial attempt failed because the cc alternatives symlink resolved outside the sandbox. Explicit verified /usr/bin/gcc (13.3.0) resolved it without mounting host /etc. Rust 1.99.1 compiled the candidate and a minimal synthetic executable invoking postgres::Config::new(); exit 0, compile elapsed 13.21s. No actual database connection. Build scripts and procedural macro code executed ONLY within this isolated qualification build; they have not been admitted to the project. No executable or vendor tree committed. Active Rust 1.85 manifest/lock unchanged.

The previously qualified PostgreSQL 18.7 image is not present on the laptop; no local PostgreSQL client/server tooling found there. The verified image remains on the VPS, which lacks the required Rust tools. Next qualify a reviewed disposable colocated build/database environment and real driver parameter binding, socket authentication, deadlines and all six storage operations; no trust authentication or unrestricted service exposure for production. Production admission remains blocked by outstanding transitive source/provenance, license attribution, TLS/identity, integration and independent review.
