# Implemented features

**No feature is ready for a family to use.** Everything below is synthetic source with tests. There is no sign-in, service, database connection, real data, release or deployment. [FEATURES.md](FEATURES.md) holds the detailed milestone history.

| Capability | Where it exists | Evidence |
| --- | --- | --- |
| Permissions per household, child, data class and action, with expiry, revocation and recent verification | Rust model, PostgreSQL contract | Rust and database tests |
| Appointments, events, tasks, notes and reminders: titles, dates, links, edit conflicts, change history | Rust model, PostgreSQL contract | Rust and database tests |
| Sharing Passes, privacy preview, access review and withdrawal | Rust model, PostgreSQL contract | Rust and database tests |
| Parenting schedules, agreed exceptions, change requests and receipts | Rust model, PostgreSQL contract | Rust and database tests |
| Authority epochs, durable clock and rollback witness | PostgreSQL contract, Rust storage boundary (parenting plans only) | Rust and database tests |
| Emergency card, document inbox and lifetime transfer rules | Rust model only | Rust tests |
| Dashboard, calendar, timeline and relationship preview with fictional data | Static web preview | Model tests. Later screens have no browser qualification |

Platforms: the Rust core is tested on Linux x86_64. The database contract is tested on PostgreSQL 18.7. No Android, desktop or installable web app exists.

Internal document revision: rev.1. External document version: 1.0.0. Last edited: 2026-12-26T16:53:30+00:00.
