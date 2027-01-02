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
| Disk or virtual machine snapshot reverted in place | The database cannot notice this by itself. The witness store and the heartbeat below do |

The database recognizes itself by three values together: the cluster's system identifier, the database number and the write-ahead log timeline. A major-version upgrade or a planned failover changes them too, and then also needs a new epoch. That is deliberate: when unsure, access stays closed.

## Witness outside the database

Calendar and receipt answers carry the epoch and a version for that one plan. The version rises with every decision and with every change to a participant's grants for that child. It counts nothing about other children, so it reveals nothing about them.

`AuthorityWitness` in `src/parenting_storage.rs` remembers the highest pair seen. An older answer is discarded as `AuthorityRolledBack`. Changes send the pair along, and the database refuses them if it is behind or in another epoch. A committed decision raises the witness, so a database that forgets the decision is recognized as well.

`first_contact` trusts the first answer and is only for a newly enrolled plan. The store below does not need it.

## Witness store

`WitnessStore` in [the adapter](../adapters/postgres/src/witness_store.rs) keeps the witness in one small file. **It must lie on another disk than the database, and outside its snapshots and backups.** Set back together with the database, it notices nothing.

- It holds the highest epoch, the time of the last heartbeat, and for each plan the highest pair seen. Random identifiers and counters only, no names.
- An answer reaches a person only after the store has it on disk. If a change was made but could not be remembered, the outcome is reported as unknown, never as done.
- A found rollback closes the store for every plan, also after a restart. Only a higher epoch opens it again.
- After a start, nothing is answered until one sound heartbeat has passed.
- A missing, damaged, cut off or unwritable file is an error and never an empty start. The folder must belong to the service alone, and one process holds it at a time.

## Heartbeat

`family.heartbeat` leaves the same time in the database and in the store, for all households at once. A database that no longer knows the last beat was set back in place. The heartbeat login can do nothing else.

| Answer | Meaning |
| --- | --- |
| `sound` | Both agree. The store remembers the new time |
| `rolled_back` | The database lost a beat or an epoch. The store closes |
| `lineage` | Restored, copied or promoted. The database refuses everything by itself |
| `clock` | The server clock is behind the last beat. The database refuses until it has caught up |

No answer is an outage and never counts as a rollback. `Pacemaker` beats at once and then between every second and every hour. **The interval decides what can be missed:** if the disk is set back to a moment after the last beat, only a parenting plan that was read or changed since then can notice it.

## Operator procedure after a restore

1. Stop answering. Take the highest epoch and the latest time from the witness store (`WitnessStore::floor`). If the store is lost, use the highest epoch and the latest time you can prove, and create a new store afterwards.
2. As the trusted database operator, run `family.begin_epoch` with both values. It refuses if the server clock is behind that time.
3. For each account, compare its grants with the authoritative source, revoke what was withdrawn, then run `family.confirm_grants`.
4. Designate administrators again. People verify themselves again.
5. If the store was closed, run `WitnessStore::reopen` with the new epoch and its start time. Start the service. It answers after the first sound heartbeat.

## Limits

- Nothing runs the heartbeat yet, because Family has no service. How long a service may go on without a sound beat is still to be decided.
- If the clock was wrongly set far ahead and observed, the household stays closed until a new epoch starts. The operator then has to give a lower time than the store remembers, on purpose.
- Record reads and record changes do not carry a witness of their own yet. For them, only the heartbeat notices a rollback, and only back to the last beat.
- A plan that is enrolled in the store later than it was created is covered from that moment on.
- `confirm_grants` trusts its caller. The authoritative source, GoreeCloud Identity, is not connected.
- The checks run for each row. Counting a full household of about 250 records took about 84 ms instead of 41 ms in one local PostgreSQL 16 measurement.
- The recovery exercises use throwaway servers. None was done with a production backup. Runtime roles cannot run any of the operator functions.
- The store finds damage, not tampering. Whoever can write its folder can change it.

## Verification

The database suite proves the lock after a dump restore, a template copy, point-in-time recovery and a restore on a new server with the same database number. It proves each refusal while the clock is behind, and it shows that an in-place rollback is invisible inside the database but refused through the witness. The adapter tests do the exercise on a second server: its disk is set back, or a dump is restored into it, after access was withdrawn. They show that the access would be back without the store, and that it stays withdrawn with it. Each safeguard was also removed on purpose, one at a time, to confirm that the suite fails without it. See [changelog](CHANGELOGS.md) for exact counts.

Internal document revision: rev.3. External document version: 1.0.0. Last edited: 2027-01-02T07:30:24+00:00.
