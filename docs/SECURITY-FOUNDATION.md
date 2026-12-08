# Security foundation — experimental
This dependency-free Rust model uses synthetic IDs and trusted input assumptions. It is not an authentication system or production enforcement point. A production adapter must load the actual membership, profile ownership, record links, data class and grants from authoritative storage; reject missing or stale membership; derive time from a trusted server clock and step-up from the session authority; use the same authorization check for list, search, item, attachment, relationship and export. Never deserialize client-supplied Session, Target or Grant as authoritative.

| Data class | Default |
|---|---|
| Profile, schedule, task, note | explicit household or child grant and action |
| Health, injury, document, emergency | explicit separate grant; no inherited access |
| Identity | explicit grant plus recent step-up |
| Export of any class | explicit export grant plus recent step-up |

Household scope is not a wildcard. Multi-child records require grants for every linked child. Empty, duplicate, oversized and mixed household/child scopes fail closed. Grant time is a half-open interval; revocation is evaluated on supplied current state. Step-up expires after 300 seconds (proposed policy; production threat review required). No grant administration, persistence, encryption, session verification, HTTP API, UI, sync, or production integration. No real child data.
Notification previews are constant strings, independent of record content. Delivery authorization, quiet hours and transport remain planned.
## Threats and gates
Cross-household IDOR, sibling disclosure, shared-event leakage, stale grants, forged step-up and export abuse: negative policy tests in this model; production transaction and end-to-end tests still required. Attachments, storage, logs, backup, key recovery, revocation races and compromised clients remain open. Do not deploy.
