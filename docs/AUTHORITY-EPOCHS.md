# Authority epochs and durable clock

Status: synthetic database contract and typed Rust boundary. No production service or real family data. A development-only adapter exists for parenting plans.

## The problem

Family lets people withdraw access: a grant is revoked, a Sharing Pass ends, an account is closed. A backup knows nothing about a withdrawal that came after it. Restoring that backup would quietly give the access back. A server clock that moves back has a similar effect, because expired access looks valid again.

## Rules

| Situation | What happens |
| --- | --- |
| Dump restored into another database or server, database copied, point-in-time recovery, standby promoted | The database sees that it is not the one that last recorded withdrawals. Every read and every change is refused |
| A trusted operator runs `family.begin_epoch(floor_epoch, floor_time)` | A new epoch starts. Pending schedule requests are cancelled; Sharing Passes, designated administrators and recent verification are withdrawn. Agreed schedules, records and history stay |
| Grants from an older epoch | They stay on record but do nothing until `family.confirm_grants(household, account)` confirms them against the authoritative source. Revoked grants are never confirmed |
| Clock moves back behind the last observed time of a household | Every read and every change in that household is refused until the clock catches up or a new epoch starts |
| Disk or virtual machine snapshot reverted in place | The database cannot notice this by itself. The witness below does |

The database recognizes itself by three values together: the cluster's system identifier, the database number and the write-ahead log timeline. A major-version upgrade or a planned failover changes them too, and then also needs a new epoch. That is deliberate: when unsure, access stays closed.

## Witness outside the database

Calendar and receipt answers carry the epoch and a version for that one plan. The version rises with every decision and with every change to a participant's grants for that child. It counts nothing about other children, so it reveals nothing about them.

`AuthorityWitness` in `src/parenting_storage.rs` remembers the highest pair seen. An older answer is discarded as `AuthorityRolledBack`. Changes send the pair along, and the database refuses them if it is behind or in another epoch. A committed decision raises the witness, so a database that forgets the decision is recognized as well.

The witness must be stored durably outside the database and outside its backups. `first_contact` trusts the first answer and is only for a newly enrolled plan. After losing a stored witness, start a new epoch instead.

## Operator procedure after a restore

1. Keep the service stopped. Take the highest epoch and the latest time from the witness store.
2. As the trusted database operator, run `family.begin_epoch` with both values. It refuses if the server clock is behind that time.
3. For each account, compare its grants with the authoritative source, revoke what was withdrawn, then run `family.confirm_grants`.
4. Designate administrators again. People verify themselves again.
5. Start the service and check that `family.observe_clock()` returns true.

## Limits

- Time is remembered only when a protected change or `family.observe_clock()` runs. A trusted scheduler must call the latter; none exists yet.
- If the clock was wrongly set far ahead and observed, the household stays closed until a new epoch starts.
- Record reads and record changes do not carry a witness yet. Only parenting plans do. For records, an in-place disk rollback is still undetected.
- `confirm_grants` trusts its caller. The authoritative source, GoreeCloud Identity, is not connected.
- The checks run for each row. Counting a full household of about 250 records took about 84 ms instead of 41 ms in one local PostgreSQL 16 measurement.
- No durable witness store, scheduler or production recovery exercise exists. Runtime roles cannot run any of the operator functions.

## Verification

The database suite proves the lock after a dump restore, a template copy, point-in-time recovery and a restore on a new server with the same database number. It proves each refusal while the clock is behind, and it shows that an in-place rollback is invisible inside the database but refused through the witness. Each safeguard was also removed on purpose, one at a time, to confirm that the suite fails without it. See [changelog](CHANGELOGS.md) for exact counts.

Internal document revision: rev.2. External document version: 1.0.0. Last edited: 2026-12-26T22:23:50+00:00.
