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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub proposal: ProposalRef,
    pub outcome: Resolution,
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
    proposer: CareSlot,
    exception: ScheduleException,
    candidate: ParentingSchedule,
}

pub struct AgreedPlan {
    current: PlanRevision,
    agreed: ParentingSchedule,
    pending: Option<Pending>,
    last_receipt: Option<Receipt>,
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
            pending: None,
            last_receipt: None,
            sequence: 0,
            last_day: today,
        })
    }

    pub fn revision(&self) -> PlanRevision {
        self.current
    }

    pub fn pending(&self) -> Option<(ProposalRef, CareSlot, ScheduleException)> {
        self.pending
            .as_ref()
            .map(|p| (p.reference, p.proposer, p.exception))
    }

    pub fn last_receipt(&self) -> Option<Receipt> {
        self.last_receipt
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
        if self.pending.is_some() {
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
        self.pending = Some(Pending {
            reference,
            proposer: actor,
            exception,
            candidate,
        });
        Ok(reference)
    }

    /// No implicit approval or rebasing. Rejection preserves plan and proposal,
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
        let p = self
            .pending
            .as_ref()
            .filter(|p| p.reference == reference)
            .ok_or(PlanError::NoMatchingProposal)?;
        self.last_day = today;
        match action {
            Resolution::Expire if today < p.exception.first => return Err(PlanError::NotExpired),
            Resolution::Expire => {}
            _ if today >= p.exception.first => return Err(PlanError::Expired),
            Resolution::Accept | Resolution::Decline if actor == p.proposer => {
                return Err(PlanError::WrongParticipant)
            }
            Resolution::Withdraw if actor != p.proposer => return Err(PlanError::WrongParticipant),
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
        let p = self.pending.take().expect("validated pending proposal");
        if action == Resolution::Accept {
            self.agreed = p.candidate;
        }
        self.current.revision = revision;
        let receipt = Receipt {
            proposal: reference,
            outcome: action,
            agreed: self.current,
        };
        self.last_receipt = Some(receipt);
        Ok(receipt)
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
        assert_eq!(p.pending().unwrap().0, r);
        assert_eq!(p.revision().revision, 1);
        assert_eq!(p.last_receipt(), None);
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
        assert!(p.pending().is_none());
        assert_eq!(p.last_receipt(), Some(receipt));
    }
    #[test]
    fn self_approval_and_self_decline_rejected() {
        let mut p = plan();
        let r = propose(&mut p);
        for a in [Resolution::Accept, Resolution::Decline] {
            assert_eq!(p.resolve(r, A, day(2), a), Err(PlanError::WrongParticipant));
        }
        assert_eq!(p.pending().unwrap().0, r);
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
        assert!(p.pending().is_none());
        assert_eq!(slot(&p, 5), A);
    }
    #[test]
    fn decline_preserves_schedule_and_revision() {
        let mut p = plan();
        let r = propose(&mut p);
        let receipt = p.resolve(r, B, day(2), Resolution::Decline).unwrap();
        assert_eq!(receipt.outcome, Resolution::Decline);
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
    fn second_pending_proposal_rejected() {
        let mut p = plan();
        let r = propose(&mut p);
        assert_eq!(
            p.propose(p.revision(), B, day(1), exception(7, 8)),
            Err(PlanError::PendingExists)
        );
        assert_eq!(p.pending().unwrap().0, r);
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
        assert!(p.pending().is_none());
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
        assert_eq!(p.pending().unwrap().0, next);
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
        assert!(p.pending().is_none());
        assert_eq!(p.revision().revision, 2);
    }
    #[test]
    fn reversed_interval_rejected() {
        let mut p = plan();
        assert_eq!(
            p.propose(p.revision(), A, day(1), exception(6, 5)),
            Err(PlanError::InvalidSchedule(ScheduleError::InvalidException))
        );
        assert!(p.pending().is_none());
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
            p.propose(p.revision(), B, day(5), exception(7, 8)),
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
        assert!(p.pending().is_none());
        p.sequence = 0;
        p.current.revision = u64::MAX;
        let r = propose(&mut p);
        assert_eq!(
            p.resolve(r, B, day(2), Resolution::Accept),
            Err(PlanError::Exhausted)
        );
        assert_eq!(p.pending().unwrap().0, r);
        assert_eq!(slot(&p, 5), A);
    }
}
