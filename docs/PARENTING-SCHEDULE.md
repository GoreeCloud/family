# Parenting schedule foundation

Status: experimental civil-day computation only. No custody adjudication, authenticated service, actual family data, timed exchange or synchronization.

## Contract

- CivilDay uses validated proleptic Gregorian dates in years 1–9999; date arithmetic is bounded and does not represent an instant.
- A schedule begins on an explicit inclusive anchor, with a repeating sequence of 1–56 neutral A/B care slots. Examples: alternating weeks (7 A, 7 B), 2-2-3 (A A B B A A A B B A A B B B), alternating weekends with a designated weekday pattern, or a custom sequence. Labels are not account/guardian identities.
- Up to 128 already-agreed inclusive date exceptions override the assignment without moving the recurring phase. Exceptions must be on/after the anchor and cannot overlap, including same-slot overlaps. No implicit precedence.
- Queries before the anchor fail. Projection accepts an inclusive 1–366 day window and reports the slot, exception status and whether the assignment differs from the preceding scheduled day. An assignment change is not evidence of a completed physical exchange. At the anchor no preceding assignment exists.
- The engine is deterministic and dependency-free. It has no database, network, calendar-provider, account/grant, or notification capability. It cannot validate whether a plan is agreed, authorized or legally binding.
- Future service must pass an authorized immutable revision with explicit child/household scope, verified role mapping and revocation checks. Proposed changes cannot affect agreed projections before recorded acceptance. A future snapshot expiration/version boundary must prevent displaying a superseded plan. Date-only arithmetic must not be mistaken for IANA-zone timed exchanges; qualify timezone gaps/folds separately. No clinical or legal advice.

## Verification

Twelve synthetic tests cover Gregorian date boundaries and round trips, alternating weeks, 2-2-3, alternating weekends, exceptions, adjacency/overlap rejection, capacity, pre-anchor failure, range boundaries and date-based behavior across a DST-transition date. No IANA timezone resolution is implemented or tested. The initial candidate compiler Clippy check flagged manual ceiling division; replaced with stable integer div_ceil, then rerun both toolchains. Existing test suites remain required. The source and CI evidence are authoritative, not this description.

## Next implementation gates

Qualify the shared child scope and plan revision/approval contract before persistence or a real UI. Add actual transport and native/web views only through authorized API projections; use synthetic fixtures until protected storage, identity, sync, consent and recovery qualify.

Internal document revision: rev.1. External document version: 1.0.0. Last edited: 2026-12-14T18:27:51+00:00.
