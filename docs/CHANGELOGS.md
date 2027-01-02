# Changelog

Nothing has been released or deployed. All entries describe synthetic, experimental source.

## 2027-01-02 — A way to put the demo online

**Added**

- A workflow that puts the demo on `goreecloud.github.io/family`. It is started by hand, only from `main`, and runs every check first.
- Both builds of the web app now contain the licenses of their outside parts, and the demo is refused without them.

## 2027-01-02 — Waiting, copying, and a public demo that is not published

**Added**

- Waiting in the look of Family: dark houses and a small light that looks who is home, in Today and in the calendar. When nobody answers, a page that says what was checked and asks again by itself.
- A menu of Family’s own for selected words, by touch, mouse and keyboard: copy, copy the whole line, select all, and cut and paste where words can be changed.
- A public demo as a build of its own, with the made-up family only. It sends and stores nothing. It is built and tested, not published.

**Changed**

- What an event is called is now written right in the sentence, as in the approved drawing.
- On very narrow phones the sun and clouds make room for the words.

**Checks**

- Unit tests of the web app grew from 23 to 32. The browser checks use both builds, at every size, in light and dark and with very large text.

**Honest limits:** nothing is really loaded yet, so the waiting is shown with special addresses only. Not tested on a real phone, with a screen reader, or in Safari or Firefox.

## 2027-01-02 — One open request for each parent

**Changed behavior**

