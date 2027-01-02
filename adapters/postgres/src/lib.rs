// SPDX-License-Identifier: AGPL-3.0-or-later
//! Development-only PostgreSQL adapter for the parenting storage boundary.
//!
//! One connection belongs to one authenticated database login and is used for
//! one short piece of work. It reaches the server through a local socket only,
//! never retries, and reports a change as done only after its commit. Not a
//! pool, not account management and not approved for real family data.
pub mod heartbeat;
pub mod witness_store;

use goreecloud_family_core::parenting_plan::{PlanRevision, PlanScope, ProposalRef, Resolution};
use goreecloud_family_core::parenting_schedule::{CareSlot, CivilDay, ScheduleException};
use goreecloud_family_core::parenting_storage::{
    AuthorityStamp, CalendarQuery, DecodedCalendar, DecodedDay, DecodedReceipt, DecodedRequest,
    ParentingPort,
};
use goreecloud_family_core::storage_bridge::PortFailure;
use postgres::config::SslMode;
use postgres::types::ToSql;
use postgres::{Client, Config, IsolationLevel, NoTls, Row};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

/// Longest time one connection may live, whatever deadline the caller asks for.
pub const MAX_LIFETIME: Duration = Duration::from_secs(30);
/// The server gives up slightly earlier than the caller, so that the usual
/// timeout is a clear server answer instead of an unknown outcome.
const SERVER_MARGIN: Duration = Duration::from_millis(150);
const MAX_DAYS: i64 = 366;

/// Why no connection was made. It never carries server text or credentials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectError {
    InvalidEndpoint,
    InvalidCredential,
    DeadlineExceeded,
    /// The server is absent, refused the login or could not prove itself.
    Refused,
    /// The server did not check the password, or reports another login.
    NotAuthenticated,
    /// The login has more power than a runtime login may have.
    TooPrivileged,
    UnsupportedServer,
}

/// A local PostgreSQL socket. There is no way to name a network host here.
#[derive(Clone, Debug)]
pub struct LocalEndpoint {
    directory: PathBuf,
    port: u16,
    database: String,
}
impl LocalEndpoint {
    pub fn new(directory: &Path, port: u16, database: &str) -> Result<Self, ConnectError> {
        if !directory.is_absolute() || !directory.is_dir() || port == 0 || !identifier(database) {
            return Err(ConnectError::InvalidEndpoint);
        }
        Ok(Self {
            directory: directory.to_path_buf(),
            port,
            database: database.to_owned(),
        })
    }
}

