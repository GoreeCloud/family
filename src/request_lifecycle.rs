//! Synthetic request admission and one-shot connection lifecycle.
//! No database driver, real authentication, timeout cancellation or pool.
use crate::api::{dispatch, ApiError, Request, Response};
use crate::storage_bridge::{PortFailure, ScopedDatabasePort, ValidatedStorage};
use crate::{AccountId, HouseholdId, Session};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Principal {
    pub account: AccountId,
    pub household: HouseholdId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionError {
    InvalidRequest,
    Unavailable,
    Busy,
    DeadlineExceeded,
    BackendUnavailable,
    /// The mutation may have committed. Never automatically repeat it.
    OutcomeUnknown,
}

pub trait RequestConnection: ScopedDatabasePort {
    /// Future implementation must independently verify actual connection identity,
    /// not simply echo requested parameters. Never reuse this connection.
    fn binding(&self) -> Principal;
    fn deadline(&self) -> Instant;
}
pub trait ConnectionFactory {
    type Connection: RequestConnection;
    /// Must bound acquisition and every I/O operation by the supplied deadline,
    /// establish the actual principal and dispose of partial connections on error.
    /// Returned connection must close/discard on Drop; no pooling or retries here.
    fn open(
        &mut self,
        principal: Principal,
        deadline: Instant,
    ) -> Result<Self::Connection, PortFailure>;
}

#[derive(Default)]
struct Counts {
    total: usize,
    by_account: BTreeMap<AccountId, usize>,
}
pub struct RequestGate {
    total_limit: usize,
    account_limit: usize,
    budget: Duration,
    counts: Mutex<Counts>,
}
struct Permit<'a> {
    gate: &'a RequestGate,
    account: AccountId,
}
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        if let Ok(mut c) = self.gate.counts.lock() {
            c.total -= 1;
            if let Some(n) = c.by_account.get_mut(&self.account) {
                *n -= 1;
                if *n == 0 {
                    c.by_account.remove(&self.account);
                }
            }
        }
    }
}
impl RequestGate {
    /// Provisional upper bounds, not production sizing.
    pub fn new(
        total_limit: usize,
        account_limit: usize,
        budget: Duration,
    ) -> Result<Self, ExecutionError> {
        if !(1..=64).contains(&total_limit)
            || !(1..=total_limit).contains(&account_limit)
            || budget.is_zero()
            || budget > Duration::from_secs(10)
        {
            return Err(ExecutionError::InvalidRequest);
        }
        Ok(Self {
            total_limit,
            account_limit,
            budget,
            counts: Mutex::new(Counts::default()),
        })
    }
    fn acquire(&self, account: AccountId) -> Result<Permit<'_>, ExecutionError> {
        let mut c = self
            .counts
            .lock()
            .map_err(|_| ExecutionError::BackendUnavailable)?;
        if c.total >= self.total_limit
            || c.by_account.get(&account).copied().unwrap_or(0) >= self.account_limit
        {
            return Err(ExecutionError::Busy);
        }
        c.total += 1;
        *c.by_account.entry(account).or_default() += 1;
        Ok(Permit {
            gate: self,
            account,
        })
    }
    /// Session is a trusted fixture input, not a credential or proof of identity.
    pub fn execute<F: ConnectionFactory>(
        &self,
        factory: &mut F,
        session: &Session,
        request: Request,
    ) -> Result<Response, ExecutionError> {
        self.execute_with_clock(factory, session, request, Instant::now)
    }
    fn execute_with_clock<F: ConnectionFactory>(
        &self,
        factory: &mut F,
        session: &Session,
        request: Request,
        clock: impl Fn() -> Instant,
    ) -> Result<Response, ExecutionError> {
        let start = clock();
        let deadline = start
            .checked_add(self.budget)
            .ok_or(ExecutionError::BackendUnavailable)?;
        if !session.active || session.account.0 == 0 || session.household.0 == 0 {
            return Err(ExecutionError::Unavailable);
        }
        let request = crate::api::prepare_request(request).map_err(map_api)?;
        let mutation = matches!(
            &request,
            Request::Create(_) | Request::Update { .. } | Request::Patch(_)
        );
        let principal = Principal {
            account: session.account,
            household: session.household,
        };
        let _permit = self.acquire(principal.account)?;
        if clock() >= deadline {
            return Err(ExecutionError::DeadlineExceeded);
        }
        let mut connection = match factory.open(principal, deadline) {
            Ok(c) => c,
            Err(_) => {
                return Err(if clock() >= deadline {
                    ExecutionError::DeadlineExceeded
                } else {
                    ExecutionError::BackendUnavailable
                })
            }
        };
        if connection.binding() != principal || connection.deadline() != deadline {
            return Err(ExecutionError::BackendUnavailable);
        }
        if clock() >= deadline {
            return Err(ExecutionError::DeadlineExceeded);
        }
        let result = dispatch(&mut ValidatedStorage::new(&mut connection), request);
        // Discard before releasing admission. No response returned until Drop.
        drop(connection);
        if clock() >= deadline {
            return Err(if mutation {
                ExecutionError::OutcomeUnknown
            } else {
                ExecutionError::DeadlineExceeded
            });
        }
        match result {
            Err(ApiError::BackendUnavailable) if mutation => Err(ExecutionError::OutcomeUnknown),
            other => other.map_err(map_api),
        }
    }
}
fn map_api(e: ApiError) -> ExecutionError {
    match e {
        ApiError::InvalidRequest => ExecutionError::InvalidRequest,
        ApiError::Unavailable => ExecutionError::Unavailable,
        ApiError::BackendUnavailable => ExecutionError::BackendUnavailable,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{CreateRecord, CreateScope, PageRequest};
    use crate::repository::{GraphQuery, RecordId, RecordKind};
    use crate::storage_contract::{DecodedGraph, DecodedRow};
    use crate::ProfileId;
    use std::cell::Cell;
    use std::rc::Rc;
    #[derive(Default)]
    struct Stats {
        opens: Cell<usize>,
        calls: Cell<usize>,
        drops: Cell<usize>,
    }
    struct Factory {
        stats: Rc<Stats>,
        wrong_account: bool,
        wrong_household: bool,
        wrong_deadline: bool,
        open_error: bool,
        call_error: bool,
        denied: bool,
    }
    impl Factory {
        fn new() -> Self {
            Self {
                stats: Rc::new(Stats::default()),
                wrong_account: false,
                wrong_household: false,
                wrong_deadline: false,
                open_error: false,
                call_error: false,
                denied: false,
            }
        }
    }
    struct Connection {
        stats: Rc<Stats>,
        binding: Principal,
        deadline: Instant,
        call_error: bool,
        denied: bool,
    }
    impl Drop for Connection {
        fn drop(&mut self) {
            self.stats.drops.set(self.stats.drops.get() + 1);
        }
    }
    impl RequestConnection for Connection {
        fn binding(&self) -> Principal {
            self.binding
        }
        fn deadline(&self) -> Instant {
            self.deadline
        }
    }
    impl ConnectionFactory for Factory {
        type Connection = Connection;
        fn open(
            &mut self,
            mut principal: Principal,
            deadline: Instant,
        ) -> Result<Connection, PortFailure> {
            self.stats.opens.set(self.stats.opens.get() + 1);
            if self.open_error {
                return Err(PortFailure);
            }
            if self.wrong_account {
                principal.account = AccountId(9);
            }
            if self.wrong_household {
                principal.household = HouseholdId(9);
            }
            Ok(Connection {
                stats: self.stats.clone(),
                binding: principal,
                deadline: if self.wrong_deadline {
                    deadline + Duration::from_secs(1)
                } else {
                    deadline
                },
                call_error: self.call_error,
                denied: self.denied,
            })
        }
    }
    impl Connection {
        fn call(&self) -> Result<(), PortFailure> {
            self.stats.calls.set(self.stats.calls.get() + 1);
            if self.call_error {
                Err(PortFailure)
            } else {
                Ok(())
            }
        }
    }
    impl ScopedDatabasePort for Connection {
        fn patch(
            &mut self,
            input: crate::collaboration::EditPatch,
        ) -> Result<Option<(String, i64)>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some(("updated".into(), input.expected_revision as i64 + 1))
            })
        }
        fn history(
            &mut self,
            _: RecordId,
        ) -> Result<Option<crate::storage_contract::DecodedHistory>, PortFailure> {
            self.call()?;
            Ok(None)
        }

        fn create(&mut self, _: CreateRecord) -> Result<Option<u128>, PortFailure> {
            self.call()?;
            Ok(if self.denied { None } else { Some(1) })
        }
        fn get(&mut self, _: RecordId) -> Result<Option<DecodedRow>, PortFailure> {
            self.call()?;
            Ok(None)
        }
        fn list(
            &mut self,
            _: Option<ProfileId>,
            _: PageRequest,
        ) -> Result<Vec<DecodedRow>, PortFailure> {
            self.call()?;
            Ok(vec![])
        }
        fn related(
            &mut self,
            _: RecordId,
            _: PageRequest,
        ) -> Result<Option<Vec<DecodedRow>>, PortFailure> {
            self.call()?;
            Ok(None)
        }
        fn graph(&mut self, _: GraphQuery) -> Result<Option<DecodedGraph>, PortFailure> {
            self.call()?;
            Ok(None)
        }
        fn update(
            &mut self,
            _: RecordId,
            expected: u64,
            _: String,
            _: Option<u64>,
        ) -> Result<Option<i64>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some(expected as i64 + 1)
            })
        }
    }
    fn gate() -> RequestGate {
        RequestGate::new(2, 1, Duration::from_secs(1)).unwrap()
    }
    fn session() -> Session {
        Session {
            account: AccountId(1),
            household: HouseholdId(1),
            active: true,
            step_up_at: None,
        }
    }
    fn read() -> Request {
        Request::List {
            child: None,
            page: PageRequest {
                after: None,
                limit: 1,
            },
        }
    }
    fn write() -> Request {
        Request::Create(CreateRecord {
            kind: RecordKind::Note,
            scope: CreateScope::Household,
            title: "Synthetic fixture".into(),
            due_at: None,
        })
    }
    fn run(
        g: &RequestGate,
        f: &mut Factory,
        r: Request,
        late_at: usize,
    ) -> Result<Response, ExecutionError> {
        let now = Instant::now();
        let n = Cell::new(0);
        g.execute_with_clock(f, &session(), r, || {
            let i = n.get();
            n.set(i + 1);
            now + if i >= late_at {
                Duration::from_secs(1)
            } else {
                Duration::ZERO
            }
        })
    }
    #[test]
    fn limits_and_account_capacity() {
        assert!(RequestGate::new(0, 1, Duration::from_secs(1)).is_err());
        assert!(RequestGate::new(2, 3, Duration::from_secs(1)).is_err());
        assert!(RequestGate::new(2, 1, Duration::ZERO).is_err());
        assert!(RequestGate::new(2, 1, Duration::from_secs(11)).is_err());
        let g = gate();
        let a = g.acquire(AccountId(1)).unwrap();
        assert_eq!(g.acquire(AccountId(1)).err(), Some(ExecutionError::Busy));
        let b = g.acquire(AccountId(2)).unwrap();
        assert_eq!(g.acquire(AccountId(3)).err(), Some(ExecutionError::Busy));
        drop(a);
        assert!(g.acquire(AccountId(1)).is_ok());
        drop(b);
    }
    #[test]
    fn invalid_request_or_session_never_opens() {
        let g = gate();
        let mut f = Factory::new();
        let mut s = session();
        s.active = false;
        assert_eq!(
            g.execute(&mut f, &s, read()).err(),
            Some(ExecutionError::Unavailable)
        );
        let r = Request::List {
            child: None,
            page: PageRequest {
                after: None,
                limit: 0,
            },
        };
        assert_eq!(
            g.execute(&mut f, &session(), r).err(),
            Some(ExecutionError::InvalidRequest)
        );
        assert_eq!(f.stats.opens.get(), 0);
    }
    #[test]
    fn connection_is_discarded_after_each_request() {
        let g = gate();
        let mut f = Factory::new();
        for _ in 0..2 {
            assert!(matches!(
                run(&g, &mut f, write(), usize::MAX).unwrap(),
                Response::Created { .. }
            ));
        }
        assert_eq!(f.stats.opens.get(), 2);
        assert_eq!(f.stats.calls.get(), 2);
        assert_eq!(f.stats.drops.get(), 2);
    }
    #[test]
    fn rejects_mismatched_binding_and_deadline_before_io() {
        let g = gate();
        for mode in 0..3 {
            let mut f = Factory::new();
            f.wrong_account = mode == 0;
            f.wrong_household = mode == 1;
            f.wrong_deadline = mode == 2;
            assert_eq!(
                run(&g, &mut f, write(), usize::MAX).err(),
                Some(ExecutionError::BackendUnavailable)
            );
            assert_eq!(f.stats.calls.get(), 0);
            assert_eq!(f.stats.drops.get(), 1);
        }
    }
    #[test]
    fn deadline_before_open_and_after_open() {
        let g = gate();
        let mut f = Factory::new();
        assert_eq!(
            run(&g, &mut f, write(), 1).err(),
            Some(ExecutionError::DeadlineExceeded)
        );
        assert_eq!(f.stats.opens.get(), 0);
        assert_eq!(
            run(&g, &mut f, write(), 2).err(),
            Some(ExecutionError::DeadlineExceeded)
        );
        assert_eq!(f.stats.opens.get(), 1);
        assert_eq!(f.stats.calls.get(), 0);
        assert_eq!(f.stats.drops.get(), 1);
    }
    #[test]
    fn late_read_and_uncertain_write_are_distinct() {
        let g = gate();
        let mut f = Factory::new();
        assert_eq!(
            run(&g, &mut f, read(), 3).err(),
            Some(ExecutionError::DeadlineExceeded)
        );
        assert_eq!(
            run(&g, &mut f, write(), 3).err(),
            Some(ExecutionError::OutcomeUnknown)
        );
        assert_eq!(f.stats.calls.get(), 2);
        assert_eq!(f.stats.drops.get(), 2);
    }
    #[test]
    fn no_retry_after_failed_mutation_or_open() {
        let g = gate();
        let mut f = Factory::new();
        f.call_error = true;
        assert_eq!(
            run(&g, &mut f, write(), usize::MAX).err(),
            Some(ExecutionError::OutcomeUnknown)
        );
        assert_eq!(f.stats.calls.get(), 1);
        f.open_error = true;
        assert_eq!(
            run(&g, &mut f, write(), usize::MAX).err(),
            Some(ExecutionError::BackendUnavailable)
        );
        assert_eq!(f.stats.calls.get(), 1);
        assert_eq!(f.stats.opens.get(), 2);
        assert_eq!(f.stats.drops.get(), 1);
    }
    #[test]
    fn explicit_denial_is_not_uncertain() {
        let g = gate();
        let mut f = Factory::new();
        f.denied = true;
        assert_eq!(
            run(&g, &mut f, write(), usize::MAX).err(),
            Some(ExecutionError::Unavailable)
        );
        assert_eq!(f.stats.calls.get(), 1);
        assert_eq!(f.stats.drops.get(), 1);
    }
    #[test]
    fn busy_returns_without_open_and_releases_on_failure() {
        let g = gate();
        let mut f = Factory::new();
        let p = g.acquire(AccountId(1)).unwrap();
        assert_eq!(
            run(&g, &mut f, read(), usize::MAX).err(),
            Some(ExecutionError::Busy)
        );
        assert_eq!(f.stats.opens.get(), 0);
        drop(p);
        f.open_error = true;
        assert!(run(&g, &mut f, read(), usize::MAX).is_err());
        f.open_error = false;
        assert!(run(&g, &mut f, read(), usize::MAX).is_ok());
    }
    #[test]
    fn concurrent_admission_respects_account_and_total_limits() {
        use std::sync::Barrier;
        let g = gate();
        let entered = Barrier::new(3);
        let release = Barrier::new(3);
        std::thread::scope(|scope| {
            for account in [AccountId(1), AccountId(2)] {
                let g = &g;
                let entered = &entered;
                let release = &release;
                scope.spawn(move || {
                    let _permit = g.acquire(account).unwrap();
                    entered.wait();
                    release.wait();
                });
            }
            entered.wait();
            let same = g.acquire(AccountId(1)).err();
            let other = g.acquire(AccountId(3)).err();
            release.wait();
            assert_eq!(same, Some(ExecutionError::Busy));
            assert_eq!(other, Some(ExecutionError::Busy));
        });
        assert!(g.acquire(AccountId(3)).is_ok());
    }
    #[test]
    fn collaboration_write_failure_is_uncertain_and_not_retried() {
        let g = gate();
        let mut f = Factory::new();
        f.call_error = true;
        let patch = || {
            Request::Patch(crate::collaboration::EditPatch {
                id: RecordId(1),
                expected_revision: 1,
                title: Some("Valid".into()),
                due_at: None,
            })
        };
        assert_eq!(
            run(&g, &mut f, patch(), usize::MAX).err(),
            Some(ExecutionError::OutcomeUnknown)
        );
        f.call_error = false;
        assert_eq!(
            run(&g, &mut f, patch(), 3).err(),
            Some(ExecutionError::OutcomeUnknown)
        );
        assert_eq!(f.stats.calls.get(), 2);
        assert_eq!(f.stats.drops.get(), 2);
        assert_eq!(
            run(&g, &mut f, Request::History { id: RecordId(1) }, 3).err(),
            Some(ExecutionError::DeadlineExceeded)
        );
    }
}
