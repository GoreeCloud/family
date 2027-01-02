# Integrations

**No integration works today.** This table records responsibility and what is missing.

| System | Responsibility | State |
| --- | --- | --- |
| GoreeCloud UI | Design tokens and components | A copy of the tokens is used in the older fictional preview. The new web app uses its own approved colors and typeface and is not yet built on GoreeCloud UI parts. Its copy menu is its own until the shared one is released |
| GoreeCloud Identity | Accounts, sign-in, recent verification, and the source for confirming grants after a restore | Required, not connected |
| GoreeShield | Consent and privacy rules | Required, not connected |
| Wardveil | Security signals without private content | Not connected |
| Open Sync | Optional synchronization; Family builds no second sync system | Not connected |
| GoreeCloud Mesh | Narrow, authorized access for other apps | Not connected |
| Notify | Reminders without private content | Not connected |
| GoreeCloud AI or OpenRouter | Optional: turning one written sentence into an event | Not connected. The settings page is there, off, and takes no key |
| Calendar and DAV | Optional, authorized calendar view | Not connected |
| PostgreSQL 18 | Storage | Contract and parenting adapter tested in throwaway containers; the driver is admitted for development only |

Family decides who may see a child's records. No integration may widen that. Secrets, addresses and real records never belong in this repository.

Internal document revision: rev.5. External document version: 1.0.0. Last edited: 2027-01-02T13:02:41+00:00.
