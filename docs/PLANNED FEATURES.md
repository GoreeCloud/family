# Planned features

None of this is implemented. Order and gates are in the [roadmap](ROADMAP.md).

| Next | Depends on | Accepted when |
| --- | --- | --- |
| Live database connection for records and Sharing Passes (parenting plans work in development) | [Driver admission](DRIVER-ADMISSION.md) | All storage operations pass against PostgreSQL 18.7 with bound parameters, size limits, deadlines and authenticated local connections |
| Witness for records, not only parenting plans | Live database connection for records | An in-place rollback is recognized for every read and change, also between two heartbeats |
| Requests of both parents open at once, as in the approved screens | A decision on what happens to the other request after a yes | The Rust core, the database and the web app allow the same |
| Real accounts and consent | GoreeCloud Identity, GoreeShield | Two people sign in separately, and withdrawal takes effect on the next request |
| One child shared by two separate households | Accounts and consent | Neither household can see the other's private records or counts |
| Service interface | All of the above | Every operation has allowed and refused end-to-end tests |
| Web app with real sign-in and data, then Android | Service interface, and approved drawings of what is still missing: adding a to do or a person, notifications, look, about, bug report, several children, GoreeCloud Labs | Works offline without keeping private data that the design does not name; accessibility checked on real devices |

Later: timed handoffs with time zones, health and injury history, protected documents, expenses, education, import and export, optional AI. See [FEATURES.md](FEATURES.md#planned).

Internal document revision: rev.6. External document version: 1.0.0. Last edited: 2027-01-02T07:30:24+00:00.
