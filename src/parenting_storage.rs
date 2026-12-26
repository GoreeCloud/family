// SPDX-License-Identifier: AGPL-3.0-or-later
//! Driver-neutral parenting storage response validation. Not authentication,
//! JSON parsing, SQL execution, a connection pool, or a production driver.
use crate::parenting_plan::{PlanRevision, PlanScope, ProposalRef, Resolution};
use crate::parenting_schedule::{CareSlot, CivilDay, ProjectedDay, ScheduleException};
use crate::storage_bridge::PortFailure;

pub const MAX_REVISION: u64 = 129;
pub const MAX_SEQUENCE: u64 = 256;
const MAX_EPOCH_MICROS: i64 = 253_402_300_799_999_999;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageError {
    InvalidRequest,
    Unavailable,
    InvalidResponse,
    BackendUnavailable,
    /// A mutation was dispatched but its outcome cannot safely be asserted.
    UncertainWrite,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestState {
    Pending,
    Accepted,
    Declined,
    Withdrawn,
    Expired,
    Cancelled,
}
impl RequestState {
    fn decode(raw: &str) -> Result<Self, StorageError> {
        match raw {
            "pending" => Ok(Self::Pending),
            "accepted" => Ok(Self::Accepted),
            "declined" => Ok(Self::Declined),
            "withdrawn" => Ok(Self::Withdrawn),
            "expired" => Ok(Self::Expired),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(StorageError::InvalidResponse),
        }
    }
    fn resulting_revision(self, base: u64) -> u64 {
        base + u64::from(self == Self::Accepted)
    }
}
fn slot(s: &str) -> Result<CareSlot, StorageError> {
    match s {
        "A" => Ok(CareSlot::A),
        "B" => Ok(CareSlot::B),
        _ => Err(StorageError::InvalidResponse),
    }
}
fn valid_scope(s: PlanScope) -> bool {
    s.household != 0 && s.child != 0 && s.plan != 0
}
fn valid_revision(r: u64) -> bool {
    (1..=MAX_REVISION).contains(&r)
}
fn valid_ref(r: ProposalRef) -> bool {
    valid_scope(r.base.scope)
        && (1..MAX_REVISION).contains(&r.base.revision)
        && (r.base.revision..=MAX_SEQUENCE).contains(&r.sequence)
}
fn day(v: (u16, u8, u8)) -> Result<CivilDay, StorageError> {
    CivilDay::from_ymd(v.0, v.1, v.2).ok_or(StorageError::InvalidResponse)
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CalendarQuery {
    pub scope: PlanScope,
    pub first: CivilDay,
    pub last: CivilDay,
}
impl CalendarQuery {
    fn count(self) -> Result<usize, StorageError> {
        if !valid_scope(self.scope) || self.first > self.last {
            return Err(StorageError::InvalidRequest);
        }
        for n in 0..366 {
            if self.first.checked_add_days(n) == Some(self.last) {
                return Ok(n as usize + 1);
            }
        }
        Err(StorageError::InvalidRequest)
    }
}
pub struct DecodedDay {
    pub day: (u16, u8, u8),
    pub slot: String,
    pub exception: bool,
    pub assignment_changed: bool,
}
pub struct DecodedLatest {
    pub sequence: i64,
    pub base_revision: i64,
    pub state: String,
    pub first: (u16, u8, u8),
    pub last: (u16, u8, u8),
    pub slot: String,
    pub proposer: String,
}
pub struct DecodedCalendar {
    /// Must be returned by storage, not filled from the request.
    pub scope: PlanScope,
    pub revision: i64,
    pub days: Vec<DecodedDay>,
    pub latest: Option<DecodedLatest>,
}
#[derive(Debug, Eq, PartialEq)]
pub struct LatestRequest {
    pub reference: ProposalRef,
    pub state: RequestState,
    pub exception: ScheduleException,
    pub proposer: CareSlot,
}
#[derive(Debug, Eq, PartialEq)]
pub struct Calendar {
    pub revision: PlanRevision,
    pub days: Vec<ProjectedDay>,
    pub latest: Option<LatestRequest>,
}
fn reference(scope: PlanScope, base: i64, sequence: i64) -> Result<ProposalRef, StorageError> {
    let r = ProposalRef {
        base: PlanRevision {
            scope,
            revision: u64::try_from(base).map_err(|_| StorageError::InvalidResponse)?,
        },
        sequence: u64::try_from(sequence).map_err(|_| StorageError::InvalidResponse)?,
    };
    if !valid_ref(r) {
        return Err(StorageError::InvalidResponse);
    }
    Ok(r)
}
pub fn decode_calendar(
    query: CalendarQuery,
    raw: Option<DecodedCalendar>,
) -> Result<Calendar, StorageError> {
    let n = query.count()?;
    let raw = raw.ok_or(StorageError::Unavailable)?;
    let bad = StorageError::InvalidResponse;
    let revision = u64::try_from(raw.revision).map_err(|_| bad)?;
    if raw.scope != query.scope || !valid_revision(revision) || raw.days.len() != n {
        return Err(bad);
    }
    let mut days: Vec<ProjectedDay> = Vec::with_capacity(n);
    for (i, d) in raw.days.into_iter().enumerate() {
        let date = day(d.day)?;
        let care = slot(&d.slot)?;
        if query.first.checked_add_days(i as i32) != Some(date)
            || days
                .last()
                .is_some_and(|prev| d.assignment_changed != (prev.slot != care))
        {
            return Err(bad);
        }
        // The first change marker depends on a day outside the response and
        // cannot independently be verified from this envelope.
        days.push(ProjectedDay {
            day: date,
            slot: care,
            exception: d.exception,
            assignment_changed: d.assignment_changed,
        });
    }
    let latest = match raw.latest {
        None if revision == 1 && days.iter().all(|d| !d.exception) => None,
        None => return Err(bad),
        Some(p) => {
            let r = reference(raw.scope, p.base_revision, p.sequence)?;
            let state = RequestState::decode(&p.state)?;
            let first = day(p.first)?;
            let last = day(p.last)?;
            let care = slot(&p.slot)?;
            if first > last || state.resulting_revision(r.base.revision) != revision {
                return Err(bad);
            }
            // The persistent fixture permits only additive nonoverlapping
            // exceptions. A nonaccepted latest request cannot mark its range.
            if days.iter().any(|d| {
                d.day >= first
                    && d.day <= last
                    && if state == RequestState::Accepted {
                        !d.exception || d.slot != care
                    } else {
                        d.exception
                    }
            }) || (revision == 1 && days.iter().any(|d| d.exception))
            {
                return Err(bad);
            }
            Some(LatestRequest {
                reference: r,
                state,
                exception: ScheduleException {
                    first,
                    last,
                    slot: care,
                },
                proposer: slot(&p.proposer)?,
            })
        }
    };
    Ok(Calendar {
        revision: PlanRevision {
            scope: raw.scope,
            revision,
        },
        days,
        latest,
    })
}

pub struct DecodedReceipt {
    pub scope: PlanScope,
    pub sequence: i64,
    pub base_revision: i64,
    pub agreed_revision: i64,
    pub state: String,
    pub proposer: String,
    pub resolver: Option<String>,
    /// A future driver converts a finite database timestamp to UTC epoch microseconds.
    pub resolved_at_micros: i64,
}
#[derive(Debug, Eq, PartialEq)]
pub struct TerminalReceipt {
    pub reference: ProposalRef,
    pub agreed: PlanRevision,
    pub state: RequestState,
    pub proposer: CareSlot,
    pub resolver: Option<CareSlot>,
    pub resolved_at_micros: i64,
}
pub fn decode_receipt(
    expected: ProposalRef,
    raw: Option<DecodedReceipt>,
) -> Result<TerminalReceipt, StorageError> {
    if !valid_ref(expected) {
        return Err(StorageError::InvalidRequest);
    }
    let raw = raw.ok_or(StorageError::Unavailable)?;
    let bad = StorageError::InvalidResponse;
    let r = reference(raw.scope, raw.base_revision, raw.sequence)?;
    let state = RequestState::decode(&raw.state)?;
    let proposer = slot(&raw.proposer)?;
    let resolver = raw.resolver.as_deref().map(slot).transpose()?;
    let agreed = state.resulting_revision(r.base.revision);
    let roles_ok = match state {
        RequestState::Pending => false,
        RequestState::Cancelled => resolver.is_none(),
        RequestState::Accepted | RequestState::Declined => resolver.is_some_and(|s| s != proposer),
        RequestState::Withdrawn => resolver == Some(proposer),
        RequestState::Expired => resolver.is_some(),
    };
    if r != expected
        || raw.agreed_revision != agreed as i64
        || !roles_ok
        || !(0..=MAX_EPOCH_MICROS).contains(&raw.resolved_at_micros)
    {
        return Err(bad);
    }
    Ok(TerminalReceipt {
        reference: r,
        agreed: PlanRevision {
            scope: r.base.scope,
            revision: agreed,
        },
        state,
        proposer,
        resolver,
        resolved_at_micros: raw.resolved_at_micros,
    })
}

/// A future concrete driver must bind the authenticated principal and SQL
/// parameters independently, cap decoding before allocation, and report
/// success only after commit. It must never retry mutations automatically.
pub trait ParentingPort {
    fn calendar(&mut self, query: CalendarQuery) -> Result<Option<DecodedCalendar>, PortFailure>;
    fn receipt(&mut self, reference: ProposalRef) -> Result<Option<DecodedReceipt>, PortFailure>;
    fn propose(
        &mut self,
        base: PlanRevision,
        exception: ScheduleException,
    ) -> Result<Option<i64>, PortFailure>;
    fn resolve(
        &mut self,
        reference: ProposalRef,
        decision: Resolution,
    ) -> Result<Option<i64>, PortFailure>;
}
pub struct ValidatedParenting<'a, P> {
    port: &'a mut P,
}
impl<'a, P: ParentingPort> ValidatedParenting<'a, P> {
    pub fn new(port: &'a mut P) -> Self {
        Self { port }
    }
    pub fn calendar(&mut self, query: CalendarQuery) -> Result<Calendar, StorageError> {
        query.count()?;
        decode_calendar(
            query,
            self.port
                .calendar(query)
                .map_err(|_| StorageError::BackendUnavailable)?,
        )
    }
    pub fn receipt(&mut self, reference: ProposalRef) -> Result<TerminalReceipt, StorageError> {
        if !valid_ref(reference) {
            return Err(StorageError::InvalidRequest);
        }
        decode_receipt(
            reference,
            self.port
                .receipt(reference)
                .map_err(|_| StorageError::BackendUnavailable)?,
        )
    }
    pub fn propose(
        &mut self,
        base: PlanRevision,
        exception: ScheduleException,
    ) -> Result<ProposalRef, StorageError> {
        if !valid_scope(base.scope)
            || !(1..MAX_REVISION).contains(&base.revision)
            || exception.first > exception.last
        {
            return Err(StorageError::InvalidRequest);
        }
        let sequence = self
            .port
            .propose(base, exception)
            .map_err(|_| StorageError::UncertainWrite)?
            .ok_or(StorageError::Unavailable)?;
        reference(base.scope, base.revision as i64, sequence)
            .map_err(|_| StorageError::UncertainWrite)
    }
    pub fn resolve(
        &mut self,
        reference: ProposalRef,
        decision: Resolution,
    ) -> Result<PlanRevision, StorageError> {
        if !valid_ref(reference) {
            return Err(StorageError::InvalidRequest);
        }
        let actual = self
            .port
            .resolve(reference, decision)
            .map_err(|_| StorageError::UncertainWrite)?
            .ok_or(StorageError::Unavailable)?;
        let expected = reference.base.revision + u64::from(decision == Resolution::Accept);
        if actual != expected as i64 {
            return Err(StorageError::UncertainWrite);
        }
        Ok(PlanRevision {
            scope: reference.base.scope,
            revision: expected,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: PlanScope = PlanScope {
        household: 1,
        child: 2,
        plan: 3,
    };
    const BAD: StorageError = StorageError::InvalidResponse;
    fn day1(n: u8) -> CivilDay {
        CivilDay::from_ymd(2027, 1, n).unwrap()
    }
    fn query() -> CalendarQuery {
        CalendarQuery {
            scope: S,
            first: day1(5),
            last: day1(6),
        }
    }
    fn raw() -> DecodedCalendar {
        DecodedCalendar {
            scope: S,
            revision: 2,
            days: vec![
                DecodedDay {
                    day: (2027, 1, 5),
                    slot: "B".into(),
                    exception: true,
                    assignment_changed: true,
                },
                DecodedDay {
                    day: (2027, 1, 6),
                    slot: "B".into(),
                    exception: true,
                    assignment_changed: false,
                },
            ],
            latest: Some(DecodedLatest {
                sequence: 1,
                base_revision: 1,
                state: "accepted".into(),
                first: (2027, 1, 5),
                last: (2027, 1, 6),
                slot: "B".into(),
                proposer: "A".into(),
            }),
        }
    }
    fn r() -> ProposalRef {
        ProposalRef {
            base: PlanRevision {
                scope: S,
                revision: 1,
            },
            sequence: 1,
        }
    }
    fn receipt() -> DecodedReceipt {
        DecodedReceipt {
            scope: S,
            sequence: 1,
            base_revision: 1,
            agreed_revision: 2,
            state: "accepted".into(),
            proposer: "A".into(),
            resolver: Some("B".into()),
            resolved_at_micros: 1_800_000_000_000_000,
        }
    }
    #[test]
    fn calendar_valid() {
        let v = decode_calendar(query(), Some(raw())).unwrap();
        assert_eq!(v.revision.revision, 2);
        assert_eq!(v.days[0].slot, CareSlot::B);
    }
    #[test]
    fn wrong_scope() {
        let mut x = raw();
        x.scope.child = 4;
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn day_sequence() {
        let mut x = raw();
        x.days[1].day = (2027, 1, 5);
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn wrong_count() {
        let mut x = raw();
        x.days.pop();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn marker_mismatch() {
        let mut x = raw();
        x.days[1].assignment_changed = true;
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn invalid_slot_and_day() {
        let mut x = raw();
        x.days[0].slot = "C".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
        let mut x = raw();
        x.days[0].day = (2027, 2, 29);
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn latest_must_match_revision() {
        let mut x = raw();
        x.latest.as_mut().unwrap().state = "pending".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn accepted_exception_must_match_days() {
        let mut x = raw();
        x.days[0].exception = false;
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn no_latest_at_revision_two() {
        let mut x = raw();
        x.latest = None;
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn empty_initial_schedule() {
        let mut x = raw();
        x.revision = 1;
        x.latest = None;
        for d in &mut x.days {
            d.exception = false;
        }
        assert!(decode_calendar(query(), Some(x)).is_ok());
    }
    #[test]
    fn pending_exception_must_not_affect_calendar() {
        let mut x = raw();
        x.revision = 1;
        x.latest.as_mut().unwrap().state = "pending".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn nonaccepted_range_cannot_overlap_agreed_exception() {
        let mut x = raw();
        let p = x.latest.as_mut().unwrap();
        p.sequence = 2;
        p.base_revision = 2;
        p.state = "declined".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn invalid_window() {
        let mut q = query();
        q.last = q.first.checked_add_days(366).unwrap();
        assert_eq!(decode_calendar(q, None), Err(StorageError::InvalidRequest));
    }
    #[test]
    fn unavailable_uniform() {
        assert_eq!(
            decode_calendar(query(), None),
            Err(StorageError::Unavailable)
        );
        assert_eq!(decode_receipt(r(), None), Err(StorageError::Unavailable));
    }
    #[test]
    fn accepted_receipt() {
        assert_eq!(
            decode_receipt(r(), Some(receipt()))
                .unwrap()
                .agreed
                .revision,
            2
        );
    }
    #[test]
    fn wrong_receipt_reference() {
        let mut x = receipt();
        x.sequence = 2;
        assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
    }
    #[test]
    fn self_approval_receipt_invalid() {
        let mut x = receipt();
        x.resolver = Some("A".into());
        assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
    }
    #[test]
    fn cancelled_requires_no_resolver() {
        let mut x = receipt();
        x.state = "cancelled".into();
        x.agreed_revision = 1;
        assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
        let mut x = receipt();
        x.state = "cancelled".into();
        x.agreed_revision = 1;
        x.resolver = None;
        assert!(decode_receipt(r(), Some(x)).is_ok());
    }
    #[test]
    fn pending_not_terminal() {
        let mut x = receipt();
        x.state = "pending".into();
        x.agreed_revision = 1;
        assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
    }
    #[test]
    fn invalid_timestamp() {
        let mut x = receipt();
        x.resolved_at_micros = i64::MAX;
        assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
    }
    #[derive(Default)]
    struct Fake {
        calls: usize,
        fail: bool,
        result: Option<i64>,
    }
    impl ParentingPort for Fake {
        fn calendar(&mut self, _: CalendarQuery) -> Result<Option<DecodedCalendar>, PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                Ok(Some(raw()))
            }
        }
        fn receipt(&mut self, _: ProposalRef) -> Result<Option<DecodedReceipt>, PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                Ok(Some(receipt()))
            }
        }
        fn propose(
            &mut self,
            _: PlanRevision,
            _: ScheduleException,
        ) -> Result<Option<i64>, PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                Ok(self.result)
            }
        }
        fn resolve(&mut self, _: ProposalRef, _: Resolution) -> Result<Option<i64>, PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                Ok(self.result)
            }
        }
    }
    fn ex() -> ScheduleException {
        ScheduleException {
            first: day1(5),
            last: day1(6),
            slot: CareSlot::B,
        }
    }
    #[test]
    fn invalid_request_no_dispatch() {
        let mut f = Fake::default();
        let mut q = query();
        q.scope.child = 0;
        assert_eq!(
            ValidatedParenting::new(&mut f).calendar(q),
            Err(StorageError::InvalidRequest)
        );
        assert_eq!(f.calls, 0);
    }
    #[test]
    fn malformed_mutation_uncertain_no_retry() {
        let mut f = Fake {
            result: Some(1),
            ..Fake::default()
        };
        assert_eq!(
            ValidatedParenting::new(&mut f).resolve(r(), Resolution::Accept),
            Err(StorageError::UncertainWrite)
        );
        assert_eq!(f.calls, 1);
    }
    #[test]
    fn failed_mutation_uncertain_no_retry() {
        let mut f = Fake {
            fail: true,
            ..Fake::default()
        };
        assert_eq!(
            ValidatedParenting::new(&mut f).propose(r().base, ex()),
            Err(StorageError::UncertainWrite)
        );
        assert_eq!(f.calls, 1);
    }
    #[test]
    fn failed_read_not_uncertain() {
        let mut f = Fake {
            fail: true,
            ..Fake::default()
        };
        assert_eq!(
            ValidatedParenting::new(&mut f).receipt(r()),
            Err(StorageError::BackendUnavailable)
        );
        assert_eq!(f.calls, 1);
    }
    #[test]
    fn valid_mutation_results() {
        let mut f = Fake {
            result: Some(1),
            ..Fake::default()
        };
        assert_eq!(
            ValidatedParenting::new(&mut f).propose(r().base, ex()),
            Ok(r())
        );
        f.result = Some(2);
        assert_eq!(
            ValidatedParenting::new(&mut f)
                .resolve(r(), Resolution::Accept)
                .unwrap()
                .revision,
            2
        );
        assert_eq!(f.calls, 2);
    }
    #[test]
    fn sql_null_is_unavailable_not_conflict() {
        let mut f = Fake::default();
        assert_eq!(
            ValidatedParenting::new(&mut f).resolve(r(), Resolution::Accept),
            Err(StorageError::Unavailable)
        );
        assert_eq!(f.calls, 1);
    }
}
