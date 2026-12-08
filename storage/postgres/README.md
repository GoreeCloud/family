# PostgreSQL synthetic contract

This disposable SQL fixture is not a production migration or a Rust storage adapter. It stores only fictional scheduling/task/note titles and timestamps. It uses composite tenant foreign keys, explicit child associations, protected membership/grant tables, row-level read policies, and a restricted compare-and-swap function. Real database login identity (session_user) is used solely to exercise isolation. A household grant is not a child wildcard; child-scoped records require at least one associated profile at commit. Both endpoints must be visible for relationship discovery. Runtime logins cannot directly insert, update, delete or administer grants.

Run only on an authorized development host with an already-reviewed local immutable PostgreSQL 18 image ID:

    FAMILY_POSTGRES_IMAGE=sha256:<verified-local-image-id> bash storage/postgres/test.sh

The runner creates one network-disabled, resource-bounded, tmpfs-only disposable container and cleans it up by container ID. No host ports, mounts, production databases or image pulls. Trust authentication is deliberately limited to the isolated fixture; never copy it into deployment. Tests exercise tenant and child isolation, restricted roles, invalid associations, revocation/expiry, atomic revision conflict and concurrent edits, and logical dump/restore to a separate database within the same ephemeral cluster.

The schema and definer functions belong to a dedicated non-login, non-superuser owner; runtime roles cannot assume it or create public-schema objects. Grants have composite profile foreign keys. Deferred constraints require at least one child association at commit. Protected writes require READ COMMITTED, take a shared household lock, then recheck grants using a fresh command snapshot; membership/grant/scope mutations take an exclusive household lock. Tests exercise a waiting writer after revocation commits. This is coarse household-level serialization, not a production scalability guarantee.

Limitations: fixture logins are not GoreeCloud Identity sessions; production connection pooling, safe creation/deletion, grant administration, consistent lock ordering for multi-household provisioning, long-lived read snapshots and revocation of already returned data, server-generated IDs, encrypted storage, migrations, independent host recovery, and Rust/API integration remain open. Table owner bypasses RLS by design inside narrowly scoped definer functions; independent review remains required. No production claims or real records.
