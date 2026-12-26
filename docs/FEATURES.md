# Features

## Implemented
Experimental, synthetic Rust policy evaluator: explicit household/child scope, per-class and per-action grants, all-linked-child authorization, expiry/revocation, recent step-up for identity/export, constant redacted notification previews. A bounded in-memory synthetic repository supports appointment/event/task/note/reminder title metadata, household and child-filtered reads, optimistic revisions, and authorized record links. No production authorization or end-user workflow. See SECURITY-FOUNDATION.md.

## Planned
- Household and child profiles, family-wide and individual dashboards, calendar and agenda, recurring appointments/events, tasks, reminders and notes.
- Personal identity information, health histories, clinician and parent provenance, medication records, injuries/recovery, growth, documents and scoped emergency sharing.
- Education, activities, routines, milestones, life timeline, linked records, appointment preparation, document inbox and daily briefing.
- Local-only and self-hosted use, native Android, PWA, CLI, scoped API, encrypted storage and backups, caregiver permissions, masked identity fields, selective export and deletion.
- Optional consent-scoped integrations, FHIR/CalDAV/iCalendar import/export, reviewed AI assistance and offline sync subject to qualification.

No clinical diagnosis, medication decisions, default location tracking, public child profiles or external AI processing of sensitive records by default.

A separate PostgreSQL 18.7 synthetic contract passed 35 checks on a disposable local-image container: tenant/profile/class grant filtering, restricted update, concurrent revision conflict, revocation/expiry and logical dump/restore. Not wired into Rust or a production service.

Database hardening: dedicated non-login, non-superuser schema/function owner, constrained grant profile references, deferred nonempty child association constraints, serialized household authorization mutations and protected READ COMMITTED updates, including a waiting-writer revocation test. Still synthetic; long-lived read snapshots, application authentication and adapter remain unqualified.

Typed transport-neutral synthetic API: get/list/related/update, validated paging, uniform unavailable mapping, revision-only update receipt, fixture adapter. 39 Rust tests and 47 separate PostgreSQL checks passed. No HTTP or Rust database connection.

Fictional responsive dashboard preview: Home, Calendar, Children, Tasks and More, child filtering, search, record inspector, related records, ephemeral completion, light/dark. Eight Node model tests and 14 Chromium browser checks at each of 1280 and 500 CSS pixels passed. No actual PWA, real data, persistence, API transport or authentication.

Weekly calendar and fictional practice record creation/rescheduling candidate: seven-day navigation, day counts, fixed titles and child scope selection, date/time validation and in-memory changes. Fifteen web model tests and 39 Rust regressions passed. Updated browser behavior remains unqualified. No actual PWA, network transport or personal-data entry.

Fictional appointment preparation and follow-up workspace: three opt-in linked record templates, inherited child associations, reciprocal links, duplicate prevention, progress and date-difference review. 23 model tests passed; changed browser candidate not qualified. No real records or clinical recommendations.

Life Timeline and daily Family Briefing fictional preview: type/child/search/date-order filters, deterministic reference date, grouped scheduled/due/overdue/note/upcoming projections, completion-aware tasks and linked appointment records. 33 model tests passed; browser interaction of changed candidate remains unqualified.

Family Knowledge Graph: synthetic Rust typed graph request with bounded breadth-first traversal over authorized records, visible induced edges, distances and visible-only truncation; separately implemented fictional web graph explorer with explicit reciprocal links. 45 Rust tests and 40 web model tests passed. No live graph endpoint, PostgreSQL graph adapter, browser runtime qualification or actual records.

Scoped Emergency Information Card: synthetic Rust all-or-nothing field projection with explicit child membership, source and emergency Read/Export grants and step-up, plus fictional selective preview in More. 54 Rust and 45 web model tests passed. Clearing lifecycle implemented in source but browser qualification pending. No actual emergency use, medical facts, export transport, persistence or authentication.

Fictional document inbox: trusted source candidates, source/destination grants, explicit revision-bound review, terminal reject, acceptance through existing synthetic repository, source receipt and separate web prototype. 63 Rust and 50 frontend model tests passed; OCR, real files, persistence, durable provenance, API transport and browser runtime remain unimplemented/unqualified.

