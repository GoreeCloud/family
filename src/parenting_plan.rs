// SPDX-License-Identifier: AGPL-3.0-or-later
//! Synthetic, single-child agreed-plan lifecycle. Not an authentication boundary.
//! A future trusted adapter must resolve the current participant slot and scope.
use crate::parenting_schedule::{
    CareSlot, CivilDay, ParentingSchedule, ProjectedDay, ScheduleError, ScheduleException,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PlanScope {
    pub household: u128,
    pub child: u128,
    pub plan: u128,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlanRevision {
    pub scope: PlanScope,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProposalRef {
    pub base: PlanRevision,
    pub sequence: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resolution {
    Accept,
    Decline,
    Withdraw,
    Expire,
}

/// How a request ended. Nobody chooses `Superseded`: it follows from a yes to
/// the other parent's request for some of the same days.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Accepted,
    Declined,
    Withdrawn,
    Expired,
    Superseded,
}
impl From<Resolution> for Outcome {
    fn from(r: Resolution) -> Self {
        match r {
            Resolution::Accept => Self::Accepted,
            Resolution::Decline => Self::Declined,
            Resolution::Withdraw => Self::Withdrawn,
            Resolution::Expire => Self::Expired,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub proposal: ProposalRef,
    pub proposer: CareSlot,
    pub outcome: Outcome,
    pub agreed: PlanRevision,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlanError {
    InvalidScope,
    StaleRevision,
    PendingExists,
    NoMatchingProposal,
    WrongParticipant,
    NotFuture,
    Expired,
    NotExpired,
    ClockRegression,
    Exhausted,
    InvalidSchedule(ScheduleError),
}

struct Pending {
    reference: ProposalRef,
    exception: ScheduleException,
    candidate: ParentingSchedule,
}

/// One place for each parent.
fn place(slot: CareSlot) -> usize {
    match slot {
        CareSlot::A => 0,
        CareSlot::B => 1,
    }
}
fn other(slot: CareSlot) -> CareSlot {
    match slot {
        CareSlot::A => CareSlot::B,
        CareSlot::B => CareSlot::A,
    }
}

pub struct AgreedPlan {
    current: PlanRevision,
    agreed: ParentingSchedule,
    /// At most one open request for each parent.
    pending: [Option<Pending>; 2],
    /// How each parent's latest finished request ended.
    receipts: [Option<Receipt>; 2],
    sequence: u64,
    last_day: CivilDay,
}

impl AgreedPlan {
    /// All inputs are synthetic fixtures, including the initial agreed plan.
    pub fn new(
        scope: PlanScope,
        agreed: ParentingSchedule,
        today: CivilDay,
    ) -> Result<Self, PlanError> {
        if scope.household == 0 || scope.child == 0 || scope.plan == 0 {
            return Err(PlanError::InvalidScope);
        }
        Ok(Self {
            current: PlanRevision { scope, revision: 1 },
            agreed,
            pending: [None, None],
            receipts: [None, None],
            sequence: 0,
            last_day: today,
        })
    }

    pub fn revision(&self) -> PlanRevision {
        self.current
    }

    /// The open request of this parent.
    pub fn pending(&self, proposer: CareSlot) -> Option<(ProposalRef, ScheduleException)> {
        self.pending[place(proposer)]
            .as_ref()
            .map(|p| (p.reference, p.exception))
    }

    /// How this parent's latest finished request ended.
    pub fn receipt(&self, proposer: CareSlot) -> Option<Receipt> {
        self.receipts[place(proposer)]
    }

    pub fn project(
        &self,
        expected: PlanRevision,
        first: CivilDay,
        last: CivilDay,
    ) -> Result<Vec<ProjectedDay>, PlanError> {
        if expected != self.current {
            return Err(PlanError::StaleRevision);
        }
        self.agreed
            .project(first, last)
            .map_err(PlanError::InvalidSchedule)
    }

    /// The actor and today are trusted fixture inputs, not client claims.
    /// An exception may only add a nonoverlapping future interval.
    pub fn propose(
        &mut self,
        expected: PlanRevision,
        actor: CareSlot,
        today: CivilDay,
        exception: ScheduleException,
    ) -> Result<ProposalRef, PlanError> {
        if expected != self.current {
            return Err(PlanError::StaleRevision);
        }
        if today < self.last_day {
            return Err(PlanError::ClockRegression);
        }
        self.last_day = today;
        if self.pending[place(actor)].is_some() {
            return Err(PlanError::PendingExists);
        }
        if exception.first <= today {
            return Err(PlanError::NotFuture);
        }
        let candidate = self
            .agreed
            .with_exception(exception)
            .map_err(PlanError::InvalidSchedule)?;
        let sequence = self.sequence.checked_add(1).ok_or(PlanError::Exhausted)?;
        let reference = ProposalRef {
            base: self.current,
            sequence,
        };
        self.sequence = sequence;
        self.pending[place(actor)] = Some(Pending {
            reference,
            exception,
            candidate,
        });
        Ok(reference)
    }

    /// No implicit approval. After a yes, the other parent's open request ends if
    /// both are for some of the same days. Otherwise it stays open and moves to
    /// the new revision, with a new reference: whoever answers it has to have
    /// seen the changed plan. Rejection preserves plan and proposal,
    /// but advances the trusted date watermark for matching requests. Expiry is
    /// explicit; accepting on or after the first affected day is prohibited.
    pub fn resolve(
        &mut self,
        reference: ProposalRef,
        actor: CareSlot,
        today: CivilDay,
        action: Resolution,
    ) -> Result<Receipt, PlanError> {
        if reference.base != self.current {
            return Err(PlanError::StaleRevision);
        }
        if today < self.last_day {
            return Err(PlanError::ClockRegression);
        }
        let (proposer, p) = [CareSlot::A, CareSlot::B]
            .into_iter()
            .find_map(|slot| {
                let p = self.pending[place(slot)].as_ref()?;
                (p.reference == reference).then_some((slot, p))
            })
            .ok_or(PlanError::NoMatchingProposal)?;
        self.last_day = today;
        match action {
            Resolution::Expire if today < p.exception.first => return Err(PlanError::NotExpired),
            Resolution::Expire => {}
            _ if today >= p.exception.first => return Err(PlanError::Expired),
            Resolution::Accept | Resolution::Decline if actor == proposer => {
                return Err(PlanError::WrongParticipant)
            }
            Resolution::Withdraw if actor != proposer => return Err(PlanError::WrongParticipant),
            _ => {}
        }
        let revision = if action == Resolution::Accept {
            self.current
                .revision
                .checked_add(1)
                .ok_or(PlanError::Exhausted)?
        } else {
            self.current.revision
        };
        let p = self.pending[place(proposer)]
            .take()
            .expect("validated pending proposal");
        self.current.revision = revision;
        if action == Resolution::Accept {
            self.agreed = p.candidate;
            self.move_or_end(other(proposer));
        }
        let receipt = Receipt {
            proposal: reference,
            proposer,
            outcome: action.into(),
            agreed: self.current,
        };
        self.receipts[place(proposer)] = Some(receipt);
        Ok(receipt)
    }
    fn move_or_end(&mut self, slot: CareSlot) {
        let Some(mut p) = self.pending[place(slot)].take() else {
            return;
        };
        // Refused when a day is agreed already, or when the plan is full.
        if let Ok(candidate) = self.agreed.with_exception(p.exception) {
            p.reference.base = self.current;
            p.candidate = candidate;
            self.pending[place(slot)] = Some(p);
        } else {
            self.receipts[place(slot)] = Some(Receipt {
                proposal: p.reference,
                proposer: slot,
                outcome: Outcome::Superseded,
                agreed: self.current,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CareSlot::{A, B};
    fn day(n: u8) -> CivilDay {
        CivilDay::from_ymd(2027, 1, n).unwrap()
    }
    fn scope() -> PlanScope {
        PlanScope {
            household: 1,
            child: 2,
            plan: 3,
        }
    }
    fn schedule() -> ParentingSchedule {
        ParentingSchedule::new(day(1), vec![A], vec![]).unwrap()
    }
    fn plan() -> AgreedPlan {
        AgreedPlan::new(scope(), schedule(), day(1)).unwrap()
    }
    fn exception(first: u8, last: u8) -> ScheduleException {
        ScheduleException {
            first: day(first),
            last: day(last),
            slot: B,
        }
    }
    fn propose(p: &mut AgreedPlan) -> ProposalRef {
        p.propose(p.revision(), A, day(1), exception(5, 6)).unwrap()
    }
    fn slot(p: &AgreedPlan, n: u8) -> CareSlot {
        p.project(p.revision(), day(n), day(n)).unwrap()[0].slot
    }

    #[test]
    fn pending_does_not_change_calendar() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(slot(&p, 5), A);
        assert_eq!(p.pending(A).unwrap().0, r);
        assert_eq!(p.revision().revision, 1);
        assert_eq!(p.receipt(A), None);
    }
    #[test]
    fn acceptance_changes_only_agreed_interval() {
        let mut p = plan();
        let r = propose(&mut p);
        let receipt = p.resolve(r, B, day(2), Resolution::Accept).unwrap();
        assert_eq!(receipt.agreed.revision, 2);
        assert_eq!(slot(&p, 4), A);
        assert_eq!(slot(&p, 5), B);
        assert_eq!(slot(&p, 6), B);
        assert_eq!(slot(&p, 7), A);
        assert!(p.pending(A).is_none());
        assert_eq!(p.receipt(A), Some(receipt));
    }
    #[test]
    fn self_approval_and_self_decline_rejected() {
        let mut p = plan();
        let r = propose(&mut p);
        for a in [Resolution::Accept, Resolution::Decline] {
            assert_eq!(p.resolve(r, A, day(2), a), Err(PlanError::WrongParticipant));
        }
        assert_eq!(p.pending(A).unwrap().0, r);
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn only_proposer_can_withdraw() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(
            p.resolve(r, B, day(2), Resolution::Withdraw),
            Err(PlanError::WrongParticipant)
        );
        assert_eq!(
            p.resolve(r, A, day(2), Resolution::Withdraw)
                .unwrap()
                .agreed
                .revision,
            1
        );
        assert!(p.pending(A).is_none());
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn decline_preserves_schedule_and_revision() {
        let mut p = plan();
        let r = propose(&mut p);
        let receipt = p.resolve(r, B, day(2), Resolution::Decline).unwrap();
        assert_eq!(receipt.outcome, Outcome::Declined);
        assert_eq!(p.revision().revision, 1);
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn either_slot_can_propose() {
        let mut p = plan();
        let r = p.propose(p.revision(), B, day(1), exception(5, 6)).unwrap();
        assert_eq!(
            p.resolve(r, A, day(2), Resolution::Accept)
                .unwrap()
                .agreed
                .revision,
            2
        );
    }
    #[test]
    fn stale_revision_cannot_project_or_propose() {
        let mut p = plan();
        let r = propose(&mut p);
        p.resolve(r, B, day(2), Resolution::Accept).unwrap();
        assert_eq!(
            p.project(r.base, day(5), day(5)),
            Err(PlanError::StaleRevision)
        );
        assert_eq!(
            p.propose(r.base, A, day(2), exception(7, 8)),
            Err(PlanError::StaleRevision)
        );
    }
    #[test]
    fn scope_mismatch_rejected() {
        let mut p = plan();
        let r = propose(&mut p);
        for s in [
            PlanScope {
                household: 9,
                ..scope()
            },
            PlanScope {
                child: 9,
                ..scope()
            },
            PlanScope { plan: 9, ..scope() },
        ] {
            let wrong = PlanRevision { scope: s, ..r.base };
            assert_eq!(
                p.project(wrong, day(5), day(5)),
                Err(PlanError::StaleRevision)
            );
            assert_eq!(
                p.resolve(
                    ProposalRef { base: wrong, ..r },
                    B,
                    day(2),
                    Resolution::Accept
                ),
                Err(PlanError::StaleRevision)
            );
        }
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn invalid_zero_scope_rejected() {
        for s in [
            PlanScope {
                household: 0,
                ..scope()
            },
            PlanScope {
                child: 0,
                ..scope()
            },
            PlanScope { plan: 0, ..scope() },
        ] {
            assert!(matches!(
                AgreedPlan::new(s, schedule(), day(1)),
                Err(PlanError::InvalidScope)
            ));
        }
    }
    #[test]
    fn second_request_of_the_same_parent_rejected() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(
            p.propose(p.revision(), A, day(1), exception(7, 8)),
            Err(PlanError::PendingExists)
        );
        assert_eq!(p.pending(A).unwrap().0, r);
    }
    #[test]
    fn past_and_current_day_changes_rejected() {
        let mut p = plan();
        for n in [1, 2] {
            assert_eq!(
                p.propose(p.revision(), A, day(2), exception(n, 3)),
                Err(PlanError::NotFuture)
            );
        }
        assert!(p.pending(A).is_none());
    }
    #[test]
    fn deadline_expires_at_first_day() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(
            p.resolve(r, B, day(4), Resolution::Expire),
            Err(PlanError::NotExpired)
        );
        for a in [
            Resolution::Accept,
            Resolution::Decline,
            Resolution::Withdraw,
        ] {
            assert_eq!(p.resolve(r, B, day(5), a), Err(PlanError::Expired));
        }
        assert_eq!(
            p.resolve(r, A, day(5), Resolution::Expire)
                .unwrap()
                .agreed
                .revision,
            1
        );
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn clock_cannot_move_back_after_success() {
        let mut p = plan();
        let r = p.propose(p.revision(), A, day(3), exception(5, 6)).unwrap();
        assert_eq!(
            p.resolve(r, B, day(2), Resolution::Accept),
            Err(PlanError::ClockRegression)
        );
        p.resolve(r, B, day(4), Resolution::Decline).unwrap();
        assert_eq!(
            p.propose(p.revision(), A, day(3), exception(7, 8)),
            Err(PlanError::ClockRegression)
        );
    }
    #[test]
    fn declined_reference_never_matches_replacement() {
        let mut p = plan();
        let r = propose(&mut p);
        p.resolve(r, B, day(2), Resolution::Decline).unwrap();
        let next = p.propose(p.revision(), A, day(2), exception(7, 8)).unwrap();
        assert!(next.sequence > r.sequence);
        assert_eq!(
            p.resolve(r, B, day(2), Resolution::Accept),
            Err(PlanError::NoMatchingProposal)
        );
        assert_eq!(p.pending(A).unwrap().0, next);
    }
    #[test]
    fn accepted_reference_cannot_replay() {
        let mut p = plan();
        let r = propose(&mut p);
        p.resolve(r, B, day(2), Resolution::Accept).unwrap();
        assert_eq!(
            p.resolve(r, B, day(2), Resolution::Accept),
            Err(PlanError::StaleRevision)
        );
        assert_eq!(p.revision().revision, 2);
    }
    #[test]
    fn overlap_rejected_before_pending_is_created() {
        let mut p = plan();
        let r = propose(&mut p);
        p.resolve(r, B, day(2), Resolution::Accept).unwrap();
        assert_eq!(
            p.propose(p.revision(), A, day(2), exception(6, 8)),
            Err(PlanError::InvalidSchedule(
                ScheduleError::OverlappingExceptions
            ))
        );
        assert!(p.pending(A).is_none());
        assert_eq!(p.revision().revision, 2);
    }
    #[test]
    fn reversed_interval_rejected() {
        let mut p = plan();
        assert_eq!(
            p.propose(p.revision(), A, day(1), exception(6, 5)),
            Err(PlanError::InvalidSchedule(ScheduleError::InvalidException))
        );
        assert!(p.pending(A).is_none());
    }
    #[test]
    fn expired_observation_prevents_backdated_acceptance() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(
            p.resolve(r, B, day(5), Resolution::Accept),
            Err(PlanError::Expired)
        );
        assert_eq!(
            p.resolve(r, B, day(4), Resolution::Accept),
            Err(PlanError::ClockRegression)
        );
        assert_eq!(slot(&p, 5), A);
        assert_eq!(
            p.resolve(r, B, day(5), Resolution::Expire)
                .unwrap()
                .agreed
                .revision,
            1
        );
    }
    #[test]
    fn matching_new_request_advances_watermark_even_when_pending() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(
            p.propose(p.revision(), A, day(5), exception(7, 8)),
            Err(PlanError::PendingExists)
        );
        assert_eq!(
            p.resolve(r, B, day(4), Resolution::Accept),
            Err(PlanError::ClockRegression)
        );
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn exhaustion_fails_without_mutation() {
        let mut p = plan();
        p.sequence = u64::MAX;
        assert_eq!(
            p.propose(p.revision(), A, day(1), exception(5, 6)),
            Err(PlanError::Exhausted)
        );
        assert!(p.pending(A).is_none());
        p.sequence = 0;
        p.current.revision = u64::MAX;
        let r = propose(&mut p);
        assert_eq!(
            p.resolve(r, B, day(2), Resolution::Accept),
            Err(PlanError::Exhausted)
        );
        assert_eq!(p.pending(A).unwrap().0, r);
        assert_eq!(slot(&p, 5), A);
    }
    fn both(a: (u8, u8), b: (u8, u8)) -> (AgreedPlan, ProposalRef, ProposalRef) {
        let mut p = plan();
        let mut ask = |slot, (first, last)| {
            p.propose(p.revision(), slot, day(1), exception(first, last))
                .unwrap()
        };
        let (x, y) = (ask(A, a), ask(B, b));
        (p, x, y)
    }
    #[test]
    fn each_parent_may_have_one_open_request() {
        // Even for the same days: nothing is agreed yet.
        let (p, a, b) = both((5, 6), (6, 7));
        assert_eq!((a.sequence, b.sequence), (1, 2));
        assert_eq!(p.pending(A).unwrap(), (a, exception(5, 6)));
        assert_eq!(p.pending(B).unwrap(), (b, exception(6, 7)));
        assert_eq!((slot(&p, 5), slot(&p, 6), slot(&p, 7)), (A, A, A));
    }
    #[test]
    fn a_yes_ends_the_other_request_for_the_same_days() {
        for (a, b) in [
            ((5, 6), (6, 7)),
            ((6, 7), (5, 6)),
            ((5, 9), (6, 7)),
            ((6, 7), (5, 9)),
        ] {
            let (mut p, x, y) = both(a, b);
            let yes = p.resolve(y, A, day(2), Resolution::Accept).unwrap();
            assert_eq!((yes.outcome, yes.proposer), (Outcome::Accepted, B));
            assert_eq!(p.pending(A), None);
            let ended = p.receipt(A).unwrap();
            assert_eq!((ended.outcome, ended.proposal), (Outcome::Superseded, x));
            assert_eq!(ended.agreed, p.revision());
            assert_eq!(p.receipt(B), Some(yes));
            assert_eq!(
                p.resolve(x, B, day(2), Resolution::Accept),
                Err(PlanError::StaleRevision)
            );
            assert_eq!(p.revision().revision, 2);
        }
    }
    #[test]
    fn a_yes_keeps_the_other_request_for_other_days() {
        let (mut p, x, y) = both((5, 6), (7, 8));
        p.resolve(y, A, day(2), Resolution::Accept).unwrap();
        let (moved, days) = p.pending(A).unwrap();
        assert_eq!((moved.sequence, days), (x.sequence, exception(5, 6)));
        assert_eq!(moved.base, p.revision());
        assert_eq!(p.receipt(A), None);
        // The answer has to be for the plan as it is now.
        assert_eq!(
            p.resolve(x, B, day(2), Resolution::Accept),
            Err(PlanError::StaleRevision)
        );
        let second = p.resolve(moved, B, day(2), Resolution::Accept).unwrap();
        assert_eq!(second.agreed.revision, 3);
        // Both changes are in the plan, not only the last one.
        let days = [4, 5, 6, 7, 8, 9].map(|n| slot(&p, n));
        assert_eq!(days, [A, B, B, B, B, A]);
    }
    #[test]
    fn anything_but_a_yes_leaves_the_other_request_alone() {
        for (who, action) in [
            (A, Resolution::Decline),
            (B, Resolution::Withdraw),
            (A, Resolution::Expire),
        ] {
            let (mut p, x, y) = both((8, 9), (7, 8));
            let now = day(if action == Resolution::Expire { 7 } else { 2 });
            p.resolve(y, who, now, action).unwrap();
            assert_eq!(p.pending(A).unwrap().0, x);
            assert_eq!(p.pending(B), None);
            assert_eq!(p.receipt(A), None);
            p.resolve(x, B, now, Resolution::Accept).unwrap();
        }
    }
    #[test]
    fn nobody_answers_their_own_request_when_both_are_open() {
        let (mut p, x, y) = both((5, 6), (7, 8));
        for (reference, own) in [(x, A), (y, B)] {
            for action in [Resolution::Accept, Resolution::Decline] {
                assert_eq!(
                    p.resolve(reference, own, day(2), action),
                    Err(PlanError::WrongParticipant)
                );
            }
        }
        assert!(p.pending(A).is_some() && p.pending(B).is_some());
    }
    #[test]
    fn a_full_plan_ends_the_other_request() {
        let far = |n: i32| day(20).checked_add_days(n).unwrap();
        let many = (0..127)
            .map(|n| ScheduleException {
                first: far(2 * n),
                last: far(2 * n),
                slot: B,
            })
            .collect();
        let schedule = ParentingSchedule::new(day(1), vec![A], many).unwrap();
        let mut p = AgreedPlan::new(scope(), schedule, day(1)).unwrap();
        let x = p.propose(p.revision(), A, day(1), exception(5, 6)).unwrap();
        let y = p.propose(p.revision(), B, day(1), exception(7, 8)).unwrap();
        p.resolve(x, B, day(2), Resolution::Accept).unwrap();
        assert_eq!(p.pending(B), None);
        let ended = p.receipt(B).unwrap();
        assert_eq!((ended.outcome, ended.proposal), (Outcome::Superseded, y));
    }
}
