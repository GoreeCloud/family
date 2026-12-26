//! Synthetic lifetime transfer review; no actual export, ownership change or consent authority.
use crate::repository::{RecordId, Repository};
use crate::{AccountId, HouseholdId, ProfileId, Session, STEP_UP_MAX_AGE};
use std::collections::BTreeSet;

pub const MAX_SELECTION: usize = 32;
pub const MAX_LIFETIME: u64 = 86400;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub id: RecordId,
    pub revision: u64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Offered,
    Accepted,
    Revoked,
    Completed,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    Unavailable,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub state: State,
    pub revision: u64,
    pub selected_count: usize,
}
/// Trusted fixture identity binding; never construct from client assertions.
/// Subject eligibility and legal authority are deliberately not implemented.
#[derive(Clone, Copy)]
pub struct Binding {
    pub source: AccountId,
    pub source_household: HouseholdId,
    pub child: ProfileId,
    pub recipient: AccountId,
    pub recipient_household: HouseholdId,
}
pub struct Transfer {
    binding: Binding,
    selected: Vec<Selection>,
    expires: u64,
    created: u64,
    last_transition: u64,
    revision: u64,
    state: State,
}
fn fresh(s: &Session, now: u64) -> bool {
    s.active
        && s.step_up_at
            .is_some_and(|t| t <= now && now - t <= STEP_UP_MAX_AGE)
}
impl Transfer {
    pub fn offer(
        repo: &Repository,
        binding: Binding,
        source: &Session,
        selected: Vec<Selection>,
        confirmed: bool,
        now: u64,
        expires: u64,
    ) -> Result<Self, Error> {
        if !confirmed
            || selected.is_empty()
            || selected.len() > MAX_SELECTION
            || selected.iter().any(|x| x.revision == 0)
            || selected.iter().map(|x| x.id).collect::<BTreeSet<_>>().len() != selected.len()
            || binding.source == binding.recipient
            || expires <= now
            || expires - now > MAX_LIFETIME
        {
            return Err(Error::Invalid);
        }
        let t = Self {
            binding,
            selected,
            expires,
            created: now,
            last_transition: now,
            revision: 1,
            state: State::Offered,
        };
        t.validate_source(repo, source, now)?;
        Ok(t)
    }
    fn live(&self, now: u64) -> bool {
        self.created <= now && self.last_transition <= now && now < self.expires
    }
    fn source_matches(&self, s: &Session, now: u64) -> bool {
        fresh(s, now)
            && s.account == self.binding.source
            && s.household == self.binding.source_household
    }
    fn recipient_matches(&self, s: &Session, now: u64) -> bool {
        fresh(s, now)
            && s.account == self.binding.recipient
            && s.household == self.binding.recipient_household
    }
    fn validate_source(&self, repo: &Repository, s: &Session, now: u64) -> Result<(), Error> {
        if !self.live(now) || !self.source_matches(s, now) {
            return Err(Error::Unavailable);
        }
        for entry in &self.selected {
            if !repo.transfer_eligible(s, entry.id, self.binding.child, entry.revision, now) {
                return Err(Error::Unavailable);
            }
        }
        Ok(())
    }
    fn receipt(&self) -> Receipt {
        Receipt {
            state: self.state,
            revision: self.revision,
            selected_count: self.selected.len(),
        }
    }
    /// Recipient consent alone never releases data.
    pub fn accept(
        &mut self,
        recipient: &Session,
        expected: u64,
        confirmed: bool,
        now: u64,
    ) -> Result<Receipt, Error> {
        if !confirmed {
            return Err(Error::Invalid);
        }
        if !self.live(now)
            || self.revision != expected
            || self.state != State::Offered
            || !self.recipient_matches(recipient, now)
        {
            return Err(Error::Unavailable);
        }
        self.state = State::Accepted;
        self.last_transition = now;
        self.revision += 1;
        Ok(self.receipt())
    }
    /// Both fixture identities must be revalidated, and every source grant and
    /// selected record revision checked again. Returns metadata only.
    pub fn complete(
        &mut self,
        repo: &Repository,
        source: &Session,
        recipient: &Session,
        expected: u64,
        confirmed: bool,
        now: u64,
    ) -> Result<Receipt, Error> {
        if !confirmed {
            return Err(Error::Invalid);
        }
        if self.revision != expected
            || self.state != State::Accepted
            || !self.recipient_matches(recipient, now)
        {
            return Err(Error::Unavailable);
        }
        self.validate_source(repo, source, now)?;
        self.state = State::Completed;
        self.last_transition = now;
        self.revision += 1;
        Ok(self.receipt())
    }
    pub fn revoke(&mut self, actor: &Session, expected: u64, now: u64) -> Result<Receipt, Error> {
        if now < self.last_transition
            || self.revision != expected
            || !matches!(self.state, State::Offered | State::Accepted)
            || !(self.source_matches(actor, now) || self.recipient_matches(actor, now))
        {
            return Err(Error::Unavailable);
        }
        self.state = State::Revoked;
        self.last_transition = now;
        self.revision += 1;
        Ok(self.receipt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::{NewRecord, RecordKind};
    use crate::{Action, DataClass, Grant, Scope};
    const H: HouseholdId = HouseholdId(1);
    const C: ProfileId = ProfileId(1);
    const D: ProfileId = ProfileId(2);
    const A: AccountId = AccountId(1);
    const B: AccountId = AccountId(2);
    fn source() -> Session {
        Session {
            account: A,
            household: H,
            active: true,
            step_up_at: Some(10),
        }
    }
    fn recipient() -> Session {
        Session {
            account: B,
            household: HouseholdId(2),
            active: true,
            step_up_at: Some(10),
        }
    }
    fn binding() -> Binding {
        Binding {
            source: A,
            source_household: H,
            child: C,
            recipient: B,
            recipient_household: HouseholdId(2),
        }
    }
    fn repo(export: bool) -> Repository {
        let grants = [C, D]
            .into_iter()
            .map(|id| Grant {
                account: A,
                household: H,
                scope: Scope::Child(id),
                classes: [DataClass::Schedule].into_iter().collect(),
                actions: if export {
                    [Action::Read, Action::Write, Action::Export]
                        .into_iter()
                        .collect()
                } else {
                    [Action::Read, Action::Write].into_iter().collect()
                },
                starts_at: 1,
                expires_at: 80,
                revoked: false,
            })
            .collect();
        let mut r = Repository::from_fixture(vec![(C, H), (D, H)], vec![(H, A)], grants).unwrap();
        for (id, scopes) in [
            (1, vec![Scope::Child(C)]),
            (2, vec![Scope::Child(D)]),
            (3, vec![Scope::Child(C), Scope::Child(D)]),
        ] {
            r.create(
                &source(),
                NewRecord {
                    id: RecordId(id),
                    kind: RecordKind::Appointment,
                    scopes,
                    title: "Fictional transfer record".into(),
                    due_at: None,
                },
                10,
            )
            .unwrap();
        }
        r
    }
    fn selection(id: u128) -> Selection {
        Selection {
            id: RecordId(id),
            revision: 1,
        }
    }
    fn offer(r: &Repository) -> Transfer {
        Transfer::offer(r, binding(), &source(), vec![selection(1)], true, 10, 60).unwrap()
    }
    #[test]
    fn consent_and_completion_metadata_only() {
        let r = repo(true);
        let mut t = offer(&r);
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 1, true, 11),
            Err(Error::Unavailable)
        );
        assert_eq!(
            t.accept(&recipient(), 1, true, 11).unwrap().state,
            State::Accepted
        );
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 2, true, 12)
                .unwrap(),
            Receipt {
                state: State::Completed,
                revision: 3,
                selected_count: 1
            }
        );
        assert_eq!(r.get(&source(), RecordId(1), 12).unwrap().revision, 1);
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 3, true, 12),
            Err(Error::Unavailable)
        );
    }
    #[test]
    fn requires_source_confirmation_and_exact_selection() {
        let r = repo(true);
        for (selection, confirmed) in [
            (vec![], true),
            (vec![selection(1)], false),
            (vec![selection(1), selection(1)], true),
        ] {
            assert_eq!(
                Transfer::offer(&r, binding(), &source(), selection, confirmed, 10, 60).err(),
                Some(Error::Invalid)
            );
        }
    }
    #[test]
    fn denies_sibling_shared_missing_and_no_export() {
        let r = repo(true);
        for id in [2, 3, 99] {
            assert_eq!(
                Transfer::offer(&r, binding(), &source(), vec![selection(id)], true, 10, 60).err(),
                Some(Error::Unavailable)
            );
        }
        assert_eq!(
            Transfer::offer(
                &repo(false),
                binding(),
                &source(),
                vec![selection(1)],
                true,
                10,
                60
            )
            .err(),
            Some(Error::Unavailable)
        );
    }
    #[test]
    fn binds_recipient_account_household_and_step_up() {
        let r = repo(true);
        let mut t = offer(&r);
        let mut s = recipient();
        s.account = AccountId(9);
        assert_eq!(t.accept(&s, 1, true, 11), Err(Error::Unavailable));
        s = recipient();
        s.household = H;
        assert_eq!(t.accept(&s, 1, true, 11), Err(Error::Unavailable));
        s = recipient();
        s.step_up_at = None;
        assert_eq!(t.accept(&s, 1, true, 11), Err(Error::Unavailable));
        assert_eq!(t.accept(&recipient(), 1, false, 11), Err(Error::Invalid));
        assert_eq!(t.accept(&recipient(), 2, true, 11), Err(Error::Unavailable));
    }
    #[test]
    fn either_actor_revokes_pending_offer() {
        let r = repo(true);
        for actor in [source(), recipient()] {
            let mut t = offer(&r);
            t.accept(&recipient(), 1, true, 11).unwrap();
            assert_eq!(t.revoke(&actor, 2, 12).unwrap().state, State::Revoked);
            assert_eq!(
                t.complete(&r, &source(), &recipient(), 3, true, 12),
                Err(Error::Unavailable)
            );
        }
    }
    #[test]
    fn expiry_and_time_rollback_rejected() {
        let r = repo(true);
        let mut t = offer(&r);
        assert_eq!(t.accept(&recipient(), 1, true, 60), Err(Error::Unavailable));
        assert_eq!(t.accept(&recipient(), 1, true, 9), Err(Error::Unavailable));
        assert_eq!(
            Transfer::offer(
                &r,
                binding(),
                &source(),
                vec![selection(1)],
                true,
                10,
                10 + MAX_LIFETIME + 1
            )
            .err(),
            Some(Error::Invalid)
        );
    }
    #[test]
    fn edited_record_invalidates_review() {
        let mut r = repo(true);
        let mut t = offer(&r);
        t.accept(&recipient(), 1, true, 11).unwrap();
        r.update(
            &source(),
            RecordId(1),
            1,
            "Changed fixture".into(),
            None,
            12,
        )
        .unwrap();
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 2, true, 12),
            Err(Error::Unavailable)
        );
    }
    #[test]
    fn completion_rechecks_current_grants_and_sessions() {
        let r = repo(true);
        let mut t = offer(&r);
        t.accept(&recipient(), 1, true, 11).unwrap();
        assert_eq!(
            t.complete(&repo(false), &source(), &recipient(), 2, true, 12),
            Err(Error::Unavailable)
        );
        let mut s = source();
        s.active = false;
        assert_eq!(
            t.complete(&r, &s, &recipient(), 2, true, 12),
            Err(Error::Unavailable)
        );
        let mut b = recipient();
        b.step_up_at = None;
        assert_eq!(
            t.complete(&r, &source(), &b, 2, true, 12),
            Err(Error::Unavailable)
        );
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 2, false, 12),
            Err(Error::Invalid)
        );
    }
    #[test]
    fn no_transition_before_last_accepted_time() {
        let r = repo(true);
        let mut t = offer(&r);
        t.accept(&recipient(), 1, true, 20).unwrap();
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 2, true, 19),
            Err(Error::Unavailable)
        );
        assert_eq!(t.revoke(&recipient(), 2, 19), Err(Error::Unavailable));
        assert_eq!(
            t.complete(&r, &source(), &recipient(), 2, true, 20)
                .unwrap()
                .state,
            State::Completed
        );
    }
}
