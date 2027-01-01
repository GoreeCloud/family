# Planned features

None of this is implemented. Order and gates are in the [roadmap](ROADMAP.md).

| Next | Depends on | Accepted when |
| --- | --- | --- |
| Live database connection for records and Sharing Passes (parenting plans work in development) | [Driver admission](DRIVER-ADMISSION.md) | All storage operations pass against PostgreSQL 18.7 with bound parameters, size limits, deadlines and authenticated local connections |
| Durable witness store and clock heartbeat | Live driver, a trusted scheduler | A real backup and restore exercise shows that withdrawn access stays withdrawn |
| Witness for records, not only parenting plans | Durable witness store | An in-place rollback is recognized for every read and change |
| Real accounts and consent | GoreeCloud Identity, GoreeShield | Two people sign in separately, and withdrawal takes effect on the next request |
| One child shared by two separate households | Accounts and consent | Neither household can see the other's private records or counts |
| Service interface | All of the above | Every operation has allowed and refused end-to-end tests |
| Web app with real sign-in and data, then Android | Service interface, and approved drawings of what is still missing: adding a to do or a person, notifications, look, about, bug report, several children, GoreeCloud Labs | Works offline without keeping private data that the design does not name; accessibility checked on real devices |

Later: timed handoffs with time zones, health and injury history, protected documents, expenses, education, import and export, optional AI. See [FEATURES.md](FEATURES.md#planned).

Internal document revision: rev.5. External document version: 1.0.0. Last edited: 2026-12-27T14:58:55+00:00.