/// One database login with its password. Its debug output hides the password.
#[derive(Clone)]
pub struct Credential {
    login: String,
    password: String,
}
impl Credential {
    pub fn new(login: &str, password: &str) -> Result<Self, ConnectError> {
        // An empty password would let a careless server setup look normal.
        if !identifier(login) || !(16..=256).contains(&password.len()) {
            return Err(ConnectError::InvalidCredential);
        }
        Ok(Self {
            login: login.to_owned(),
            password: password.to_owned(),
        })
    }
}
impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credential")
            .field("login", &self.login)
            .field("password", &"hidden")
            .finish()
    }
}
fn identifier(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

type Work = Box<dyn FnOnce(&mut Client) + Send>;

/// The driver has no read timeout of its own. The connection therefore lives on
/// its own thread and the caller waits for answers only until the deadline. A
/// thread that is still stuck ends when the server closes the connection.
pub struct ParentingConnection {
    work: Option<SyncSender<Work>>,
    deadline: Instant,
}
impl ParentingConnection {
    pub fn open(
        endpoint: &LocalEndpoint,
        credential: &Credential,
        deadline: Instant,
    ) -> Result<Self, ConnectError> {
        let deadline = deadline.min(Instant::now() + MAX_LIFETIME);
        let left = remaining(deadline).ok_or(ConnectError::DeadlineExceeded)?;
        let mut config = Config::new();
        config
            .host_path(&endpoint.directory)
            .port(endpoint.port)
            .dbname(&endpoint.database)
            .user(&credential.login)
            .password(&credential.password)
            .application_name("goreecloud-family")
            .ssl_mode(SslMode::Disable)
            .connect_timeout(left)
            .options(
                "-c search_path=pg_catalog -c TimeZone=UTC -c DateStyle=ISO \
                 -c idle_in_transaction_session_timeout=5000 -c idle_session_timeout=30000",
            );
        let login = credential.login.clone();
        let (ready, opened) = mpsc::sync_channel(1);
        let (work, queue) = mpsc::sync_channel::<Work>(1);
        thread::Builder::new()
            .name("family-postgres".into())
            .spawn(move || serve(&config, &login, &ready, &queue))
            .map_err(|_| ConnectError::Refused)?;
        opened
            .recv_timeout(left)
            .unwrap_or(Err(ConnectError::DeadlineExceeded))?;
        Ok(Self {
            work: Some(work),
            deadline,
        })
    }
    /// Runs one statement in its own transaction. Any failure ends this
    /// connection, because its state is no longer known.
    fn run<T: Send + 'static>(
        &mut self,
        statement: &'static str,
        parameters: Vec<Parameter>,
        read: fn(&Row) -> Result<T, postgres::Error>,
    ) -> Result<Option<T>, PortFailure> {
        let work = self.work.take().ok_or(PortFailure)?;
        let left = remaining(self.deadline).ok_or(PortFailure)?;
        let (reply, answer) = mpsc::sync_channel(1);
        work.send(Box::new(move |client| {
            let _ = reply.send(transact(client, left, statement, &parameters, read));
        }))
        .map_err(|_| PortFailure)?;
        let result = answer
            .recv_timeout(left)
            .map_err(|_| PortFailure)?
            .map_err(|_| PortFailure)?;
        self.work = Some(work);
        Ok(result)
    }
}
fn remaining(deadline: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| *d > SERVER_MARGIN)
}
fn serve(
    config: &Config,
    login: &str,
    ready: &SyncSender<Result<(), ConnectError>>,
    queue: &Receiver<Work>,
) {
    let opened = config
        .connect(NoTls)
        .map_err(|_| ConnectError::Refused)
        .and_then(|mut client| check_server(&mut client, login).map(|()| client));
    match opened {
        Ok(mut client) => {
            if ready.send(Ok(())).is_ok() {
                while let Ok(work) = queue.recv() {
                    work(&mut client);
                }
            }
        }
        Err(e) => {
            let _ = ready.send(Err(e));
        }
    }
}
/// Asks the server itself who is connected and how that was proved. A server
/// that trusts every local connection reports no method and is refused.
fn check_server(client: &mut Client, login: &str) -> Result<(), ConnectError> {
    let row = client
        .query_one(
            "SELECT session_user::text,current_user::text,system_user,
             current_setting('server_version_num')::int,pg_is_in_recovery(),
             coalesce((SELECT r.rolsuper OR r.rolbypassrls OR r.rolcreaterole OR r.rolcreatedb OR r.rolreplication
                       FROM pg_roles r WHERE r.rolname=session_user),true)",
            &[],
        )
        .map_err(|_| ConnectError::UnsupportedServer)?;
    let bad = |_| ConnectError::UnsupportedServer;
    let session: String = row.try_get(0).map_err(bad)?;
    let current: String = row.try_get(1).map_err(bad)?;
    let proof: Option<String> = row.try_get(2).map_err(bad)?;
    let version: i32 = row.try_get(3).map_err(bad)?;
    let standby: bool = row.try_get(4).map_err(bad)?;
    let powerful: bool = row.try_get(5).map_err(bad)?;
    if session != login || current != login || proof != Some(format!("scram-sha-256:{login}")) {
        return Err(ConnectError::NotAuthenticated);
    }
    if powerful {
        return Err(ConnectError::TooPrivileged);
    }
    if !(180_000..190_000).contains(&version) || standby {
        return Err(ConnectError::UnsupportedServer);
    }
    Ok(())
}

