// SPDX-License-Identifier: AGPL-3.0-or-later
//! Repository-owned synthetic plan access. No actual login or guardianship verification.
use super::{Repository, StoreError};
use crate::parenting_plan::{
    AgreedPlan, PlanError, PlanRevision, PlanScope, ProposalRef, Receipt, Resolution,
};
use crate::parenting_schedule::{
    CareSlot, CivilDay, ParentingSchedule, ProjectedDay, ScheduleException,
};
use crate::{
    authorize, AccountId, Action, DataClass, Decision, HouseholdId, ProfileId, Scope, Session,
    Target, STEP_UP_MAX_AGE,
};

const MAX_PLANS: usize = 256;

#[derive(Clone, Copy)]
pub struct PlanClock {
    pub now: u64,
    pub today: CivilDay,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParentingAccessError {
    Unavailable,
    Plan(PlanError),
}
#[derive(Debug, Eq, PartialEq)]
pub struct ParentingView {
    pub revision: PlanRevision,
    pub days: Vec<ProjectedDay>,
    /// Open requests and how the latest finished ones ended, parent A first.
    pub pending: [Option<(ProposalRef, ScheduleException)>; 2],
    pub receipts: [Option<Receipt>; 2],
}
pub(super) struct Entry {
    plan: AgreedPlan,
    participants: [AccountId; 2],
    clock: PlanClock,
}
impl Entry {
    fn slot(&self, account: AccountId) -> Option<CareSlot> {
        if self.participants[0] == account {
            Some(CareSlot::A)
        } else if self.participants[1] == account {
            Some(CareSlot::B)
        } else {
            None
        }
    }
    fn observe(&mut self, clock: PlanClock) -> Result<(), ParentingAccessError> {
        if clock.now < self.clock.now
            || clock.today < self.clock.today
            || (clock.now == self.clock.now && clock.today != self.clock.today)
        {
            return Err(ParentingAccessError::Plan(PlanError::ClockRegression));
        }
        self.clock = clock;
        Ok(())
    }
}
impl Repository {
    // Parenting decision authority deliberately excludes delegated Sharing Pass grants.
    // Reuse the existing original-grant and membership state, not another grant store.
    fn parenting_direct(
        &self,
        session: &Session,
        scope: PlanScope,
        action: Action,
        now: u64,
    ) -> bool {
        let h = HouseholdId(scope.household);
        let child = ProfileId(scope.child);
        if session.account.0 == 0
            || session.household != h
            || self.profiles.get(&child) != Some(&h)
            || !self.memberships.contains(&(h, session.account))
        {
            return false;
        }
        let target = Target {
            household: h,
            scopes: vec![Scope::Child(child)],
            class: DataClass::Schedule,
        };
        let direct = &self.grants[..self.fixture_grant_count];
        authorize(session, &target, Action::Read, now, direct) == Decision::Allow
            && authorize(session, &target, action, now, direct) == Decision::Allow
    }
    fn parenting_pair(&self, scope: PlanScope, pair: [AccountId; 2], now: u64) -> bool {
        pair.into_iter().all(|account| {
            self.parenting_direct(
                &Session {
                    account,
                    household: HouseholdId(scope.household),
                    active: true,
                    step_up_at: None,
                },
                scope,
                Action::Write,
                now,
            )
        })
    }
    /// Trusted initial fixture enrollment ONLY. Never a client registration or custody API.
    /// One plan per child; immutable distinct account bindings.
    pub fn install_parenting_fixture(
        &mut self,
        scope: PlanScope,
        participants: [AccountId; 2],
        schedule: ParentingSchedule,
        clock: PlanClock,
    ) -> Result<PlanRevision, StoreError> {
        if participants[0] == participants[1]
            || participants.iter().any(|a| a.0 == 0)
            || !self.parenting_pair(scope, participants, clock.now)
        {
            return Err(StoreError::Unavailable);
        }
        if self.parenting_plans.len() >= MAX_PLANS {
            return Err(StoreError::Capacity);
        }
        if self.parenting_plans.keys().any(|s| s.child == scope.child) {
            return Err(StoreError::Conflict);
        }
        let plan =
            AgreedPlan::new(scope, schedule, clock.today).map_err(|_| StoreError::Invalid)?;
        let revision = plan.revision();
        self.parenting_plans.insert(
            scope,
            Entry {
                plan,
                participants,
                clock,
            },
        );
        Ok(revision)
    }
    fn parenting_authorized(
        &self,
        session: &Session,
        scope: PlanScope,
        clock: PlanClock,
        write: bool,
    ) -> Result<CareSlot, ParentingAccessError> {
        let denied = ParentingAccessError::Unavailable;
        let entry = self.parenting_plans.get(&scope).ok_or(denied)?;
        let slot = entry.slot(session.account).ok_or(denied)?;
        let action = if write { Action::Write } else { Action::Read };
        if !self.parenting_direct(session, scope, action, clock.now) {
            return Err(denied);
        }
        if write
            && (!session
                .step_up_at
                .is_some_and(|t| t <= clock.now && clock.now - t <= STEP_UP_MAX_AGE)
                || !self.parenting_pair(scope, entry.participants, clock.now))
        {
            return Err(denied);
        }
        Ok(slot)
    }
    // A trusted observation on a known plan advances the watermark even if
    // access is denied. Denial never reveals whether that plan exists.
    fn parenting_gate(
        &mut self,
        session: &Session,
        scope: PlanScope,
        clock: PlanClock,
        write: bool,
    ) -> Result<CareSlot, ParentingAccessError> {
        let authorization = self.parenting_authorized(session, scope, clock, write);
        let observation = self
            .parenting_plans
            .get_mut(&scope)
            .map(|entry| entry.observe(clock));
        let slot = authorization?;
        observation.ok_or(ParentingAccessError::Unavailable)??;
        Ok(slot)
    }

