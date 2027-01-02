// SPDX-License-Identifier: AGPL-3.0-or-later
//! Driver-neutral parenting storage response validation. Not authentication,
//! JSON parsing, SQL execution, a connection pool, or a production driver.
use crate::parenting_plan::{PlanRevision, PlanScope, ProposalRef, Resolution};
use crate::parenting_schedule::{CareSlot, CivilDay, ProjectedDay, ScheduleException};
use crate::storage_bridge::PortFailure;

pub const MAX_REVISION: u64 = 129;
pub const MAX_SEQUENCE: u64 = 256;
/// Largest epoch or version the database accepts; exact in JSON numbers too.
pub const MAX_STAMP: u64 = 9_007_199_254_740_991;
const MAX_EPOCH_MICROS: i64 = 253_402_300_799_999_999;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageError {
    InvalidRequest,
    Unavailable,
    InvalidResponse,
    BackendUnavailable,
    /// A mutation was dispatched but its outcome cannot safely be asserted.
    UncertainWrite,
    /// Storage answered from an older authority state than already witnessed.
    /// The answer is discarded. Stop and let an operator start a new epoch.
    AuthorityRolledBack,
    /// A mutation needs a witnessed state first. Read the calendar or receipt.
    WitnessRequired,
}
/// Position of one plan's authority state. Ordered by epoch, then version.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct AuthorityStamp {
    epoch: u64,
    version: u64,
}
impl AuthorityStamp {
    pub fn new(epoch: u64, version: u64) -> Option<Self> {
        let valid = 1..=MAX_STAMP;
        (valid.contains(&epoch) && valid.contains(&version)).then_some(Self { epoch, version })
    }
    pub fn epoch(self) -> u64 {
        self.epoch
    }
    pub fn version(self) -> u64 {
        self.version
    }
    fn decode(epoch: i64, version: i64) -> Result<Self, StorageError> {
        u64::try_from(epoch)
            .ok()
            .zip(u64::try_from(version).ok())
            .and_then(|(e, v)| Self::new(e, v))
            .ok_or(StorageError::InvalidResponse)
    }
}
/// Highest authority state that the trusted service has seen for one plan. A
/// database cannot notice that its own disk was reverted, so the caller must
/// keep this value durably OUTSIDE that database and its backups. It is not
/// authentication and it does not replace the database's own epoch checks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AuthorityWitness {
    scope: PlanScope,
    highest: Option<AuthorityStamp>,
}
impl AuthorityWitness {
    /// No earlier state is known: the first valid answer is trusted. Use only
    /// for a newly enrolled plan, never after losing a stored witness.
    pub fn first_contact(scope: PlanScope) -> Self {
        Self {
            scope,
            highest: None,
        }
    }
    pub fn resume(scope: PlanScope, highest: AuthorityStamp) -> Self {
        Self {
            scope,
            highest: Some(highest),
        }
    }
    /// The value to store durably after each successful call.
    pub fn highest(&self) -> Option<AuthorityStamp> {
        self.highest
    }
    fn observe(&mut self, seen: AuthorityStamp) -> Result<(), StorageError> {
        if self.highest.is_some_and(|known| seen < known) {
            return Err(StorageError::AuthorityRolledBack);
        }
        self.highest = Some(seen);
        Ok(())
    }
    /// A committed decision raises the version by at least one, so a database
    /// that later forgets this decision is recognized.
    fn decided(&mut self, before: AuthorityStamp) {
        self.highest = AuthorityStamp::new(before.epoch, before.version + 1).or(self.highest);
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestState {
    Pending,
    Accepted,
    Declined,
    Withdrawn,
    Expired,
    /// Access changed or a new epoch started.
    Cancelled,
    /// The other parent's request for some of the same days was accepted.
    Superseded,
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
            "superseded" => Ok(Self::Superseded),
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
        && (1..=MAX_SEQUENCE).contains(&r.sequence)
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
pub struct DecodedRequest {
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
    pub epoch: i64,
    pub authority_version: i64,
    pub revision: i64,
    pub days: Vec<DecodedDay>,
    /// The newest request of each parent who ever sent one, newest first.
    pub requests: Vec<DecodedRequest>,
}
#[derive(Debug, Eq, PartialEq)]
pub struct ParentRequest {
    pub reference: ProposalRef,
    pub state: RequestState,
    pub exception: ScheduleException,
    pub proposer: CareSlot,
}
#[derive(Debug, Eq, PartialEq)]
pub struct Calendar {
    pub stamp: AuthorityStamp,
    pub revision: PlanRevision,
    pub days: Vec<ProjectedDay>,
    /// The newest request of each parent who ever sent one, newest first.
    pub requests: Vec<ParentRequest>,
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
    let stamp = AuthorityStamp::decode(raw.epoch, raw.authority_version)?;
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
    if raw.requests.len() > 2 {
        return Err(bad);
    }
    let mut requests: Vec<ParentRequest> = Vec::with_capacity(raw.requests.len());
    for p in raw.requests {
        let r = reference(raw.scope, p.base_revision, p.sequence)?;
        let state = RequestState::decode(&p.state)?;
        let proposer = slot(&p.proposer)?;
        let exception = ScheduleException {
            first: day(p.first)?,
            last: day(p.last)?,
            slot: slot(&p.slot)?,
        };
        let base = r.base.revision;
        if exception.first > exception.last
            || (state == RequestState::Pending && base != revision)
            || requests
                .last()
                .is_some_and(|q| q.proposer == proposer || q.reference.sequence <= r.sequence)
        {
            return Err(bad);
        }
        // Agreed exceptions are never changed and never overlap. Days of a
        // request can be agreed otherwise only after its own base revision.
        let wrong = |d: &&ProjectedDay| match state {
            RequestState::Accepted => !d.exception || d.slot != exception.slot,
            _ => base == revision && d.exception,
        };
        if days
            .iter()
            .filter(|d| (exception.first..=exception.last).contains(&d.day))
            .any(|d| wrong(&d))
        {
            return Err(bad);
        }
        requests.push(ParentRequest {
            reference: r,
            state,
            exception,
            proposer,
        });
    }
    // Every revision after the first comes from a yes, and the parent who got
    // it has that request, or a later one, in this list.
    let reached = requests
        .iter()
        .map(|r| r.state.resulting_revision(r.reference.base.revision))
        .max()
        .unwrap_or(1);
    if reached != revision || (revision == 1 && days.iter().any(|d| d.exception)) {
        return Err(bad);
    }
    Ok(Calendar {
        stamp,
        revision: PlanRevision {
            scope: raw.scope,
            revision,
        },
        days,
        requests,
    })
}

pub struct DecodedReceipt {
    pub scope: PlanScope,
    pub epoch: i64,
    pub authority_version: i64,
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
    pub stamp: AuthorityStamp,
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
    let stamp = AuthorityStamp::decode(raw.epoch, raw.authority_version)?;
    let r = reference(raw.scope, raw.base_revision, raw.sequence)?;
    let state = RequestState::decode(&raw.state)?;
    let proposer = slot(&raw.proposer)?;
    let resolver = raw.resolver.as_deref().map(slot).transpose()?;
    let agreed = state.resulting_revision(r.base.revision);
    let roles_ok = match state {
        RequestState::Pending => false,
        RequestState::Cancelled | RequestState::Superseded => resolver.is_none(),
        RequestState::Accepted | RequestState::Declined => resolver.is_some_and(|s| s != proposer),
        RequestState::Withdrawn => resolver == Some(proposer),
        RequestState::Expired => resolver.is_some(),
    };
    // An open request moves to a newer revision when another one is accepted.
    if r.base.scope != expected.base.scope
        || r.sequence != expected.sequence
        || r.base.revision < expected.base.revision
        || raw.agreed_revision != agreed as i64
        || !roles_ok
        || !(0..=MAX_EPOCH_MICROS).contains(&raw.resolved_at_micros)
    {
        return Err(bad);
    }
    Ok(TerminalReceipt {
        stamp,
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
/// success only after commit. It must never retry mutations automatically. The
/// witnessed stamp goes to the database as a precondition of every mutation.
pub trait ParentingPort {
    fn calendar(&mut self, query: CalendarQuery) -> Result<Option<DecodedCalendar>, PortFailure>;
    fn receipt(&mut self, reference: ProposalRef) -> Result<Option<DecodedReceipt>, PortFailure>;
    fn propose(
        &mut self,
        base: PlanRevision,
        exception: ScheduleException,
        witnessed: AuthorityStamp,
    ) -> Result<Option<i64>, PortFailure>;
    fn resolve(
        &mut self,
        reference: ProposalRef,
        decision: Resolution,
        witnessed: AuthorityStamp,
    ) -> Result<Option<i64>, PortFailure>;
}
pub struct ValidatedParenting<'a, P> {
    port: &'a mut P,
    witness: &'a mut AuthorityWitness,
}
impl<'a, P: ParentingPort> ValidatedParenting<'a, P> {
    pub fn new(port: &'a mut P, witness: &'a mut AuthorityWitness) -> Self {
        Self { port, witness }
    }
    fn witnesses(&self, scope: PlanScope) -> Result<(), StorageError> {
        if valid_scope(scope) && self.witness.scope == scope {
            Ok(())
        } else {
            Err(StorageError::InvalidRequest)
        }
    }
    fn precondition(&self, scope: PlanScope) -> Result<AuthorityStamp, StorageError> {
        self.witnesses(scope)?;
        self.witness.highest.ok_or(StorageError::WitnessRequired)
    }
    pub fn calendar(&mut self, query: CalendarQuery) -> Result<Calendar, StorageError> {
        query.count()?;
        self.witnesses(query.scope)?;
        let calendar = decode_calendar(
            query,
            self.port
                .calendar(query)
                .map_err(|_| StorageError::BackendUnavailable)?,
        )?;
        self.witness.observe(calendar.stamp)?;
        Ok(calendar)
    }
    pub fn receipt(&mut self, reference: ProposalRef) -> Result<TerminalReceipt, StorageError> {
        if !valid_ref(reference) {
            return Err(StorageError::InvalidRequest);
        }
        self.witnesses(reference.base.scope)?;
        let receipt = decode_receipt(
            reference,
            self.port
                .receipt(reference)
                .map_err(|_| StorageError::BackendUnavailable)?,
        )?;
        self.witness.observe(receipt.stamp)?;
        Ok(receipt)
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
        let witnessed = self.precondition(base.scope)?;
        let sequence = self
            .port
            .propose(base, exception, witnessed)
            .map_err(|_| StorageError::UncertainWrite)?
            .ok_or(StorageError::Unavailable)?;
        let created = reference(base.scope, base.revision as i64, sequence)
            .map_err(|_| StorageError::UncertainWrite)?;
        self.witness.decided(witnessed);
        Ok(created)
    }
    pub fn resolve(
        &mut self,
        reference: ProposalRef,
        decision: Resolution,
    ) -> Result<PlanRevision, StorageError> {
        if !valid_ref(reference) {
            return Err(StorageError::InvalidRequest);
        }
        let witnessed = self.precondition(reference.base.scope)?;
        let actual = self
            .port
            .resolve(reference, decision, witnessed)
            .map_err(|_| StorageError::UncertainWrite)?
            .ok_or(StorageError::Unavailable)?;
        let expected = reference.base.revision + u64::from(decision == Resolution::Accept);
        if actual != expected as i64 {
            return Err(StorageError::UncertainWrite);
        }
        self.witness.decided(witnessed);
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
            epoch: 3,
            authority_version: 7,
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
            requests: vec![DecodedRequest {
                sequence: 1,
                base_revision: 1,
                state: "accepted".into(),
                first: (2027, 1, 5),
                last: (2027, 1, 6),
                slot: "B".into(),
                proposer: "A".into(),
            }],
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
            epoch: 3,
            authority_version: 7,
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
    fn requests_must_match_revision() {
        let mut x = raw();
        x.requests[0].state = "pending".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn accepted_exception_must_match_days() {
        let mut x = raw();
        x.days[0].exception = false;
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn no_request_at_revision_two() {
        let mut x = raw();
        x.requests.clear();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn empty_initial_schedule() {
        let mut x = raw();
        x.revision = 1;
        x.requests.clear();
        for d in &mut x.days {
            d.exception = false;
        }
        assert!(decode_calendar(query(), Some(x)).is_ok());
    }
    #[test]
    fn pending_exception_must_not_affect_calendar() {
        let mut x = raw();
        x.revision = 1;
        x.requests[0].state = "pending".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    #[test]
    fn nonaccepted_range_cannot_overlap_agreed_exception() {
        let mut x = raw();
        let p = &mut x.requests[0];
        p.sequence = 2;
        p.base_revision = 2;
        p.state = "declined".into();
        assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
    }
    /// The second parent's request next to the accepted one in `raw`.
    fn second(state: &str, base: i64, first: u8, last: u8) -> DecodedCalendar {
        let mut x = raw();
        x.requests.insert(
            0,
            DecodedRequest {
                sequence: 2,
                base_revision: base,
                state: state.into(),
                first: (2027, 1, first),
                last: (2027, 1, last),
                slot: "B".into(),
                proposer: "B".into(),
            },
        );
        x
    }
    #[test]
    fn each_parent_has_a_request() {
        for x in [
            second("pending", 2, 7, 8),
            second("superseded", 1, 6, 8),
            second("declined", 1, 6, 8),
            second("withdrawn", 2, 7, 8),
        ] {
            let c = decode_calendar(query(), Some(x)).unwrap();
            assert_eq!(c.requests.len(), 2);
            assert_eq!(
                c.requests.iter().map(|r| r.proposer).collect::<Vec<_>>(),
                [CareSlot::B, CareSlot::A]
            );
        }
    }
    #[test]
    fn impossible_pairs_of_requests() {
        // Open, but for an older plan or for days that are agreed already.
        let mut wrong = vec![second("pending", 1, 7, 8), second("pending", 2, 6, 8)];
        // Two accepted requests need revision three.
        wrong.push(second("accepted", 2, 7, 8));
        let mut same = second("pending", 2, 7, 8);
        same.requests[0].proposer = "A".into();
        wrong.push(same);
        let mut order = second("pending", 2, 7, 8);
        order.requests.reverse();
        wrong.push(order);
        let mut three = second("pending", 2, 7, 8);
        three.requests.extend(second("pending", 1, 9, 9).requests);
        let [a, b, c, _] = &mut three.requests[..] else {
            panic!()
        };
        (a.sequence, b.sequence, c.sequence) = (4, 3, 2);
        c.state = "declined".into();
        three.requests.pop();
        wrong.push(three);
        let mut nothing_agreed = second("pending", 1, 7, 8);
        nothing_agreed.revision = 2;
        nothing_agreed.requests.pop();
        wrong.push(nothing_agreed);
        for (n, x) in wrong.into_iter().enumerate() {
            assert_eq!(decode_calendar(query(), Some(x)), Err(BAD), "case {n}");
        }
    }
    #[test]
    fn receipt_of_a_request_that_moved_on() {
        let moved = |base, agreed| {
            let mut x = receipt();
            (x.base_revision, x.agreed_revision) = (base, agreed);
            decode_receipt(r(), Some(x)).map(|v| v.agreed.revision)
        };
        assert_eq!(moved(2, 3), Ok(3));
        let mut later = r();
        later.base.revision = 2;
        assert_eq!(decode_receipt(later, Some(receipt())), Err(BAD));
        let mut x = receipt();
        x.state = "superseded".into();
        x.agreed_revision = 1;
        assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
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
        let mut x = receipt();
        x.state = "superseded".into();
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
        stamp: Option<(i64, i64)>,
        sent: Option<AuthorityStamp>,
    }
    fn stamp(epoch: u64, version: u64) -> AuthorityStamp {
        AuthorityStamp::new(epoch, version).unwrap()
    }
    fn known() -> AuthorityWitness {
        AuthorityWitness::resume(S, stamp(3, 7))
    }
    impl ParentingPort for Fake {
        fn calendar(&mut self, _: CalendarQuery) -> Result<Option<DecodedCalendar>, PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                let mut x = raw();
                (x.epoch, x.authority_version) = self.stamp.unwrap_or((3, 7));
                Ok(Some(x))
            }
        }
        fn receipt(&mut self, _: ProposalRef) -> Result<Option<DecodedReceipt>, PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                let mut x = receipt();
                (x.epoch, x.authority_version) = self.stamp.unwrap_or((3, 7));
                Ok(Some(x))
            }
        }
        fn propose(
            &mut self,
            _: PlanRevision,
            _: ScheduleException,
            witnessed: AuthorityStamp,
        ) -> Result<Option<i64>, PortFailure> {
            self.calls += 1;
            self.sent = Some(witnessed);
            if self.fail {
                Err(PortFailure)
            } else {
                Ok(self.result)
            }
        }
        fn resolve(
            &mut self,
            _: ProposalRef,
            _: Resolution,
            witnessed: AuthorityStamp,
        ) -> Result<Option<i64>, PortFailure> {
            self.calls += 1;
            self.sent = Some(witnessed);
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
            ValidatedParenting::new(&mut f, &mut known()).calendar(q),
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
            ValidatedParenting::new(&mut f, &mut known()).resolve(r(), Resolution::Accept),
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
            ValidatedParenting::new(&mut f, &mut known()).propose(r().base, ex()),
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
            ValidatedParenting::new(&mut f, &mut known()).receipt(r()),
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
            ValidatedParenting::new(&mut f, &mut known()).propose(r().base, ex()),
            Ok(r())
        );
        f.result = Some(2);
        assert_eq!(
            ValidatedParenting::new(&mut f, &mut known())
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
            ValidatedParenting::new(&mut f, &mut known()).resolve(r(), Resolution::Accept),
            Err(StorageError::Unavailable)
        );
        assert_eq!(f.calls, 1);
    }
    #[test]
    fn stamp_bounds() {
        assert!(AuthorityStamp::new(0, 1).is_none());
        assert!(AuthorityStamp::new(1, 0).is_none());
        assert!(AuthorityStamp::new(MAX_STAMP + 1, 1).is_none());
        assert!(AuthorityStamp::new(MAX_STAMP, MAX_STAMP).is_some());
        // The epoch outranks any version inside an older epoch.
        assert!(stamp(2, 1) > stamp(1, MAX_STAMP));
        for (epoch, version) in [(0, 1), (-1, 1), (1, 0), (1, -1), (i64::MAX, 1)] {
            let mut x = raw();
            (x.epoch, x.authority_version) = (epoch, version);
            assert_eq!(decode_calendar(query(), Some(x)), Err(BAD));
            let mut x = receipt();
            (x.epoch, x.authority_version) = (epoch, version);
            assert_eq!(decode_receipt(r(), Some(x)), Err(BAD));
        }
    }
    #[test]
    fn older_answers_are_discarded_and_not_learned() {
        for old in [(3, 6), (2, 7), (2, 9_000)] {
            let mut f = Fake {
                stamp: Some(old),
                ..Fake::default()
            };
            let mut w = known();
            let mut v = ValidatedParenting::new(&mut f, &mut w);
            assert_eq!(v.calendar(query()), Err(StorageError::AuthorityRolledBack));
            assert_eq!(v.receipt(r()), Err(StorageError::AuthorityRolledBack));
            assert_eq!(w, known());
        }
    }
    #[test]
    fn newer_answers_raise_the_witness() {
        for new in [(3, 7), (3, 8), (4, 1)] {
            let mut f = Fake {
                stamp: Some(new),
                ..Fake::default()
            };
            let mut w = known();
            let seen = ValidatedParenting::new(&mut f, &mut w)
                .calendar(query())
                .unwrap()
                .stamp;
            assert_eq!(seen, stamp(new.0 as u64, new.1 as u64));
            assert_eq!(w.highest(), Some(seen));
        }
    }
    #[test]
    fn invalid_answer_does_not_raise_the_witness() {
        let mut f = Fake {
            stamp: Some((9, 0)),
            ..Fake::default()
        };
        let mut w = known();
        assert_eq!(
            ValidatedParenting::new(&mut f, &mut w).calendar(query()),
            Err(BAD)
        );
        assert_eq!(w, known());
    }
    #[test]
    fn mutation_needs_a_witnessed_state_first() {
        let mut f = Fake {
            result: Some(1),
            ..Fake::default()
        };
        let mut w = AuthorityWitness::first_contact(S);
        let mut v = ValidatedParenting::new(&mut f, &mut w);
        assert_eq!(
            v.propose(r().base, ex()),
            Err(StorageError::WitnessRequired)
        );
        assert_eq!(
            v.resolve(r(), Resolution::Accept),
            Err(StorageError::WitnessRequired)
        );
        v.calendar(query()).unwrap();
        assert_eq!(v.propose(r().base, ex()), Ok(r()));
        assert_eq!((f.calls, f.sent), (2, Some(stamp(3, 7))));
        assert_eq!(w.highest(), Some(stamp(3, 8)));
    }
    #[test]
    fn forgotten_decision_is_recognized() {
        let mut f = Fake {
            result: Some(2),
            ..Fake::default()
        };
        let mut w = known();
        let mut v = ValidatedParenting::new(&mut f, &mut w);
        v.resolve(r(), Resolution::Accept).unwrap();
        // The disk is reverted to just before the committed decision.
        assert_eq!(v.calendar(query()), Err(StorageError::AuthorityRolledBack));
    }
    #[test]
    fn failed_or_refused_mutation_leaves_the_witness() {
        for (fail, result) in [(true, None), (false, None), (false, Some(99))] {
            let mut f = Fake {
                fail,
                result,
                ..Fake::default()
            };
            let mut w = known();
            assert!(ValidatedParenting::new(&mut f, &mut w)
                .resolve(r(), Resolution::Accept)
                .is_err());
            assert_eq!(w, known());
        }
    }
    #[test]
    fn witness_of_another_plan_is_not_used() {
        let mut other = S;
        other.plan = 9;
        let mut w = AuthorityWitness::resume(other, stamp(3, 7));
        let mut f = Fake::default();
        let mut v = ValidatedParenting::new(&mut f, &mut w);
        let bad = StorageError::InvalidRequest;
        assert_eq!(v.calendar(query()), Err(bad));
        assert_eq!(v.receipt(r()), Err(bad));
        assert_eq!(v.propose(r().base, ex()), Err(bad));
        assert_eq!(v.resolve(r(), Resolution::Accept), Err(bad));
        assert_eq!(f.calls, 0);
    }
    #[test]
    fn exhausted_version_keeps_the_witness() {
        let mut w = AuthorityWitness::resume(S, stamp(3, MAX_STAMP));
        w.decided(stamp(3, MAX_STAMP));
        assert_eq!(w.highest(), Some(stamp(3, MAX_STAMP)));
    }
}