enum Parameter {
    Text(String),
    Number(i64),
}
impl Parameter {
    fn bind(&self) -> &(dyn ToSql + Sync) {
        match self {
            Self::Text(v) => v,
            Self::Number(v) => v,
        }
    }
}
fn transact<T>(
    client: &mut Client,
    left: Duration,
    statement: &str,
    parameters: &[Parameter],
    read: fn(&Row) -> Result<T, postgres::Error>,
) -> Result<Option<T>, postgres::Error> {
    let limit = left.saturating_sub(SERVER_MARGIN).as_millis().max(1);
    let mut transaction = client
        .build_transaction()
        .isolation_level(IsolationLevel::ReadCommitted)
        .start()?;
    transaction.query_one(
        "SELECT set_config('statement_timeout',$1,true),set_config('lock_timeout',$1,true)",
        &[&limit.to_string()],
    )?;
    let bound: Vec<&(dyn ToSql + Sync)> = parameters.iter().map(Parameter::bind).collect();
    let row = transaction.query_opt(statement, &bound)?;
    let value = row.as_ref().map(read).transpose()?;
    // A refusal is committed as well: the database remembers when it was asked.
    transaction.commit()?;
    Ok(value)
}

// The database answers in JSON. It is taken apart by the database itself into a
// fixed number of short typed columns, so no JSON parser is needed here and the
// size of an answer is limited before it is sent.
const CALENDAR: &str = "
WITH v AS MATERIALIZED (SELECT family.parenting_view($1::text::uuid,$2::text::uuid,$3::text::date,$4::text::date) AS j),
d AS MATERIALIZED (SELECT x.n,x.e FROM v,jsonb_array_elements(v.j->'days') WITH ORDINALITY x(e,n) ORDER BY x.n LIMIT $5::bigint+1),
r AS MATERIALIZED (SELECT x.n,x.e FROM v,jsonb_array_elements(v.j->'requests') WITH ORDINALITY x(e,n) ORDER BY x.n LIMIT 3)
SELECT left(j->>'household',36),left(j->>'child',36),left(j->>'plan',36),
(j->>'epoch')::bigint,(j->>'authority_version')::bigint,(j->>'revision')::bigint,
ARRAY(SELECT left(e->>'day',10) FROM d ORDER BY n),ARRAY(SELECT left(e->>'slot',2) FROM d ORDER BY n),
ARRAY(SELECT (e->>'exception')::boolean FROM d ORDER BY n),ARRAY(SELECT (e->>'assignment_changed')::boolean FROM d ORDER BY n),
ARRAY(SELECT (e->>'sequence')::bigint FROM r ORDER BY n),ARRAY(SELECT (e->>'base_revision')::bigint FROM r ORDER BY n),
ARRAY(SELECT left(e->>'state',16) FROM r ORDER BY n),ARRAY(SELECT left(e->>'first_day',10) FROM r ORDER BY n),
ARRAY(SELECT left(e->>'last_day',10) FROM r ORDER BY n),ARRAY(SELECT left(e->>'slot',2) FROM r ORDER BY n),
ARRAY(SELECT left(e->>'proposer',2) FROM r ORDER BY n)
FROM v WHERE j IS NOT NULL";
const RECEIPT: &str = "
WITH v AS MATERIALIZED (SELECT family.parenting_receipt($1::text::uuid,$2::text::uuid,$3) AS j)
SELECT left(j->>'household',36),left(j->>'child',36),left(j->>'plan',36),
(j->>'epoch')::bigint,(j->>'authority_version')::bigint,(j->>'sequence')::bigint,(j->>'base_revision')::bigint,
(j->>'agreed_revision')::bigint,left(j->>'state',16),left(j->>'proposer',2),left(j->>'resolver',2),
(extract(epoch FROM (j->>'resolved_at')::timestamptz)*1000000)::bigint
FROM v WHERE j IS NOT NULL";
const PROPOSE: &str = "
WITH v AS MATERIALIZED (SELECT family.parenting_propose($1::text::uuid,$2::text::uuid,$3,$4::text::date,$5::text::date,$6,$7,$8) AS n)
SELECT n FROM v WHERE n IS NOT NULL";
const RESOLVE: &str = "
WITH v AS MATERIALIZED (SELECT family.parenting_resolve($1::text::uuid,$2::text::uuid,$3,$4,$5,$6,$7) AS n)
SELECT n FROM v WHERE n IS NOT NULL";

