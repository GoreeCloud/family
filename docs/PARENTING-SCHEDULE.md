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

## Revision-bound change proposals (synthetic)

A separate in-memory plan wraps the existing validated schedule, starts at revision 1, and binds every projection and proposal reference to a nonzero household/child/plan fixture identifier. This is a single-child, single-household model; the identifiers are not verified membership and do not establish cross-household access. Neutral A/B slots are trusted fixture inputs, not authenticated actors. A future adapter must verify identity, role mapping, current permissions, scope and authoritative time before invoking any operation; no network exposure or alternate authorization system is admitted.

Either slot can propose one additive nonoverlapping exception strictly after the current civil day. The proposed schedule is validated before storing it, but pending proposals do not affect agreed projections. Only the other slot can accept or decline, only the proposer can withdraw, and either slot can explicitly expire a proposal on or after the first affected day. Acceptance alone increments the agreed revision. Terminal actions retain one latest receipt; references include a never-reused in-memory sequence and base revision. Stale references and cross-scope tokens fail. Projection requires the current revision but cannot revoke previously delivered copies. No implicit approval, rebasing, retrospective changes or overwrite. Matching requests advance the trusted date watermark even on rejection, preventing backdated acceptance after a late attempt. Date watermark is not a durable trusted clock. Scope/sequence uniqueness across instances, persistence, transactional concurrent access, authenticated consent/revocation, durable receipts, restore epochs, competing proposals, revision history, timed exchanges and client delivery remain separate gates.

Twenty additional synthetic tests exercise agreement, both actor slots, isolation of pending changes, decline/withdraw, expiry and observed-date rollback, stale/cross-scope references, invalid exceptions, replay, and exhaustion. Existing test and CI requirements remain in force.

## Repository-owned participant authorization (synthetic)

The repository now owns one bounded plan per child (up to 256 total), with full-width fixture identifiers, two distinct immutable participant account bindings, and explicit same-household child membership. Enrollment is a trusted fixture operation, not a user registration, custody or consent API. Both participants require direct child-scoped Schedule Read and Write grants at enrollment. The existing original-grant authorization and membership state are reused; general schedule editors, household-only grants, and delegated Sharing Passes do not confer parenting decision authority. Reads require the requesting designated participant's current direct Read. Mutations require a current active fixture session, fresh step-up, and direct Read and Write coverage for both designated accounts. The other account's active login state is not independently proven by this fixture. Loss of either participant's edit coverage freezes proposal mutations, including withdrawal; remaining authorized read access is preserved. No automatic reassignment or authority restoration.

The repository derives A/B actor slots from immutable account bindings, checks access before revealing revision errors, and exposes authorized revision refresh and bounded calendar/pending/receipt projections. Unknown or unauthorized scope returns one unavailable result. A per-plan trusted instant and civil-day watermark advances on matching requests even when access is denied; regressions are rejected, including inconsistent dates at the same instant. These inputs are server fixture values, not client assertions. Actual authoritative identity, participant consent, clock/timezone conversion, durable monotonic state, account lifecycle events, cross-household sharing, concurrent transactions and restore epochs remain unqualified. The fixture does not revoke offline copies. No endpoint or persistent adapter is enabled. Fifteen new synthetic tests cover the new repository boundary.

## Durable SQL fixture

The existing PostgreSQL fixture now implements private parenting plans and durable request records using household locks, current direct grants and fixture login identities. See [the SQL contract](../storage/postgres/README.md) for the precise boundary and evidence. SQL adds conservative permanent cancellation of affected pending requests when direct grants are changed or deleted. The stored accepted exceptions and agreed revisions survive a same-cluster logical restore. Compatibility checks passed on PostgreSQL 16.16; the PostgreSQL 18.7 target remains unqualified at this revision. No live driver or application API is connected. Full parity, authoritative time, cross-household consent, durable authority epochs and production recovery remain open.

## SQL projection and receipt reconciliation

The SQL fixture adds preceding-day assignment-change markers and scoped read-only terminal receipt retrieval. Historical receipt lookup does not replay writes; the caller must know the request sequence. Unauthorized, pending and missing receipts remain unavailable. See the SQL contract for its 296-check PostgreSQL 16.16 compatibility evidence and limitations. PostgreSQL 18.7 target verification is still blocked. No physical handoff evidence, live driver or production transport is implied.

## Validated parenting storage contract

A dependency-free driver-neutral Rust port and response decoder now validate the scope returned by SQL, contiguous civil-day windows and known terminal receipts. Malformed or failed post-dispatch mutations are uncertain; no automatic retry, and NULL is unavailable rather than proof of conflict. Recovery is read-only for a known proposal reference. The latest proposal must agree with the revision and cannot apply a pending/declined exception. This is a typed boundary, not a concrete driver, session authentication, complete schedule history verification, or a production API. See the PostgreSQL contract and source tests.

## Restore and clock protection

PostgreSQL 18.7 has since been qualified. Restored plans stay locked until a new authority epoch starts, pending requests are then cancelled, and the storage boundary keeps a rollback witness for each plan. This closes the restore-epoch and durable-clock items above for the synthetic contract. See [authority epochs](AUTHORITY-EPOCHS.md) for what remains.

## Two open requests

Decided on January 2, 2027, because the approved screens show a request from each parent at the same time. **Each parent may have one open request.** This replaces the statements above about a single pending request and about no rebasing.

| What happens | The other parent's open request |
| --- | --- |
| A yes, and both are for some of the same days | Ends as `superseded`. Nobody answered it, and its sender sees that |
| A yes for other days | Stays open and moves to the new revision of the plan. An answer that was prepared for the older plan is refused, so whoever answers has seen the plan as it is |
| A yes that fills the plan, at revision 129 | Ends as `superseded`, because no further change fits |
| No, taken back or expired | Stays as it is |

The Rust model, the database and the storage boundary follow the same rules. The calendar answer carries the newest request of each parent, newest first. A receipt can be found with the reference from before a request moved. `superseded` is different from `cancelled`, which means that access changed or a new epoch started.

Internal document revision: rev.8. External document version: 1.0.0. Last edited: 2027-01-02T08:28:29+00:00.
