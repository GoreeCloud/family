# Implemented features

**No feature is ready for a family to use.** Everything below is synthetic source with tests. There is no sign-in, service, real data, release or deployment. The database connection is for development only. [FEATURES.md](FEATURES.md) holds the detailed milestone history.

| Capability | Where it exists | Evidence |
| --- | --- | --- |
| Permissions per household, child, data class and action, with expiry, revocation and recent verification | Rust model, PostgreSQL contract | Rust and database tests |
| Appointments, events, tasks, notes and reminders: titles, dates, links, edit conflicts, change history | Rust model, PostgreSQL contract | Rust and database tests |
| Sharing Passes, privacy preview, access review and withdrawal | Rust model, PostgreSQL contract | Rust and database tests |
| Parenting schedules, agreed exceptions, one open change request for each parent, and receipts | Rust model, PostgreSQL contract | Rust and database tests |
| Authority epochs, durable clock and rollback witness | PostgreSQL contract, Rust storage boundary (parenting plans only) | Rust and database tests |
| Live database connection for parenting plans: local socket, proven ordinary login, deadlines, unknown outcomes | [PostgreSQL adapter](../adapters/postgres/README.md), development only | Live tests on PostgreSQL 18.7 |
| Durable witness store and heartbeat: notices a database that was set back in place, and keeps withdrawn access withdrawn after a restore | [PostgreSQL adapter](../adapters/postgres/README.md), development only. Parenting plans for every read and change, everything else back to the last beat | Backup and restore exercises on PostgreSQL 18.7 |
| Emergency card, document inbox and lifetime transfer rules | Rust model only | Rust tests |
| Installable web app with the approved Two homes screens and made-up data: where the child is, nights per home, adding an event, asking for nights, answering a request, a lost answer, lists of each home, the child’s pages, settings, GoreeCloud Labs, first steps, tips, offline use, waiting for the plans, and a menu for copying, cutting and pasting | [Web app](../web/app/README.md) | Unit tests and browser checks of the finished build |
| Public demo of the web app with the made-up family, as a build of its own, with a workflow that puts it online by hand | [Web app](../web/app/README.md#public-demo) | A check of every file, and browser checks of the finished build |
| Dashboard, calendar, timeline and relationship preview with fictional data | Static web preview | Model tests. Later screens have no browser qualification |

Platforms: the Rust core is tested on Linux x86_64. The database contract is tested on PostgreSQL 18.7. The web app is tested in Chrome on Linux only, not on a real phone. No Android or desktop app exists.

Internal document revision: rev.8. External document version: 1.0.0. Last edited: 2027-01-02T13:41:27+00:00.
