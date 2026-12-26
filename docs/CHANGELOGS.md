# Changelog

Nothing has been released or deployed. All entries describe synthetic, experimental source.

## 2026-12-26 — The first real screens

**Added**

- An installable [web app](../web/app/README.md) with the approved Two homes screens: sign in, Today, Calendar, a request, a lost answer, the child and To do, for phone, tablet and computer, in light and dark. Made-up data only.
- An answer really changes the plan, once. A lost answer is looked up and never sent again.
- It opens without a connection, updates as a whole, and a faulty version can be taken back.

**Checks**

- 14 tests of the day rules and the offline part, and more than 1,500 checks of the finished build in Chrome. They also run in hosted checks.

**Not included:** sign-in, a service, real data, and every screen that is not drawn and approved yet. The older fictional preview stays until its parts are drawn again.

## 2026-12-26 — First live database connection

**Added**

- A [PostgreSQL adapter](../adapters/postgres/README.md) for parenting plans, for development only. It connects through a local socket, accepts only a login that proved itself with SCRAM-SHA-256 and has no special rights, gives every request a deadline and never repeats a change.

**Checks**

- Nine tests against a live throwaway PostgreSQL 18.7: two parents agreeing, 366 days, refused logins, withdrawn access, a restored database, a blocked change, eight rounds of accepting and withdrawing at once, a lost answer and a lost request. They also run in hosted checks.

**Unchanged:** the core has no third-party packages and still supports Rust 1.85. Nothing is approved for real family data.

## 2026-12-26 — Official icon

Family has its own approved icon. The fictional web preview shows it in place of the letter F, in the browser tab and for home screens. A missing space in the heading on phones is fixed.

## 2026-12-26 — Authority epochs and durable clock

**Security**

- A restored, copied or promoted database refuses every read and change until a trusted operator starts a new authority epoch. Before this change, restoring a backup brought back access that had been revoked after the backup.
- Starting an epoch withdraws pending schedule requests, Sharing Passes, designated administrators and recent verification. Grants count only after they are confirmed in the current epoch.
- A clock that moves back can no longer revive expired access or a late approval.
- The Rust storage boundary recognizes answers from a reverted database through a witness kept outside it.

**Changed behavior**

- An accepted Sharing Pass no longer survives a restore. The old check expected it to stay active; it now expects the pass to be revoked, and the withdrawal checks that followed use a new pass.
- `ValidatedParenting::new` needs an `AuthorityWitness`. The port passes the witnessed stamp with every change.

**Checks**

- The PostgreSQL suite grew from 297 to 397 checks and now also runs in hosted checks, on the pinned PostgreSQL 18.7 image. Until now, hosted checks did not run SQL.
- Rust tests grew from 212 to 221.

**Documentation**

- Added the required repository documents that were missing, and [authority epochs](AUTHORITY-EPOCHS.md).

## 2026-12-14 — Parenting plans

Civil-day schedules, revision-bound change requests, participant authorization, a persistent database contract with receipts, and validated storage answers. See [parenting schedule](PARENTING-SCHEDULE.md).

## 2026-12-08 — Foundation

Synthetic policy, records, collaboration, Sharing Passes, database contract and fictional web preview. See [implemented features](IMPLEMENTED%20FEATURES.md).

Internal document revision: rev.5. External document version: 1.0.0. Last edited: 2026-12-26T23:16:01+00:00.
