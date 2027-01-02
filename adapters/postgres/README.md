# PostgreSQL adapter

Connects the parenting storage boundary of the core to a live PostgreSQL 18. **Development only.** Made-up data only; not approved for a family to use.

## What it does

- **Local only.** It accepts a socket folder on the same machine. There is no way to give it a network address, so there is no TLS either.
- **Proven login.** It asks the server who is connected and how that was proved. Anything but SCRAM-SHA-256 for exactly the requested login is refused, and so is a server that trusts every local connection.
- **Ordinary login.** Superusers, and logins that can bypass row security, replicate, or create roles or databases, are refused.
- **PostgreSQL 18 only**, and never a standby.
- **A deadline for everything.** The caller sets it, with 30 seconds as the limit. The database gives up slightly earlier than the caller, so that a timeout is normally a clear answer.
- **No retries.** A change counts as done only after its commit. If the answer is lost, the core reports the outcome as unknown, and it can be looked up with a receipt.
- **Remembers outside the database.** The witness store and the heartbeat notice when the database was set back to an older disk state, and then close. See [authority epochs](../../docs/AUTHORITY-EPOCHS.md).
- **Bound parameters only.** The database splits its own answers into short typed columns, with at most 366 days.

## What it does not do

- Records, Sharing Passes and other storage outside parenting plans.
- Reuse connections. Each one belongs to one login and ends after its first failure.
- Real accounts. The logins are database logins, not GoreeCloud Identity.
- Limit the size of a single message from the server. A hostile server could use up memory, so the server is trusted for that.
- End a stuck connection itself. The caller gets its answer on time, but the waiting thread stays until the server closes the connection.
- Erase the password from memory after use.

## Checks

Rust 1.89 or later, for the file lock; hosted checks use 1.99.1. The adapter has a lock file of its own, so that the core stays free of third-party packages.

    cargo fetch --locked
    cargo test --locked --offline
    FAMILY_POSTGRES_IMAGE=sha256:<verified-local-image-id> bash test.sh

`test.sh` starts a throwaway database without a network, with random passwords, and removes it afterwards. On request of a test it copies that server, stops the copy, sets its disk back or restores a dump into it. See [driver admission](../../docs/DRIVER-ADMISSION.md).
