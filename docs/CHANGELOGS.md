# Changelog

Nothing has been released or deployed. All entries describe synthetic, experimental source.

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

Internal document revision: rev.3. External document version: 1.0.0. Last edited: 2026-12-26T22:01:49+00:00.