fn uuid(v: u128) -> Parameter {
    let h = format!("{v:032x}");
    Parameter::Text(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}
fn parse_uuid(s: &str) -> Option<u128> {
    let b = s.as_bytes();
    if b.len() != 36 || [8, 13, 18, 23].iter().any(|i| b[*i] != b'-') {
        return None;
    }
    let hex: String = s.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}
fn date(d: CivilDay) -> Parameter {
    let (y, m, d) = d.ymd();
    Parameter::Text(format!("{y:04}-{m:02}-{d:02}"))
}
fn parse_date(s: &str) -> Option<(u16, u8, u8)> {
    let b = s.as_bytes();
    if b.len() != 10
        || b.iter().enumerate().any(|(i, c)| match i {
            4 | 7 => *c != b'-',
            _ => !c.is_ascii_digit(),
        })
    {
        return None;
    }
    Some((
        s[..4].parse().ok()?,
        s[5..7].parse().ok()?,
        s[8..].parse().ok()?,
    ))
}
fn number(v: u64) -> Result<Parameter, PortFailure> {
    i64::try_from(v)
        .map(Parameter::Number)
        .map_err(|_| PortFailure)
}

struct ScopeText([Option<String>; 3]);
impl ScopeText {
    fn read(row: &Row) -> Result<Self, postgres::Error> {
        Ok(Self([row.try_get(0)?, row.try_get(1)?, row.try_get(2)?]))
    }
    fn parse(self) -> Option<PlanScope> {
        let [household, child, plan] = self.0;
        Some(PlanScope {
            household: parse_uuid(&household?)?,
            child: parse_uuid(&child?)?,
            plan: parse_uuid(&plan?)?,
        })
    }
}
struct RawCalendar {
    scope: ScopeText,
    numbers: [Option<i64>; 3],
    days: Vec<Option<String>>,
    slots: Vec<Option<String>>,
    exceptions: Vec<Option<bool>>,
    changes: Vec<Option<bool>>,
    request_numbers: [Vec<Option<i64>>; 2],
    request_text: [Vec<Option<String>>; 5],
}
fn read_calendar(row: &Row) -> Result<RawCalendar, postgres::Error> {
    Ok(RawCalendar {
        scope: ScopeText::read(row)?,
        numbers: [row.try_get(3)?, row.try_get(4)?, row.try_get(5)?],
        days: row.try_get(6)?,
        slots: row.try_get(7)?,
        exceptions: row.try_get(8)?,
        changes: row.try_get(9)?,
        request_numbers: [row.try_get(10)?, row.try_get(11)?],
        request_text: [
            row.try_get(12)?,
            row.try_get(13)?,
            row.try_get(14)?,
            row.try_get(15)?,
            row.try_get(16)?,
        ],
    })
}
impl RawCalendar {
    fn decode(self) -> Option<DecodedCalendar> {
        let n = self.days.len();
        if n > MAX_DAYS as usize
            || [self.slots.len(), self.exceptions.len(), self.changes.len()] != [n; 3]
        {
            return None;
        }
        let days = self
            .days
            .into_iter()
            .zip(self.slots)
            .zip(self.exceptions.into_iter().zip(self.changes))
            .map(|((day, slot), (exception, changed))| {
                Some(DecodedDay {
                    day: parse_date(&day?)?,
                    slot: slot?,
                    exception: exception?,
                    assignment_changed: changed?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let [sequences, bases] = &self.request_numbers;
        let n = sequences.len();
        if n > 2 || bases.len() != n || self.request_text.iter().any(|v| v.len() != n) {
            return None;
        }
        let [states, firsts, lasts, slots, proposers] = &self.request_text;
        let requests = (0..n)
            .map(|i| {
                Some(DecodedRequest {
                    sequence: sequences[i]?,
                    base_revision: bases[i]?,
                    state: states[i].clone()?,
                    first: parse_date(firsts[i].as_ref()?)?,
                    last: parse_date(lasts[i].as_ref()?)?,
                    slot: slots[i].clone()?,
                    proposer: proposers[i].clone()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(DecodedCalendar {
            scope: self.scope.parse()?,
            epoch: self.numbers[0]?,
            authority_version: self.numbers[1]?,
            revision: self.numbers[2]?,
            days,
            requests,
        })
    }
}
struct RawReceipt {
    scope: ScopeText,
    numbers: [Option<i64>; 6],
    state: Option<String>,
    proposer: Option<String>,
    resolver: Option<String>,
}
fn read_receipt(row: &Row) -> Result<RawReceipt, postgres::Error> {
    Ok(RawReceipt {
        scope: ScopeText::read(row)?,
        numbers: [
            row.try_get(3)?,
            row.try_get(4)?,
            row.try_get(5)?,
            row.try_get(6)?,
            row.try_get(7)?,
            row.try_get(11)?,
        ],
        state: row.try_get(8)?,
        proposer: row.try_get(9)?,
        resolver: row.try_get(10)?,
    })
}
impl RawReceipt {
    fn decode(self) -> Option<DecodedReceipt> {
        let [epoch, version, sequence, base, agreed, resolved] = self.numbers;
        Some(DecodedReceipt {
            scope: self.scope.parse()?,
            epoch: epoch?,
            authority_version: version?,
            sequence: sequence?,
            base_revision: base?,
            agreed_revision: agreed?,
            state: self.state?,
            proposer: self.proposer?,
            resolver: self.resolver,
            resolved_at_micros: resolved?,
        })
    }
}
fn read_number(row: &Row) -> Result<i64, postgres::Error> {
    row.try_get(0)
}
impl ParentingPort for ParentingConnection {
    fn calendar(&mut self, q: CalendarQuery) -> Result<Option<DecodedCalendar>, PortFailure> {
        self.run(
            CALENDAR,
            vec![
                uuid(q.scope.household),
                uuid(q.scope.plan),
                date(q.first),
                date(q.last),
                Parameter::Number(MAX_DAYS),
            ],
            read_calendar,
        )?
        .map(|raw| raw.decode().ok_or(PortFailure))
        .transpose()
    }
    fn receipt(&mut self, r: ProposalRef) -> Result<Option<DecodedReceipt>, PortFailure> {
        self.run(
            RECEIPT,
            vec![
                uuid(r.base.scope.household),
                uuid(r.base.scope.plan),
                number(r.sequence)?,
            ],
            read_receipt,
        )?
        .map(|raw| raw.decode().ok_or(PortFailure))
        .transpose()
    }
    fn propose(
        &mut self,
        base: PlanRevision,
        exception: ScheduleException,
        witnessed: AuthorityStamp,
    ) -> Result<Option<i64>, PortFailure> {
        self.run(
            PROPOSE,
            vec![
                uuid(base.scope.household),
                uuid(base.scope.plan),
                number(base.revision)?,
                date(exception.first),
                date(exception.last),
                Parameter::Text(
                    match exception.slot {
                        CareSlot::A => "A",
                        CareSlot::B => "B",
                    }
                    .into(),
                ),
                number(witnessed.epoch())?,
                number(witnessed.version())?,
            ],
            read_number,
        )
    }
    fn resolve(
        &mut self,
        r: ProposalRef,
        decision: Resolution,
        witnessed: AuthorityStamp,
    ) -> Result<Option<i64>, PortFailure> {
        self.run(
            RESOLVE,
            vec![
                uuid(r.base.scope.household),
                uuid(r.base.scope.plan),
                number(r.base.revision)?,
                number(r.sequence)?,
                Parameter::Text(
                    match decision {
                        Resolution::Accept => "accepted",
                        Resolution::Decline => "declined",
                        Resolution::Withdraw => "withdrawn",
                        Resolution::Expire => "expired",
                    }
                    .into(),
                ),
                number(witnessed.epoch())?,
                number(witnessed.version())?,
            ],
            read_number,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fpg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir(&d).unwrap();
        d
    }
    fn text(p: Parameter) -> String {
        match p {
            Parameter::Text(t) => t,
            Parameter::Number(_) => panic!("text expected"),
        }
    }
    const PASSWORD: &str = "synthetic-password-only";

    #[test]
    fn identifiers_round_trip() {
        for v in [
            1,
            0x201,
            u128::MAX,
            0x0123_4567_89ab_cdef_0123_4567_89ab_cdef,
        ] {
            assert_eq!(parse_uuid(&text(uuid(v))), Some(v));
        }
        for bad in [
            "",
            "00000000-0000-0000-0000-00000000001",
            "00000000000000000000000000000000-000",
            "+0000000-0000-0000-0000-000000000001",
            "0000000g-0000-0000-0000-000000000001",
        ] {
            assert_eq!(parse_uuid(bad), None);
        }
    }
    #[test]
    fn dates_round_trip() {
        for ymd in [(1, 1, 1), (2028, 2, 29), (9999, 12, 31)] {
            let d = CivilDay::from_ymd(ymd.0, ymd.1, ymd.2).unwrap();
            assert_eq!(parse_date(&text(date(d))), Some(ymd));
        }
        for bad in [
            "2026-1-01",
            "2026/01/01",
            "10000-01-0",
            "+026-01-01",
            "infinity",
        ] {
            assert_eq!(parse_date(bad), None);
        }
    }
    #[test]
    fn only_local_directories_are_endpoints() {
        let dir = scratch("endpoint");
        assert!(LocalEndpoint::new(&dir, 5432, "family_fixture").is_ok());
        for (path, port, db) in [
            (Path::new("localhost"), 5432, "family"),
            (Path::new("/does/not/exist"), 5432, "family"),
            (dir.as_path(), 0, "family"),
            (dir.as_path(), 5432, "family host=example"),
            (dir.as_path(), 5432, ""),
        ] {
            assert_eq!(
                LocalEndpoint::new(path, port, db).unwrap_err(),
                ConnectError::InvalidEndpoint
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn password_is_required_and_hidden() {
        assert!(Credential::new("parent_a", "").is_err());
        assert!(Credential::new("parent_a", "short").is_err());
        assert!(Credential::new("parent a", PASSWORD).is_err());
        let shown = format!("{:?}", Credential::new("parent_a", PASSWORD).unwrap());
        assert!(shown.contains("parent_a") && !shown.contains(PASSWORD));
    }
    #[test]
    fn silent_server_cannot_hold_the_caller() {
        let dir = scratch("silent");
        let _listener = UnixListener::bind(dir.join(".s.PGSQL.5432")).unwrap();
        let endpoint = LocalEndpoint::new(&dir, 5432, "family").unwrap();
        let credential = Credential::new("parent_a", PASSWORD).unwrap();
        let start = Instant::now();
        let r = ParentingConnection::open(&endpoint, &credential, start + Duration::from_secs(1));
        assert!(r.is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn absent_server_and_spent_deadline_fail_at_once() {
        let dir = scratch("absent");
        let endpoint = LocalEndpoint::new(&dir, 5432, "family").unwrap();
        let credential = Credential::new("parent_a", PASSWORD).unwrap();
        let open = |t| ParentingConnection::open(&endpoint, &credential, t).err();
        assert_eq!(
            open(Instant::now() + Duration::from_secs(5)),
            Some(ConnectError::Refused)
        );
        assert_eq!(open(Instant::now()), Some(ConnectError::DeadlineExceeded));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