Lifetime Profile Transfer: experimental metadata-only policy with fixed recipient binding, explicit single-child selection, exact record revisions, step-up, recipient acceptance, revocation and completion revalidation. 72 Rust and 50 existing frontend model tests passed. No real data transfer, UI, ownership changes, legal eligibility decisions, durable consent, authenticated API or storage.

Protected PostgreSQL creation: 70 isolated checks passed with PostgreSQL 18.7, including 23 additional creation checks and restored newly created records. No live server, direct Rust database connection, API creation endpoint or actual data.

Typed creation: 79 Rust tests (7 added), shared content validation, explicit canonical scopes, adapter-controlled ID and revision-only-plus-ID receipt, denied/hidden/collision/capacity error mapping and one-shot trusted fixture allocation. PostgreSQL 70 prior checks unchanged; no actual driver or live API.

PostgreSQL Knowledge Graph fixture: 97 isolated database checks (27 added) verify bounded visible traversal, hidden bridges, cycles, shortest paths, scopes and visible truncation after restoration. No direct Rust database adapter or production graph endpoint.

Storage response contract: 86 Rust tests (7 added) validate decoded rows, page shape, mutation receipts and edge endpoints. Targeted cached dependency checksum and advisory review documented; driver remains unadmitted.

Validated storage bridge and graph response decoder: 99 Rust tests, including 13 additional contract checks. Six operations connected to a driver-neutral test double with pre-I/O validation and generic failures. Real driver not admitted; prior PostgreSQL 97 unchanged.

Related-result database contract: 116 PostgreSQL checks (19 added), distinguishing unavailable origins from visible empty pages while preserving row-level security and bounded pagination. Driver admission and live integration remain outstanding.

Statement-consistent PostgreSQL read policy: 129 checks (13 added), with gated concurrent revocation, subsequent read denial and statement-time expiry consistency. Private write helper, READ COMMITTED restriction, existing write race preserved. Production timeouts and driver integration remain outstanding.

Bounded request lifecycle: process-local admission, per-account and total limits, trusted fixture binding checks, monotonic deadline checks, one-shot connection disposal and distinct uncertain-write outcome. 109 Rust tests (10 added), no actual pool, driver, network or authentication.

Driver qualification milestone: isolated postgres 0.19.15 compiled on installed Rust 1.99.1 and constructed synthetic configuration. Active core stays dependency-free; no live adapter or database connectivity. Evidence and inactive candidate lock recorded.

Private multi-user collaboration: synthetic revision-bound field editing, scoped metadata history (32 entries), simultaneous-editor conflict regression, explicit no-op and conflict outcomes. 118 Rust tests (9 added). Invitations, task assignment, comments, proposals, notifications, offline synchronization, actual PostgreSQL persistence and collaboration UI remain planned; see COLLABORATION.md.

Persistent collaboration fixture: 161 PostgreSQL checks (32 additional) verify atomic field patches, distinct-editor conflicts, transactional history, restore, bounded retention and current editor authorization. No production accounts or connected client.

Typed collaboration integration: 124 Rust tests and 164 PostgreSQL fixture checks; Patch/History dispatch, validated receipts and current-revision history envelope, uncertain-write handling. No real driver or HTTP/UI integration.

Sharing Pass foundation: account-bound, confirmed, time-limited child/category View/Edit invitations in the synthetic repository, using existing grants and scoped revocation. 133 Rust tests (9 added). No actual invitation delivery, identity, production consent or persistent invitation lifecycle.

Privacy Preview and cascading authority withdrawal: 139 Rust tests (6 added). Minimal pass-only impact, full-scope source separation, issuer withdrawal cascades, unrelated permissions preserved, and view-pass/write-only escalation prevention. Synthetic repository only; SQL provenance parity and actual invitation persistence remain outstanding.

Persistent Sharing Pass fixture: 201 PostgreSQL checks (37 added), separate authorization provenance, private fixture identity/step-up data, account-bound offer/status/accept/revoke, serialized acceptance, issuer grant/admin cascade and selected record creation/edit/history. No production invitation service; recipient withdrawal/rejoin policy, expiry/restore qualification, SQL Privacy Preview and typed invitation integration outstanding.

Access Review Center and persistent Privacy Preview: 233 PostgreSQL checks (32 added); withdrawal/rejoining, account deactivation/reactivation, stale/future verification, actual expiry and active-pass logical restore tested. No connected UI or production authority synchronization.
