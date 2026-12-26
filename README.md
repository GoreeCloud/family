<img src="web/preview/icons/app-icon.svg" alt="GoreeCloud Family icon" width="96" height="96">

# GoreeCloud Family

**Every important moment, privately connected.**

A planned open-source, local-first, self-hosted family organizer and personal records platform. Family profiles, calendars, tasks, reminders, notes, personal health and injury histories, identity and document vaults, and life timelines. The intended clients are an installable web application and native Android.

Status: experimental synthetic Rust authorization and record repository foundation (0.1.0-dev). No production authentication, storage, service, UI, deployment, or security certification. Do not use this repository to store actual personal or medical records.

- [Roadmap](docs/ROADMAP.md)
- [Implemented features](docs/IMPLEMENTED%20FEATURES.md) and [milestone history](docs/FEATURES.md)
- [Planned features](docs/PLANNED%20FEATURES.md)
- [Changelog](docs/CHANGELOGS.md)
- [Objectives](docs/OBJECTIVES.md) and [competitive objectives](docs/COMPETITIVE-OBJECTIVES.md)
- [Integrations](docs/INTEGRATIONS.md)
- [Authority epochs and recovery](docs/AUTHORITY-EPOCHS.md)
- [Security foundation](docs/SECURITY-FOUNDATION.md)
- [Development checks](docs/DEVELOPMENT.md)
- [PostgreSQL synthetic contract](storage/postgres/README.md)
- [PostgreSQL adapter, development only](adapters/postgres/README.md)
- [Typed API contract](docs/API-CONTRACT.md)
- [Web app with made-up data](web/app/README.md)
- [Older fictional dashboard preview](web/preview/README.md)

Original Family software and covered project documentation are licensed under GNU Affero General Public License version 3 or, at your option, any later version (AGPL-3.0-or-later). See [LICENSE](LICENSE). Third-party components retain applicable licenses; personal data and trademarks are not licensed by implication.

## Private family collaboration
Family will support separately authenticated household collaborators, explicitly scoped shared editing, conflict review, shared tasks, comments and consent-controlled synchronization. See [collaboration design and synthetic milestone](docs/COLLABORATION.md). No deployed multi-user service yet.
