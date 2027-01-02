// SPDX-License-Identifier: AGPL-3.0-or-later
//! Backup and restore exercises on a second throwaway server that `test.sh`
//! copies, stops, sets back and restores on request. Fictional data only.
use goreecloud_family_core::parenting_plan::{PlanRevision, PlanScope};
use goreecloud_family_core::parenting_schedule::{CareSlot, CivilDay, ScheduleException};
use goreecloud_family_core::parenting_storage::{
    AuthorityWitness, Calendar, CalendarQuery, StorageError, ValidatedParenting,
};
use goreecloud_family_postgres::heartbeat::{Beat, BeatError, ClockConnection, Pacemaker};
use goreecloud_family_postgres::witness_store::{
    Floor, StoreError, WitnessStore, WitnessedError, WitnessedParenting,
};
use goreecloud_family_postgres::{Credential, LocalEndpoint, ParentingConnection};
use postgres::{Client, Config, NoTls};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const A: &str = "family_fixture_owner_a";
const B: &str = "family_fixture_child_a";
const CLOCK: &str = "family_fixture_clock";
const HOUSEHOLD: &str = "00000000-0000-0000-0000-000000000001";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is missing: run test.sh"))
}
/// Asks `test.sh` to do something to the second server and waits for it.
fn server(action: &str) {
    let folder = PathBuf::from(env("FAMILY_PG_CONTROL"));
    let (draft, request, answer) = (
        folder.join("draft"),
        folder.join("request"),
        folder.join("answer"),
    );
    fs::write(&draft, action).unwrap();
    fs::rename(draft, request).unwrap();
    let start = Instant::now();
    loop {
        if let Ok(said) = fs::read_to_string(&answer) {
            fs::remove_file(&answer).unwrap();
            assert_eq!(said.trim(), "ok", "{action}");
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "{action} took too long"
        );
        thread::sleep(Duration::from_millis(50));
    }
}
fn endpoint() -> LocalEndpoint {
    LocalEndpoint::new(
        &PathBuf::from(env("FAMILY_PG_SOCKETS")),
        5433,
        "family_fixture",
    )
    .unwrap()
}
fn credential(login: &str) -> Credential {
    Credential::new(login, &env("FAMILY_PG_PASSWORD")).unwrap()
}
fn soon() -> Instant {
    Instant::now() + Duration::from_secs(10)
}
fn connect(login: &str) -> ParentingConnection {
    ParentingConnection::open(&endpoint(), &credential(login), soon()).unwrap()
}
fn beat(store: &WitnessStore) -> Result<Beat, BeatError> {
    ClockConnection::open(&endpoint(), &credential(CLOCK), soon())
        .unwrap()
        .beat(store)
}
fn admin() -> Client {
    Config::new()
        .host_path(env("FAMILY_PG_SOCKETS"))
        .port(5433)
        .user("postgres")
        .password(env("FAMILY_PG_ADMIN_PASSWORD"))
        .dbname("family_fixture")
        .connect(NoTls)
        .unwrap()
}
fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fpg-witness-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir(&d).unwrap();
    fs::set_permissions(&d, fs::Permissions::from_mode(0o700)).unwrap();
    d
}
fn database_floor() -> Floor {
    let row = admin()
        .query_one("SELECT epoch FROM family.lineage", &[])
        .unwrap();
    Floor::new(row.get::<_, i64>(0) as u64, 0).unwrap()
}

