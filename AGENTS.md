# Family repository engineering scope

Use synthetic data only. Never add personal family records, deployment endpoints, access tokens or credentials to source, tests, issues, logs or documentation. Maintain the public AGPL-3.0-or-later source and preserve third-party notices. This repository is experimental and not a production authentication boundary. Keep household and child scope checks intact; no public routes, implicit access or alternate cloud sync backend. Do not expose health/identity details through metadata, previews or notifications. Prefer bounded pure modules and isolated tests. Do not add dependencies without provenance, license and security review.

Before proposing changes, review exact source and applicable contracts; run Rust 1.85 and the pinned candidate compiler fmt, offline locked tests and strict Clippy, and applicable Node model checks. PostgreSQL or client runtime changes require relevant separate qualification. Report results and limitations accurately. Preserve existing branches and history, use reviewable PRs, and do not merge or deploy by implication. Use the existing source and documentation roles, not duplicate product ownership.

Internal document revision: rev.1. External document version: 1.0.0. Last edited: 2026-12-14T18:27:51+00:00.
