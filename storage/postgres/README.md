# PostgreSQL synthetic contract

This disposable SQL fixture is not a production migration or a Rust storage adapter. It stores only fictional scheduling/task/note titles and timestamps. It uses composite tenant foreign keys, explicit child associations, protected membership/grant tables, row-level read policies, and a restricted compare-and-swap function. Real database login identity (session_user) is used solely to exercise isolation. A household grant is not a child wildcard; child-scoped records without associations are invisible. Both endpoints must be visible for relationship discovery. Runtime logins cannot directly insert, update, delete or administer grants.

Run only on an authorized development host with an already-reviewed local immutable PostgreSQL 18 image ID:

    FAMILY_POSTGRES_IMAGE=sha256:<verified-local-image-id> bash storage/postgres/test.sh

The runner creates one network-disabled, resource-bounded, tmpfs-only disposable container and cleans it up by container ID. No host ports, mounts, production databases or image pulls. Trust authentication is deliberately limited to the isolated fixture; never copy it into deployment. Tests exercise tenant and child isolation, restricted roles, invalid associations, revocation/expiry, atomic revision conflict and concurrent edits, and logical dump/restore to a separate database within the same ephemeral cluster.

Limitations: fixture logins are not GoreeCloud Identity sessions; production role provisioning, connection pooling, transactional revocation and time-of-check races, grant scope validation, mandatory nonempty child associations at write time, safe creation/deletion, server-generated IDs, encrypted sensitive storage, migrations, independent host recovery, and Rust/API integration remain open. Definer functions require independent review; fixture superuser owns schema and bypasses RLS. No production claims or real records.