struct Plan {
    scope: PlanScope,
    child: String,
    today: CivilDay,
}
/// A new fictional child with an agreed plan for both parents.
fn enroll() -> Plan {
    let mut admin = admin();
    let row = admin
        .query_one(
            "SELECT gen_random_uuid()::text,gen_random_uuid()::text,(clock_timestamp() AT TIME ZONE 'UTC')::date::text",
            &[],
        )
        .unwrap();
    let (child, plan, today): (String, String, String) = (row.get(0), row.get(1), row.get(2));
    admin
        .batch_execute(&format!(
            "BEGIN;
             INSERT INTO family.sharing_accounts(login) VALUES('{A}'),('{B}') ON CONFLICT DO NOTHING;
             INSERT INTO family.sharing_step_up VALUES('{HOUSEHOLD}','{A}',clock_timestamp()),('{HOUSEHOLD}','{B}',clock_timestamp())
              ON CONFLICT(household_id,login) DO UPDATE SET verified_at=excluded.verified_at;
             INSERT INTO family.profiles VALUES('{HOUSEHOLD}','{child}');
             INSERT INTO family.grants(household_id,login,scope_id,class,action,starts_at,expires_at)
              SELECT '{HOUSEHOLD}',l,'{child}','schedule',x,'2000-01-01 UTC','2100-01-01 UTC' FROM unnest(ARRAY['{A}','{B}']) l,unnest(ARRAY['read','write']) x;
             INSERT INTO family.parenting_plans(household_id,id,child,parent_a,parent_b,anchor,pattern)
              VALUES('{HOUSEHOLD}','{plan}','{child}','{A}','{B}','{today}','AAAAAAABBBBBBB');
             COMMIT;"
        ))
        .unwrap();
    let hex = |s: &str| u128::from_str_radix(&s.replace('-', ""), 16).unwrap();
    let mut p = today.split('-').map(|x| x.parse::<u16>().unwrap());
    let (y, m, d) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
    Plan {
        scope: PlanScope {
            household: 1,
            child: hex(&child),
            plan: hex(&plan),
        },
        child,
        today: CivilDay::from_ymd(y, m as u8, d as u8).unwrap(),
    }
}
impl Plan {
    fn query(&self) -> CalendarQuery {
        CalendarQuery {
            scope: self.scope,
            first: self.today,
            last: self.today.checked_add_days(13).unwrap(),
        }
    }
    fn view(&self, login: &str, store: &WitnessStore) -> Result<Calendar, WitnessedError> {
        WitnessedParenting::new(&mut connect(login), store).calendar(self.query())
    }
    /// What a service without a store would show.
    fn unguarded(&self, login: &str) -> Result<Calendar, StorageError> {
        let mut first = AuthorityWitness::first_contact(self.scope);
        ValidatedParenting::new(&mut connect(login), &mut first).calendar(self.query())
    }
    fn withdraw(&self, login: &str) {
        let n = admin()
            .execute(
                "UPDATE family.grants SET revoked=true WHERE login=$1::text::name AND scope_id=$2::text::uuid AND NOT revoked",
                &[&login, &self.child],
            )
            .unwrap();
        assert_eq!(n, 2);
    }
}
fn new_epoch(known: Floor) -> Floor {
    let row = admin()
        .query_one(
            "SELECT family.begin_epoch($1,timestamptz 'epoch'+$2*interval '1 microsecond')",
            &[&(known.epoch() as i64), &(known.micros() as f64)],
        )
        .unwrap();
    // The time of the epoch itself, so that the next beat cannot be behind it.
    let started: i64 = admin()
        .query_one(
            "SELECT (extract(epoch FROM started_at)*1000000)::bigint FROM family.lineage",
            &[],
        )
        .unwrap()
        .get(0);
    Floor::new(row.get::<_, i64>(0) as u64, started as u64).unwrap()
}
fn confirm(login: &str) {
    admin()
        .execute(
            "SELECT family.confirm_grants($1::text::uuid,$2::text::name)",
            &[&HOUSEHOLD, &login],
        )
        .unwrap();
}
const GONE: Result<Calendar, WitnessedError> =
    Err(WitnessedError::Storage(StorageError::Unavailable));
