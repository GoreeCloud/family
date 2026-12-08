# Private family collaboration

Status: synthetic collaboration foundation; no deployed multi-user application.
Decision: collaboration is a core Family capability, not a separate sync product.

## User experience
- Invite a trusted adult to the household through an expiring, account-bound invitation. Acceptance is explicit; an invitation must not confer authority over a child or access to records by itself.
- Each person signs in separately. A shared household view includes only authorized children and records. No shared password, public links, automatic household-wide child access or default access to health, injury, identity or document records.
- Collaborators can create and revise appointments, events, tasks, reminders and notes when granted read/write scope. Both people see the latest authorized changes after refresh. Show pending offline edits separately from committed revisions.
- Shared task assignment, ownership, completion and handoff: assignees must have the relevant scope; private tasks remain private. Comments and mentions are scoped to the parent record; notification previews contain no personal record data.
- Record activity displays who changed what category of fields and when, for authorized editors. Full content history and rollback require separate retention, consent and permission review; no old sensitive values in activity metadata.
- Conflict workspace: show the latest authorized version beside the user's pending edit, choose fields to retain, and explicitly submit against the latest revision. Never silently overwrite, auto-merge medical/identity records, or auto-retry an uncertain write.
- Optional proposals for sensitive changes, approval workflows, acknowledgment/read receipts and caregiver handoff summary. Permissions, retention and export access remain independent. Presence/typing indicators are optional and off by default; no activity tracking outside the application.
- Design: a Shared workspace in More or adaptive navigation, record-level collaborator badges where authorized, activity inspector, assigned-to-me task filter, clear permission and conflict states, accessible keyboard and mobile controls. Final placement and naming are candidates.

## Authorization and mandatory platform boundaries
Owner/administrator, editor, and viewer are proposed UX labels; server authority is the existing explicit household/child and data-class grants. Administrative invitations and grant changes require a separately verified authority and step-up; normal edit rights do not confer grant administration, identity changes, export or deletion. Newly invited collaborators receive no implicit sensitive access. A user can belong to several households without cross-household disclosure. Revocation applies to subsequent authorized requests; already downloaded/offline copies cannot be recalled. No actual invitations, accounts or membership management implemented.
Identity: authoritative session, invitations/account binding and membership/permission integration; GoreeShield: explicit sharing/consent and retention; Open Sync: consent-controlled synchronization, replay/conflict handling and recovery (no competing sync backend); Mesh: integration contracts and orchestration; Wardveil: threat detection, invitation abuse and security monitoring; GoreeCloud UI: accessible design. Notify for private, content-free alerts; DAV integration only for authorized calendar/task projections. All production contracts require qualification.

## Implemented synthetic milestone
The in-memory Repository now attributes creation and updates to the trusted fixture actor and time. Each record retains up to 32 metadata-only changes, flags omitted earlier revisions, and exposes history only with current Read AND Write across every scope. No historical title, date value, clinical information or document content in history. EditPatch supports independent title and due-date changes (including clearing the due date), requires an exact expected revision, validates content, and returns Updated, Unchanged, or Conflict with current revision ONLY after read/write authorization. Stale requests do not change the record or history; no-op patches retain the revision. Existing repository update path shares the history. In-memory serialized mutation only; not a durable audit trail, actual user authentication, network API or synchronization. Account IDs and timestamps remain private metadata; do not expose to logs or notifications.

## Delivery sequence
COLLAB-01: synthetic edit/conflict/history tests (implemented in draft).
COLLAB-02: persistent revision metadata, atomic field patches and concurrent editor transaction tests in PostgreSQL (isolated fixture implemented; production connectivity pending).
COLLAB-03: authenticated account invitations, membership and scoped grant lifecycle with consent and revocation.
COLLAB-04: shared workspace, record activity, task assignment and explicit conflict resolution in PWA and Android.
COLLAB-05: scoped comments, mentions, proposals/approvals, handoffs and optional presence with content-free Notify integration.
COLLAB-06: Open Sync offline queue, idempotency/uncertain write reconciliation, revision conflict recovery, access revocation and security/accessibility acceptance.

No real users or family information are involved in development tests. Family's persistent database adapter, production Identity/GoreeShield/Open Sync integrations, runtime UI and actual account management remain open. Prior driver qualification stays intact.

## PostgreSQL collaboration checkpoint
The isolated database now has transactional revision metadata (32 per record), actual fixture login attribution, field-presence patch flags, revision conflicts, no-op receipts and an editor-only history function. Existing create/update operations share the trigger. The fixture confirms two distinct logins racing one revision yield exactly one successful edit and one conflict, record and history rollback together, backup restoration retains history, shared-child/tenant checks remain enforced and revoked editors lose history access. 161 total database checks passed (32 new). The fixture does not provide actual user accounts, durable production auditing, a migration of existing family records, driver connectivity or synchronized client collaboration. The server-side actor mapping, retention consent and transport response mapping require qualification.