    pub fn parenting_current_revision(
        &mut self,
        session: &Session,
        scope: PlanScope,
        clock: PlanClock,
    ) -> Result<PlanRevision, ParentingAccessError> {
        self.parenting_gate(session, scope, clock, false)?;
        Ok(self
            .parenting_plans
            .get(&scope)
            .ok_or(ParentingAccessError::Unavailable)?
            .plan
            .revision())
    }

    /// Caller supplies fixture session/clock, never an actor slot. Unauthorized
    /// and missing plans share one unavailable result before revision details.
    pub fn parenting_view(
        &mut self,
        session: &Session,
        expected: PlanRevision,
        clock: PlanClock,
        first: CivilDay,
        last: CivilDay,
    ) -> Result<ParentingView, ParentingAccessError> {
        self.parenting_gate(session, expected.scope, clock, false)?;
        let entry = self
            .parenting_plans
            .get_mut(&expected.scope)
            .ok_or(ParentingAccessError::Unavailable)?;
        let days = entry
            .plan
            .project(expected, first, last)
            .map_err(ParentingAccessError::Plan)?;
        Ok(ParentingView {
            revision: entry.plan.revision(),
            days,
            pending: [CareSlot::A, CareSlot::B].map(|s| entry.plan.pending(s)),
            receipts: [CareSlot::A, CareSlot::B].map(|s| entry.plan.receipt(s)),
        })
    }
    pub fn propose_parenting_change(
        &mut self,
        session: &Session,
        expected: PlanRevision,
        clock: PlanClock,
        exception: ScheduleException,
    ) -> Result<ProposalRef, ParentingAccessError> {
        let slot = self.parenting_gate(session, expected.scope, clock, true)?;
        let entry = self
            .parenting_plans
            .get_mut(&expected.scope)
            .ok_or(ParentingAccessError::Unavailable)?;
        entry
            .plan
            .propose(expected, slot, clock.today, exception)
            .map_err(ParentingAccessError::Plan)
    }
    pub fn resolve_parenting_change(
        &mut self,
        session: &Session,
        reference: ProposalRef,
        clock: PlanClock,
        action: Resolution,
    ) -> Result<Receipt, ParentingAccessError> {
        let scope = reference.base.scope;
        let slot = self.parenting_gate(session, scope, clock, true)?;
        let entry = self
            .parenting_plans
            .get_mut(&scope)
            .ok_or(ParentingAccessError::Unavailable)?;
        entry
            .plan
            .resolve(reference, slot, clock.today, action)
            .map_err(ParentingAccessError::Plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invitations::{Category, InviteId, Offer, Permission, Selection};
    use crate::parenting_plan::Outcome;
    use crate::Grant;
    const H: HouseholdId = HouseholdId(1);
    const A: AccountId = AccountId(1);
    const B: AccountId = AccountId(2);
    const C: AccountId = AccountId(3);
    const CHILD: ProfileId = ProfileId(10);
    const S: PlanScope = PlanScope {
        household: 1,
        child: 10,
        plan: 20,
    };
    const DENIED: ParentingAccessError = ParentingAccessError::Unavailable;
    fn day(n: u8) -> CivilDay {
        CivilDay::from_ymd(2027, 1, n).unwrap()
    }
    fn clock(now: u64, n: u8) -> PlanClock {
        PlanClock { now, today: day(n) }
    }
    fn session(a: AccountId) -> Session {
        Session {
            account: a,
            household: H,
            active: true,
            step_up_at: Some(10),
        }
    }
    fn grant(a: AccountId, scope: Scope, actions: &[Action]) -> Grant {
        Grant {
            account: a,
            household: H,
            scope,
            classes: [DataClass::Schedule].into_iter().collect(),
            actions: actions.iter().copied().collect(),
            starts_at: 1,
            expires_at: 1000,
            revoked: false,
        }
    }
    fn schedule() -> ParentingSchedule {
        ParentingSchedule::new(day(1), vec![CareSlot::A], vec![]).unwrap()
    }
    fn setup() -> (Repository, PlanRevision) {
        let mut r = Repository::from_collaboration_fixture(
            vec![(CHILD, H), (ProfileId(11), H)],
            vec![(H, A), (H, B), (H, C)],
            vec![
                grant(A, Scope::Child(CHILD), &[Action::Read, Action::Write]),
                grant(B, Scope::Child(CHILD), &[Action::Read]),
                grant(B, Scope::Child(CHILD), &[Action::Write]),
                grant(C, Scope::Child(CHILD), &[Action::Read, Action::Write]),
            ],
            vec![(H, A)],
        )
        .unwrap();
        let rev = r
            .install_parenting_fixture(S, [A, B], schedule(), clock(10, 1))
            .unwrap();
        (r, rev)
    }
    fn ex() -> ScheduleException {
        ScheduleException {
            first: day(5),
            last: day(6),
            slot: CareSlot::B,
        }
    }
    fn propose(r: &mut Repository, rev: PlanRevision) -> ProposalRef {
        r.propose_parenting_change(&session(A), rev, clock(11, 1), ex())
            .unwrap()
    }
    fn view(
        r: &mut Repository,
        rev: PlanRevision,
        a: AccountId,
    ) -> Result<ParentingView, ParentingAccessError> {
        r.parenting_view(&session(a), rev, clock(12, 1), day(5), day(6))
    }
    #[test]
    fn two_parents_see_same_agreed_change() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        assert_eq!(view(&mut r, rev, B).unwrap().days[0].slot, CareSlot::A);
        let receipt = r
            .resolve_parenting_change(&session(B), p, clock(12, 1), Resolution::Accept)
            .unwrap();
        let a = view(&mut r, receipt.agreed, A).unwrap();
        let b = view(&mut r, receipt.agreed, B).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.days[0].slot, CareSlot::B);
    }
    #[test]
    fn both_parents_see_that_a_request_ended() {
        let (mut r, rev) = setup();
        let mine = propose(&mut r, rev);
        let theirs = r
            .propose_parenting_change(&session(B), rev, clock(11, 1), ex())
            .unwrap();
        let open = view(&mut r, rev, A).unwrap();
        assert_eq!(
            open.pending.map(|p| p.map(|p| p.0)),
            [Some(mine), Some(theirs)]
        );
        let yes = r
            .resolve_parenting_change(&session(B), mine, clock(12, 1), Resolution::Accept)
            .unwrap();
        for who in [A, B] {
            let v = view(&mut r, yes.agreed, who).unwrap();
            assert_eq!(v.pending, [None, None]);
            assert_eq!(
                v.receipts.map(|r| r.map(|r| r.outcome)),
                [Some(Outcome::Accepted), Some(Outcome::Superseded)]
            );
        }
    }
    #[test]
    fn general_schedule_editor_not_parent() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        assert_eq!(view(&mut r, rev, C), Err(DENIED));
        assert_eq!(
            r.propose_parenting_change(&session(C), rev, clock(12, 1), ex()),
            Err(DENIED)
        );
        assert_eq!(
            r.resolve_parenting_change(&session(C), p, clock(12, 1), Resolution::Accept),
            Err(DENIED)
        );
    }
    #[test]
    fn actor_derived_from_session_prevents_self_approval() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        assert_eq!(
            r.resolve_parenting_change(&session(A), p, clock(12, 1), Resolution::Accept),
            Err(ParentingAccessError::Plan(PlanError::WrongParticipant))
        );
    }
    #[test]
    fn revoked_proposer_write_freezes_other_parent_approval() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        r.withdraw_fixture_grant(0, 12).unwrap();
        assert_eq!(view(&mut r, rev, A), Err(DENIED));
        assert_eq!(
            r.resolve_parenting_change(&session(B), p, clock(12, 1), Resolution::Accept),
            Err(DENIED)
        );
        assert_eq!(view(&mut r, rev, B).unwrap().days[0].slot, CareSlot::A);
    }
    #[test]
    fn remaining_read_scope_does_not_permit_mutation() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        r.withdraw_fixture_grant(2, 12).unwrap();
        assert!(view(&mut r, rev, B).is_ok());
        assert_eq!(
            r.resolve_parenting_change(&session(B), p, clock(12, 1), Resolution::Accept),
            Err(DENIED)
        );
        assert_eq!(
            r.resolve_parenting_change(&session(A), p, clock(12, 1), Resolution::Withdraw),
            Err(DENIED)
        );
    }
    #[test]
    fn wrong_household_and_inactive_session_denied() {
        let (mut r, rev) = setup();
        for s in [
            Session {
                household: HouseholdId(2),
                ..session(A)
            },
            Session {
                active: false,
                ..session(A)
            },
        ] {
            assert_eq!(
                r.parenting_view(&s, rev, clock(12, 1), day(5), day(6)),
                Err(DENIED)
            );
        }
    }
    #[test]
    fn missing_scope_and_stale_hidden_revision_uniform() {
        let (mut r, rev) = setup();
        let hidden = PlanRevision {
            scope: PlanScope { child: 11, ..S },
            revision: 99,
        };
        assert_eq!(view(&mut r, hidden, A), Err(DENIED));
        assert_eq!(
            view(
                &mut r,
                PlanRevision {
                    revision: 99,
                    ..rev
                },
                C
            ),
            Err(DENIED)
        );
        assert_eq!(
            view(
                &mut r,
                PlanRevision {
                    revision: 99,
                    ..rev
                },
                A
            ),
            Err(ParentingAccessError::Plan(PlanError::StaleRevision))
        );
    }
    #[test]
    fn fresh_step_up_required_for_writes_not_reads() {
        let (mut r, rev) = setup();
        for t in [None, Some(13), Some(1)] {
            let now = if t == Some(1) { 302 } else { 12 };
            let s = Session {
                step_up_at: t,
                ..session(A)
            };
            assert_eq!(
                r.propose_parenting_change(&s, rev, clock(now, 1), ex()),
                Err(DENIED)
            );
        }
        assert!(r
            .parenting_view(
                &Session {
                    step_up_at: None,
                    ..session(A)
                },
                rev,
                clock(302, 1),
                day(5),
                day(6)
            )
            .is_ok());
    }
    #[test]
    fn observed_later_read_prevents_backdated_approval() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        r.parenting_view(&session(B), rev, clock(20, 5), day(5), day(6))
            .unwrap();
        assert_eq!(
            r.resolve_parenting_change(&session(B), p, clock(19, 4), Resolution::Accept),
            Err(ParentingAccessError::Plan(PlanError::ClockRegression))
        );
        assert_eq!(
            r.resolve_parenting_change(&session(B), p, clock(20, 4), Resolution::Accept),
            Err(ParentingAccessError::Plan(PlanError::ClockRegression))
        );
        assert_eq!(
            r.resolve_parenting_change(&session(B), p, clock(20, 5), Resolution::Accept),
            Err(ParentingAccessError::Plan(PlanError::Expired))
        );
    }
    #[test]
    fn expired_grants_do_not_authorize() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        let s = Session {
            step_up_at: Some(1000),
            ..session(B)
        };
        assert_eq!(
            r.resolve_parenting_change(&s, p, clock(1000, 2), Resolution::Accept),
            Err(DENIED)
        );
        assert_eq!(
            r.parenting_view(&s, rev, clock(1000, 2), day(5), day(6)),
            Err(DENIED)
        );
    }
    #[test]
    fn invalid_participant_bindings_and_duplicate_plan_rejected() {
        let (mut r, _) = setup();
        assert!(matches!(
            r.install_parenting_fixture(
                PlanScope { child: 11, ..S },
                [A, B],
                schedule(),
                clock(10, 1)
            ),
            Err(StoreError::Unavailable)
        ));
        assert!(matches!(
            r.install_parenting_fixture(S, [A, A], schedule(), clock(10, 1)),
            Err(StoreError::Unavailable)
        ));
        assert!(matches!(
            r.install_parenting_fixture(
                PlanScope { plan: 21, ..S },
                [A, B],
                schedule(),
                clock(10, 1)
            ),
            Err(StoreError::Conflict)
        ));
    }
    #[test]
    fn household_wildcard_and_sharing_pass_cannot_enroll_parent() {
        let mut r = Repository::from_collaboration_fixture(
            vec![(CHILD, H)],
            vec![(H, A), (H, B)],
            vec![
                grant(A, Scope::Child(CHILD), &[Action::Read, Action::Write]),
                grant(B, Scope::Household, &[Action::Read, Action::Write]),
            ],
            vec![(H, A)],
        )
        .unwrap();
        let offer = Offer {
            id: InviteId(1),
            recipient: B,
            selections: vec![Selection {
                child: CHILD,
                category: Category::Schedule,
                permission: Permission::Edit,
            }],
            offer_expires: 50,
            access_expires: 100,
        };
        r.offer_invitation(&session(A), offer, true, 10).unwrap();
        r.accept_invitation(&session(B), InviteId(1), 1, true, 11)
            .unwrap();
        assert!(matches!(
            r.install_parenting_fixture(S, [A, B], schedule(), clock(12, 1)),
            Err(StoreError::Unavailable)
        ));
    }
    #[test]
    fn current_revision_refresh_is_scoped() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        let receipt = r
            .resolve_parenting_change(&session(B), p, clock(12, 1), Resolution::Accept)
            .unwrap();
        assert_eq!(
            view(&mut r, rev, A),
            Err(ParentingAccessError::Plan(PlanError::StaleRevision))
        );
        assert_eq!(
            r.parenting_current_revision(&session(C), S, clock(12, 1)),
            Err(DENIED)
        );
        assert_eq!(
            r.parenting_current_revision(&session(A), S, clock(12, 1)),
            Ok(receipt.agreed)
        );
    }

    #[test]
    fn denied_expired_access_cannot_be_backdated() {
        let (mut r, rev) = setup();
        let p = propose(&mut r, rev);
        let s = Session {
            step_up_at: Some(1000),
            ..session(B)
        };
        assert_eq!(
            r.resolve_parenting_change(&s, p, clock(1000, 2), Resolution::Accept),
            Err(DENIED)
        );
        assert_eq!(
            r.resolve_parenting_change(&session(B), p, clock(12, 1), Resolution::Accept),
            Err(ParentingAccessError::Plan(PlanError::ClockRegression))
        );
    }

    #[test]
    fn full_width_ids_not_truncated() {
        let h = HouseholdId(1u128 << 100);
        let c = ProfileId(1u128 << 101);
        let mut gs = vec![
            grant(A, Scope::Child(c), &[Action::Read, Action::Write]),
            grant(B, Scope::Child(c), &[Action::Read, Action::Write]),
        ];
        for g in &mut gs {
            g.household = h;
        }
        let mut r = Repository::from_fixture(vec![(c, h)], vec![(h, A), (h, B)], gs).unwrap();
        let scope = PlanScope {
            household: h.0,
            child: c.0,
            plan: 1u128 << 102,
        };
        let rev = r
            .install_parenting_fixture(scope, [A, B], schedule(), clock(10, 1))
            .unwrap();
        let s = Session {
            household: h,
            ..session(A)
        };
        assert!(r
            .parenting_view(&s, rev, clock(12, 1), day(5), day(6))
            .is_ok());
    }
}