fn refused(e: StoreError) -> Result<Calendar, WitnessedError> {
    Err(WitnessedError::Store(e))
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_disk_set_back_does_not_give_withdrawn_access_back() {
    server("start");
    let p = enroll();
    let home = folder("revert");
    let store = WitnessStore::create(&home, database_floor()).unwrap();
    store.enroll(p.scope).unwrap();
    assert_eq!(p.view(A, &store), refused(StoreError::NotConfirmed));
    assert_eq!(beat(&store), Ok(Beat::Sound));
    assert!(p.view(A, &store).is_ok());
    server("keep");
    // Access ends after the backup. Nobody reads this plan any more, so only
    // the heartbeat can know that something happened.
    p.withdraw(A);
    assert_eq!(p.view(A, &store), GONE);
    assert_eq!(beat(&store), Ok(Beat::Sound));
    let known = store.floor().unwrap();
    server("revert");
    // This is the danger: the database gives the access back and sees nothing.
    assert!(p.unguarded(A).is_ok());
    assert_eq!(beat(&store), Ok(Beat::RolledBack));
    assert_eq!(p.view(A, &store), refused(StoreError::Closed));
    assert_eq!(p.view(B, &store), refused(StoreError::Closed));
    assert_eq!(beat(&store), Err(BeatError::Store(StoreError::Closed)));
    // A restart of the service does not help the older database either.
    drop(store);
    let store = WitnessStore::open(&home).unwrap();
    assert_eq!(store.is_closed(), Ok(true));
    assert_eq!(store.floor(), Ok(known));
    // The operator follows the written procedure.
    let started = new_epoch(known);
    assert_eq!(started.epoch(), known.epoch() + 1);
    p.withdraw(A);
    confirm(A);
    confirm(B);
    assert_eq!(store.reopen(known), Err(StoreError::InvalidRequest));
    store.reopen(started).unwrap();
    assert_eq!(p.view(B, &store), refused(StoreError::NotConfirmed));
    assert_eq!(beat(&store), Ok(Beat::Sound));
    assert_eq!(p.view(A, &store), GONE);
    assert_eq!(p.view(B, &store).unwrap().stamp.epoch(), started.epoch());
    drop(store);
    fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_plan_notices_a_step_back_between_two_beats() {
    server("start");
    let p = enroll();
    let home = folder("between");
    let store = WitnessStore::create(&home, database_floor()).unwrap();
    store.enroll(p.scope).unwrap();
    assert_eq!(beat(&store), Ok(Beat::Sound));
    server("keep");
    // No beat after this change. The answer to the parent is what is remembered.
    let change = ScheduleException {
        first: p.today.checked_add_days(2).unwrap(),
        last: p.today.checked_add_days(3).unwrap(),
        slot: CareSlot::B,
    };
    let base = PlanRevision {
        scope: p.scope,
        revision: 1,
    };
    WitnessedParenting::new(&mut connect(A), &store)
        .propose(base, change)
        .unwrap();
    server("revert");
    // The last beat is in the older database as well, so the clock is content.
    assert_eq!(beat(&store), Ok(Beat::Sound));
    assert!(p.unguarded(B).unwrap().requests.is_empty());
    assert_eq!(
        p.view(B, &store),
        Err(WitnessedError::Storage(StorageError::AuthorityRolledBack))
    );
    assert_eq!(p.view(A, &store), refused(StoreError::Closed));
    drop(store);
    assert_eq!(WitnessStore::open(&home).unwrap().is_closed(), Ok(true));
    fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_restored_dump_stays_locked_and_withdrawn() {
    server("start");
    let p = enroll();
    let home = folder("dump");
    let store = WitnessStore::create(&home, database_floor()).unwrap();
    store.enroll(p.scope).unwrap();
    assert_eq!(beat(&store), Ok(Beat::Sound));
    server("dump");
    p.withdraw(A);
    assert_eq!(beat(&store), Ok(Beat::Sound));
    let known = store.floor().unwrap();
    server("restore");
    assert_eq!(beat(&store), Ok(Beat::NewLineage));
    assert_eq!(p.view(A, &store), GONE);
    assert_eq!(p.view(B, &store), GONE);
    assert_eq!(store.floor(), Ok(known));
    let started = new_epoch(known);
    assert_eq!(p.view(A, &store), GONE);
    p.withdraw(A);
    confirm(A);
    confirm(B);
    // No rollback was found, so the store only has to hear the next beat.
    assert_eq!(beat(&store), Ok(Beat::Sound));
    assert_eq!(store.floor().unwrap().epoch(), started.epoch());
    assert_eq!(p.view(A, &store), GONE);
    assert!(p.view(B, &store).is_ok());
    drop(store);
    fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn a_clock_that_is_behind_is_reported_and_not_taken_for_a_rollback() {
    server("start");
    let home = folder("clock");
    let store = WitnessStore::create(&home, database_floor()).unwrap();
    assert_eq!(beat(&store), Ok(Beat::Sound));
    let known = store.floor().unwrap();
    admin()
        .execute(
            "UPDATE family.lineage SET beat_at=clock_timestamp()+interval '3 seconds'",
            &[],
        )
        .unwrap();
    assert_eq!(beat(&store), Ok(Beat::ClockBehind));
    assert_eq!((store.is_closed(), store.floor()), (Ok(false), Ok(known)));
    thread::sleep(Duration::from_secs(4));
    assert_eq!(beat(&store), Ok(Beat::Sound));
    // Any other login is refused, and that is an outage, not a rollback.
    let parent = ClockConnection::open(&endpoint(), &credential(A), soon())
        .unwrap()
        .beat(&store);
    assert_eq!(parent, Err(BeatError::NoAnswer));
    assert_eq!(store.is_closed(), Ok(false));
    drop(store);
    fs::remove_dir_all(home).unwrap();
}

#[test]
#[ignore = "needs the live fixture: run test.sh"]
fn the_pacemaker_survives_an_outage_and_finds_a_rollback() {
    server("start");
    let home = folder("pace");
    let store = Arc::new(WitnessStore::create(&home, database_floor()).unwrap());
    let every = Duration::from_secs(1);
    let pacemaker =
        Pacemaker::start(endpoint(), credential(CLOCK), Arc::clone(&store), every).unwrap();
    let wait = |wanted: &dyn Fn(Result<Beat, BeatError>) -> bool| {
        let start = Instant::now();
        while !pacemaker.pulse().is_some_and(|p| wanted(p.latest)) {
            assert!(start.elapsed() < Duration::from_secs(20), "no such beat");
            thread::sleep(Duration::from_millis(50));
        }
    };
    wait(&|r| r == Ok(Beat::Sound));
    server("keep");
    let kept = store.floor().unwrap();
    server("stop");
    wait(&|r| matches!(r, Err(BeatError::Connect(_))));
    assert_eq!(store.is_closed(), Ok(false));
    assert!(pacemaker.pulse().unwrap().last_sound.is_some());
    server("continue");
    wait(&|r| r == Ok(Beat::Sound));
    let start = Instant::now();
    while store.floor().unwrap().micros() <= kept.micros() {
        assert!(start.elapsed() < Duration::from_secs(20), "no new beat");
        thread::sleep(Duration::from_millis(50));
    }
    server("revert");
    wait(&|r| matches!(r, Err(BeatError::Store(StoreError::Closed))));
    assert_eq!(store.is_closed(), Ok(true));
    drop(pacemaker);
    // The thread has ended and let go of the store.
    drop(Arc::into_inner(store).unwrap());
    assert!(WitnessStore::open(&home).is_ok());
    fs::remove_dir_all(home).unwrap();
}