- Both parents may have a request open at the same time, one each. Before, the first one blocked the other parent.
- A yes ends the other request if both are for some of the same days, and its sender can see why. A request for other days stays open and moves to the new plan. See [the rules](PARENTING-SCHEDULE.md#two-open-requests).
- `ParentingView`, the calendar answer and `parenting_view` in the database list the newest request of each parent in place of one latest request. Receipts say who had asked, and have the new outcome `superseded`.

**Checks**

- The Rust core grew from 221 to 231 tests and the database suite from 420 to 448 checks. One more live test covers the whole way through the adapter.

## 2027-01-02 — GoreeCloud Labs, and what happens to the other request

**Added**

- GoreeCloud Labs in Settings, from the approved drawings, in light and dark for phone, tablet and computer. There is nothing to try yet. Every idea will start off, has its own switch, and says what may go wrong and what it sends. One button turns all of them off. Something new shows a dot, never an alert.

**Changed**

- A yes ends your own open request when both are for some of the same nights. You are told at once, and it stays in the list as ended. A request for other nights stays open.

**Checks**

- Unit tests of the web app grew from 21 to 23. The browser checks cover both, at every size, in light and dark and with very large text.

**Honest limits:** what you turn on is not saved yet, because the app saves nothing. “Tell us” leads to Support, whose report form is still missing.

## 2027-01-02 — Witness store and heartbeat

**Security**

- Family now notices when its database was set back to an older disk state, also after a restart. Before this change, the memory needed for that existed only while a program was running. A found rollback closes everything until an operator starts a new epoch.
- A heartbeat with a login of its own compares database and store for all households, records included.
- An answer is released only after the store remembers it on disk.

**Added**

- `WitnessStore`, `WitnessedParenting`, `ClockConnection` and `Pacemaker` in the [PostgreSQL adapter](../adapters/postgres/README.md), and `family.heartbeat` in the database contract. No new third-party package.

**Changed**

- The adapter needs Rust 1.89 instead of 1.88, for the file lock. The core still supports 1.85.

**Checks**

- Five exercises on a second throwaway server: its disk set back with and without a heartbeat in between, a dump restored, a clock that is behind, and an outage followed by a rollback. Thirteen unit tests of the store. The database suite grew from 397 to 420 checks.

**Honest limits:** no service runs the heartbeat yet. For records, a step back that is shorter than the heartbeat interval stays unnoticed. The store helps only if it is not on the same disk or in the same backup as the database.

## 2026-12-27 — The missing screens of the web app

**Added**

- First steps for a new family, four tips, adding an event, asking for nights, all requests, the emergency card, Health, School, Sizes, Papers, Settings with Profile, Privacy, AI and Support, a day without plans, and a lost connection. Made-up data only.
- Two moving pictures: the walk to the other home after a yes, and the evening that comes. Each plays once, and is still for whoever wants less motion.
- Wider layouts of the child and To do for computers.

**Changed**

- Signing in now starts the first steps. A yes now shows what was agreed before the calendar opens.
- One agreed night in November is part of the made-up plan, so that the record of it and the calendar say the same.

**Checks**

- Unit tests grew to 17 for the day rules, and there are more than 5,000 checks of the finished build in Chrome. A new check finds words that very large text would split.

**Honest limits:** the emergency buttons call nobody, AI is off and takes no key, and a browser cannot block screenshots. The page says so in each place. The list of what is still missing is in the [web app](../web/app/README.md).

## 2026-12-26 — The first real screens

**Added**

- An installable [web app](../web/app/README.md) with the approved Two homes screens: sign in, Today, Calendar, a request, a lost answer, the child and To do, for phone, tablet and computer, in light and dark. Made-up data only.
- An answer really changes the plan, once. A lost answer is looked up and never sent again.
- It opens without a connection, updates as a whole, and a faulty version can be taken back.

**Checks**

- 14 tests of the day rules and the offline part, and more than 1,500 checks of the finished build in Chrome. They also run in hosted checks.

**Not included:** sign-in, a service, real data, and every screen that is not drawn and approved yet. The older fictional preview stays until its parts are drawn again.

## 2026-12-26 — First live database connection

**Added**

- A [PostgreSQL adapter](../adapters/postgres/README.md) for parenting plans, for development only. It connects through a local socket, accepts only a login that proved itself with SCRAM-SHA-256 and has no special rights, gives every request a deadline and never repeats a change.

**Checks**

- Nine tests against a live throwaway PostgreSQL 18.7: two parents agreeing, 366 days, refused logins, withdrawn access, a restored database, a blocked change, eight rounds of accepting and withdrawing at once, a lost answer and a lost request. They also run in hosted checks.

**Unchanged:** the core has no third-party packages and still supports Rust 1.85. Nothing is approved for real family data.

## 2026-12-26 — Official icon

Family has its own approved icon. The fictional web preview shows it in place of the letter F, in the browser tab and for home screens. A missing space in the heading on phones is fixed.

## 2026-12-26 — Authority epochs and durable clock

**Security**

- A restored, copied or promoted database refuses every read and change until a trusted operator starts a new authority epoch. Before this change, restoring a backup brought back access that had been revoked after the backup.
- Starting an epoch withdraws pending schedule requests, Sharing Passes, designated administrators and recent verification. Grants count only after they are confirmed in the current epoch.
- A clock that moves back can no longer revive expired access or a late approval.
- The Rust storage boundary recognizes answers from a reverted database through a witness kept outside it.

**Changed behavior**

- An accepted Sharing Pass no longer survives a restore. The old check expected it to stay active; it now expects the pass to be revoked, and the withdrawal checks that followed use a new pass.
- `ValidatedParenting::new` needs an `AuthorityWitness`. The port passes the witnessed stamp with every change.

**Checks**

- The PostgreSQL suite grew from 297 to 397 checks and now also runs in hosted checks, on the pinned PostgreSQL 18.7 image. Until now, hosted checks did not run SQL.
- Rust tests grew from 212 to 221.

**Documentation**

- Added the required repository documents that were missing, and [authority epochs](AUTHORITY-EPOCHS.md).

## 2026-12-14 — Parenting plans

Civil-day schedules, revision-bound change requests, participant authorization, a persistent database contract with receipts, and validated storage answers. See [parenting schedule](PARENTING-SCHEDULE.md).

## 2026-12-08 — Foundation

Synthetic policy, records, collaboration, Sharing Passes, database contract and fictional web preview. See [implemented features](IMPLEMENTED%20FEATURES.md).

Internal document revision: rev.8. External document version: 1.0.0. Last edited: 2027-01-02T08:28:29+00:00.
