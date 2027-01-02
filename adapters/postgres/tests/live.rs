// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs against the throwaway server that `test.sh` starts. Fictional data only.
use goreecloud_family_core::parenting_plan::{PlanRevision, PlanScope, ProposalRef, Resolution};
use goreecloud_family_core::parenting_schedule::{CareSlot, CivilDay, ScheduleException};
use goreecloud_family_core::parenting_storage::{
    AuthorityStamp, AuthorityWitness, Calendar, CalendarQuery, ParentingPort, RequestState,
    StorageError, ValidatedParenting,
};
use goreecloud_family_postgres::{ConnectError, Credential, LocalEndpoint, ParentingConnection};
use postgres::{Client, Config, NoTls};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

const HOUSEHOLD: u128 = 1;
const A: &str = "family_fixture_owner_a";
const B: &str = "family_fixture_child_a";
const STRANGER: &str = "family_fixture_owner_b";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is missing: run test.sh"))
}
fn sockets() -> PathBuf {
    env("FAMILY_PG_SOCKETS").into()
}
fn endpoint() -> LocalEndpoint {
    LocalEndpoint::new(&sockets(), 5432, "family_fixture").unwrap()
}
fn credential(login: &str) -> Credential {
    Credential::new(login, &env("FAMILY_PG_PASSWORD")).unwrap()
}
fn soon(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds)
}
fn connect(login: &str) -> ParentingConnection {
    ParentingConnection::open(&endpoint(), &credential(login), soon(10)).unwrap()
}
fn admin() -> Client {
    Config::new()
        .host_path(sockets())
        .user("postgres")
        .password(env("FAMILY_PG_ADMIN_PASSWORD"))
        .dbname("family_fixture")
        .connect(NoTls)
        .unwrap()
}

struct Plan {
    scope: PlanScope,
    today: CivilDay,
}
impl Plan {
    /// A new fictional child with an agreed week-about plan for both parents.
    fn enroll(admin: &mut Client) -> Self {
        let mut t = admin.transaction().unwrap();
        let row = t
            .query_one(
                "SELECT gen_random_uuid()::text,gen_random_uuid()::text,(clock_timestamp() AT TIME ZONE 'UTC')::date::text",
                &[],
            )
            .unwrap();
        let (child, plan, today): (String, String, String) = (row.get(0), row.get(1), row.get(2));
        t.batch_execute(&format!(
            "INSERT INTO family.sharing_accounts(login) VALUES('{A}'),('{B}'),('{STRANGER}') ON CONFLICT DO NOTHING;
             INSERT INTO family.sharing_step_up VALUES('{h}','{A}',clock_timestamp()),('{h}','{B}',clock_timestamp())
              ON CONFLICT(household_id,login) DO UPDATE SET verified_at=excluded.verified_at;
             INSERT INTO family.profiles VALUES('{h}','{child}');
             INSERT INTO family.grants(household_id,login,scope_id,class,action,starts_at,expires_at)
              SELECT '{h}',l,'{child}','schedule',x,'2000-01-01 UTC','2100-01-01 UTC' FROM unnest(ARRAY['{A}','{B}']) l,unnest(ARRAY['read','write']) x;
             INSERT INTO family.parenting_plans(household_id,id,child,parent_a,parent_b,anchor,pattern)
              VALUES('{h}','{plan}','{child}','{A}','{B}','{today}','AAAAAAABBBBBBB');",
            h = id(HOUSEHOLD),
        ))
        .unwrap();
        t.commit().unwrap();
        let hex = |s: String| u128::from_str_radix(&s.replace('-', ""), 16).unwrap();
        let mut p = today.split('-').map(|x| x.parse::<u16>().unwrap());
        let (y, m, d) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
        Self {
            scope: PlanScope {
                household: HOUSEHOLD,
                child: hex(child),
                plan: hex(plan),
            },
            today: CivilDay::from_ymd(y, m as u8, d as u8).unwrap(),
        }
    }
    fn day(&self, n: i32) -> CivilDay {
        self.today.checked_add_days(n).unwrap()
    }
    fn query(&self, first: i32, last: i32) -> CalendarQuery {
        CalendarQuery {
            scope: self.scope,
            first: self.day(first),
            last: self.day(last),
        }
    }
    fn base(&self, revision: u64) -> PlanRevision {
        PlanRevision {
            scope: self.scope,
            revision,
        }
    }
    fn change(&self) -> ScheduleException {
        ScheduleException {
            first: self.day(2),
            last: self.day(3),
            slot: CareSlot::B,
        }
    }
    fn witness(&self) -> AuthorityWitness {
        AuthorityWitness::first_contact(self.scope)
    }
}
fn id(v: u128) -> String {
    let h = format!("{v:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
fn view(
    c: &mut ParentingConnection,
    w: &mut AuthorityWitness,
    p: &Plan,
) -> Result<Calendar, StorageError> {
    ValidatedParenting::new(c, w).calendar(p.query(0, 13))
}
fn slots(c: &Calendar) -> String {
    c.days
        .iter()
        .map(|d| if d.slot == CareSlot::A { 'A' } else { 'B' })
        .collect()
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn two_parents_agree_on_a_change() {
    let p = Plan::enroll(&mut admin());
    let (mut a, mut b) = (connect(A), connect(B));
    let (mut wa, mut wb) = (p.witness(), p.witness());
    let before = view(&mut a, &mut wa, &p).unwrap();
    assert_eq!(slots(&before), "AAAAAAABBBBBBB");
    assert_eq!(before.revision.revision, 1);
    assert!(before.requests.is_empty());
    let asked = ValidatedParenting::new(&mut a, &mut wa)
        .propose(p.base(1), p.change())
        .unwrap();
    let pending = view(&mut b, &mut wb, &p).unwrap();
    let latest = &pending.requests[0];
    assert_eq!(slots(&pending), "AAAAAAABBBBBBB");
    assert_eq!(
        (latest.reference, latest.state),
        (asked, RequestState::Pending)
    );
    assert_eq!(
        (latest.exception, latest.proposer),
        (p.change(), CareSlot::A)
    );
    // The parent who asked cannot also agree.
    assert_eq!(
        ValidatedParenting::new(&mut a, &mut wa).resolve(asked, Resolution::Accept),
        Err(StorageError::Unavailable)
    );
    let agreed = ValidatedParenting::new(&mut b, &mut wb)
        .resolve(asked, Resolution::Accept)
        .unwrap();
    assert_eq!(agreed, p.base(2));
    let after = view(&mut a, &mut wa, &p).unwrap();
    assert_eq!(
        (slots(&after).as_str(), after.revision),
        ("AABBAAABBBBBBB", agreed)
    );
    let receipt = ValidatedParenting::new(&mut a, &mut wa)
        .receipt(asked)
        .unwrap();
    assert_eq!(
        (receipt.state, receipt.agreed),
        (RequestState::Accepted, agreed)
    );
    assert_eq!(
        (receipt.proposer, receipt.resolver),
        (CareSlot::A, Some(CareSlot::B))
    );
    assert_eq!(wa.highest(), Some(after.stamp));
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn each_parent_has_one_open_request() {
    let p = Plan::enroll(&mut admin());
    let (mut a, mut b) = (connect(A), connect(B));
    let (mut wa, mut wb) = (p.witness(), p.witness());
    view(&mut a, &mut wa, &p).unwrap();
    view(&mut b, &mut wb, &p).unwrap();
    let run = |first, last| ScheduleException {
        first: p.day(first),
        last: p.day(last),
        slot: CareSlot::B,
    };
    let mine = ValidatedParenting::new(&mut a, &mut wa)
        .propose(p.base(1), run(2, 3))
        .unwrap();
    assert_eq!(
        ValidatedParenting::new(&mut a, &mut wa).propose(p.base(1), run(5, 5)),
        Err(StorageError::Unavailable)
    );
    let theirs = ValidatedParenting::new(&mut b, &mut wb)
        .propose(p.base(1), run(5, 6))
        .unwrap();
    let open = view(&mut a, &mut wa, &p).unwrap();
    let state = |c: &Calendar| {
        c.requests
            .iter()
            .map(|r| (r.proposer, r.state, r.reference.base.revision))
            .collect::<Vec<_>>()
    };
    let pending = RequestState::Pending;
    assert_eq!(
        state(&open),
        [(CareSlot::B, pending, 1), (CareSlot::A, pending, 1)]
    );
    // A yes for other days: the second request stays open, for the new plan.
    let second = ValidatedParenting::new(&mut b, &mut wb)
        .resolve(mine, Resolution::Accept)
        .unwrap();
    let moved = view(&mut a, &mut wa, &p).unwrap();
    assert_eq!(
        state(&moved),
        [
            (CareSlot::B, pending, 2),
            (CareSlot::A, RequestState::Accepted, 1)
        ]
    );
    // The answer that parent A prepared before seeing the new plan is refused.
    assert_eq!(
        ValidatedParenting::new(&mut a, &mut wa).resolve(theirs, Resolution::Accept),
        Err(StorageError::Unavailable)
    );
    // Now A asks for a day that B asks for too, and then agrees to B's request.
    let same = ValidatedParenting::new(&mut a, &mut wa)
        .propose(second, run(6, 8))
        .unwrap();
    let third = ValidatedParenting::new(&mut a, &mut wa)
        .resolve(moved.requests[0].reference, Resolution::Accept)
        .unwrap();
    assert_eq!(third, p.base(3));
    let after = view(&mut b, &mut wb, &p).unwrap();
    assert_eq!(slots(&after), "AABBABBBBBBBBB");
    assert_eq!(
        state(&after),
        [
            (CareSlot::A, RequestState::Superseded, 2),
            (CareSlot::B, RequestState::Accepted, 2)
        ]
    );
    let mut v = ValidatedParenting::new(&mut a, &mut wa);
    let ended = v.receipt(same).unwrap();
    assert_eq!(
        (ended.state, ended.resolver, ended.agreed),
        (RequestState::Superseded, None, second)
    );
    // The reference from before it moved still finds the same request.
    let found = v.receipt(theirs).unwrap();
    assert_eq!(
        (found.state, found.reference.base, found.agreed),
        (RequestState::Accepted, second, third)
    );
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_whole_leap_length_year_fits() {
    let p = Plan::enroll(&mut admin());
    let (mut a, mut w) = (connect(A), p.witness());
    let mut v = ValidatedParenting::new(&mut a, &mut w);
    assert_eq!(v.calendar(p.query(0, 365)).unwrap().days.len(), 366);
    assert_eq!(
        v.calendar(p.query(0, 366)),
        Err(StorageError::InvalidRequest)
    );
    assert_eq!(v.calendar(p.query(-1, 5)), Err(StorageError::Unavailable));
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn only_a_proven_ordinary_login_gets_in() {
    let open = |e: &LocalEndpoint, c: &Credential| ParentingConnection::open(e, c, soon(10)).err();
    let wrong = Credential::new(A, "synthetic-wrong-password").unwrap();
    assert_eq!(open(&endpoint(), &wrong), Some(ConnectError::Refused));
    let nobody = Credential::new("family_nobody", &env("FAMILY_PG_PASSWORD")).unwrap();
    assert_eq!(open(&endpoint(), &nobody), Some(ConnectError::Refused));
    let owner = Credential::new("postgres", &env("FAMILY_PG_ADMIN_PASSWORD")).unwrap();
    assert_eq!(open(&endpoint(), &owner), Some(ConnectError::TooPrivileged));
    // This database is set up carelessly: it lets every local login in unchecked.
    let careless = LocalEndpoint::new(&sockets(), 5432, "family_trusting").unwrap();
    assert_eq!(
        open(&careless, &credential(A)),
        Some(ConnectError::NotAuthenticated)
    );
    assert_eq!(
        open(&careless, &wrong),
        Some(ConnectError::NotAuthenticated)
    );
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn strangers_and_withdrawn_parents_learn_nothing() {
    let mut admin = admin();
    let p = Plan::enroll(&mut admin);
    let mut stranger = connect(STRANGER);
    assert_eq!(
        view(&mut stranger, &mut p.witness(), &p),
        Err(StorageError::Unavailable)
    );
    let (mut a, mut b) = (connect(A), connect(B));
    let (mut wa, mut wb) = (p.witness(), p.witness());
    view(&mut a, &mut wa, &p).unwrap();
    view(&mut b, &mut wb, &p).unwrap();
    let asked = ValidatedParenting::new(&mut a, &mut wa)
        .propose(p.base(1), p.change())
        .unwrap();
    let withdraw = |admin: &mut Client, who: &str| {
        admin
            .execute(
                "UPDATE family.grants SET revoked=true WHERE login=$1::text::name AND scope_id=$2::text::uuid",
                &[&who, &id(p.scope.child)],
            )
            .unwrap()
    };
    assert_eq!(withdraw(&mut admin, A), 2);
    // The connection that was open before the withdrawal is refused too.
    assert_eq!(view(&mut a, &mut wa, &p), Err(StorageError::Unavailable));
    assert_eq!(
        ValidatedParenting::new(&mut b, &mut wb).resolve(asked, Resolution::Accept),
        Err(StorageError::Unavailable)
    );
    let left = view(&mut b, &mut wb, &p).unwrap();
    assert_eq!(left.requests[0].state, RequestState::Cancelled);
    assert_eq!(left.revision, p.base(1));
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn an_older_database_state_is_recognized() {
    let mut admin = admin();
    let p = Plan::enroll(&mut admin);
    let (mut a, mut w) = (connect(A), p.witness());
    let now = view(&mut a, &mut w, &p).unwrap().stamp;
    let ahead = AuthorityStamp::new(now.epoch(), now.version() + 1).unwrap();
    let mut remembered = AuthorityWitness::resume(p.scope, ahead);
    let mut v = ValidatedParenting::new(&mut a, &mut remembered);
    assert_eq!(
        v.calendar(p.query(0, 1)),
        Err(StorageError::AuthorityRolledBack)
    );
    assert_eq!(
        v.propose(p.base(1), p.change()),
        Err(StorageError::Unavailable)
    );
    // A new epoch closes everything until the grants are confirmed again.
    admin
        .execute(
            "SELECT family.begin_epoch(family.current_epoch(),clock_timestamp())",
            &[],
        )
        .unwrap();
    assert_eq!(view(&mut a, &mut w, &p), Err(StorageError::Unavailable));
    admin
        .execute(
            "SELECT family.confirm_grants($1::text::uuid,$2::text::name)",
            &[&id(HOUSEHOLD), &A],
        )
        .unwrap();
    let fresh = view(&mut a, &mut w, &p).unwrap().stamp;
    assert_eq!(fresh.epoch(), now.epoch() + 1);
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_blocked_change_ends_in_time_and_changes_nothing() {
    let mut admin = admin();
    let p = Plan::enroll(&mut admin);
    let mut w = p.witness();
    view(&mut connect(A), &mut w, &p).unwrap();
    let mut lock = admin.transaction().unwrap();
    lock.execute(
        "SELECT 1 FROM family.households WHERE id=$1::text::uuid FOR UPDATE",
        &[&id(HOUSEHOLD)],
    )
    .unwrap();
    let start = Instant::now();
    let mut a = ParentingConnection::open(&endpoint(), &credential(A), soon(2)).unwrap();
    let r = ValidatedParenting::new(&mut a, &mut w).propose(p.base(1), p.change());
    assert_eq!(r, Err(StorageError::UncertainWrite));
    assert!(start.elapsed() < Duration::from_secs(4));
    // After a failure this connection is finished, also for reading.
    assert_eq!(
        view(&mut a, &mut w, &p),
        Err(StorageError::BackendUnavailable)
    );
    lock.rollback().unwrap();
    let now = view(&mut connect(A), &mut w, &p).unwrap();
    assert!(now.requests.is_empty());
    assert_eq!(now.revision, p.base(1));
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn accept_and_withdraw_at_once_has_one_winner() {
    for _ in 0..8 {
        let p = Plan::enroll(&mut admin());
        let (mut a, mut b) = (connect(A), connect(B));
        let (mut wa, mut wb) = (p.witness(), p.witness());
        view(&mut a, &mut wa, &p).unwrap();
        let asked = ValidatedParenting::new(&mut a, &mut wa)
            .propose(p.base(1), p.change())
            .unwrap();
        view(&mut b, &mut wb, &p).unwrap();
        let (x, y) = thread::scope(|s| {
            let x = s.spawn(|| {
                ValidatedParenting::new(&mut a, &mut wa).resolve(asked, Resolution::Withdraw)
            });
            let y = s.spawn(|| {
                ValidatedParenting::new(&mut b, &mut wb).resolve(asked, Resolution::Accept)
            });
            (x.join().unwrap(), y.join().unwrap())
        });
        assert_eq!(usize::from(x.is_ok()) + usize::from(y.is_ok()), 1);
        let end = view(&mut connect(A), &mut p.witness(), &p).unwrap();
        assert_eq!(end.revision.revision, 1 + u64::from(y.is_ok()));
    }
}

/// What goes wrong on the way between Family and the database.
#[derive(Clone, Copy)]
enum Fault {
    LoseRequest,
    LoseCommitAnswer,
    FreezeAnswers,
}
/// A relay in front of the real socket that fails at one exact moment.
fn faulty(fault: Fault) -> (LocalEndpoint, PathBuf) {
    let dir =
        std::env::temp_dir().join(format!("fpg-relay-{}-{}", std::process::id(), fault as u8));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    let listener = UnixListener::bind(dir.join(".s.PGSQL.5432")).unwrap();
    let real = sockets().join(".s.PGSQL.5432");
    thread::spawn(move || {
        let (client, _) = listener.accept().unwrap();
        let server = UnixStream::connect(real).unwrap();
        let (c, s) = (client.try_clone().unwrap(), server.try_clone().unwrap());
        let trigger = matches!(fault, Fault::LoseRequest).then_some(&b"parenting_propose"[..]);
        let up = thread::spawn(move || relay(c, s, trigger, false));
        match fault {
            Fault::LoseRequest => relay(server, client, None, false),
            Fault::LoseCommitAnswer => relay(server, client, Some(b"COMMIT\0"), false),
            Fault::FreezeAnswers => relay(server, client, Some(b"COMMIT\0"), true),
        }
        let _ = up.join();
    });
    (
        LocalEndpoint::new(&dir, 5432, "family_fixture").unwrap(),
        dir,
    )
}
fn relay(mut from: UnixStream, mut to: UnixStream, fail_at: Option<&[u8]>, freeze: bool) {
    let mut buffer = [0; 65536];
    while let Ok(n @ 1..) = from.read(&mut buffer) {
        let data = &buffer[..n];
        if fail_at.is_some_and(|m| data.windows(m.len()).any(|w| w == m)) {
            if freeze {
                thread::sleep(Duration::from_secs(6));
            }
            break;
        }
        if to.write_all(data).is_err() {
            break;
        }
    }
    let _ = from.shutdown(std::net::Shutdown::Both);
    let _ = to.shutdown(std::net::Shutdown::Both);
}
/// The relay fails at the first commit, so only one change is sent through it.
fn propose_through(
    fault: Fault,
    p: &Plan,
    w: &mut AuthorityWitness,
) -> (Result<ProposalRef, StorageError>, Duration) {
    let (endpoint, dir) = faulty(fault);
    let mut c = ParentingConnection::open(&endpoint, &credential(A), soon(3)).unwrap();
    let start = Instant::now();
    let r = ValidatedParenting::new(&mut c, w).propose(p.base(1), p.change());
    let took = start.elapsed();
    assert!(
        c.calendar(p.query(0, 1)).is_err(),
        "a failed connection was reused"
    );
    std::fs::remove_dir_all(dir).unwrap();
    (r, took)
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_lost_answer_is_uncertain_and_can_be_looked_up() {
    for fault in [Fault::LoseCommitAnswer, Fault::FreezeAnswers] {
        let p = Plan::enroll(&mut admin());
        let mut w = p.witness();
        let known = view(&mut connect(A), &mut w, &p).unwrap().stamp;
        let (r, took) = propose_through(fault, &p, &mut w);
        assert_eq!(r, Err(StorageError::UncertainWrite));
        assert!(took < Duration::from_secs(4));
        assert_eq!(w.highest(), Some(known));
        // It did happen. Reading shows it; nothing was sent twice.
        let now = view(&mut connect(A), &mut w, &p).unwrap();
        let latest = &now.requests[0];
        assert_eq!(
            (latest.state, latest.reference.sequence),
            (RequestState::Pending, 1)
        );
        assert_eq!(
            (latest.exception, latest.proposer),
            (p.change(), CareSlot::A)
        );
        assert!(now.stamp > known);
    }
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_lost_request_is_uncertain_and_changed_nothing() {
    let p = Plan::enroll(&mut admin());
    let mut w = p.witness();
    let known = view(&mut connect(A), &mut w, &p).unwrap().stamp;
    let (r, _) = propose_through(Fault::LoseRequest, &p, &mut w);
    assert_eq!(r, Err(StorageError::UncertainWrite));
    let now = view(&mut connect(A), &mut w, &p).unwrap();
    assert!(now.requests.is_empty());
    assert_eq!(now.stamp, known);
}
