//! Synthetic document review workflow. No files, parsers, OCR or external AI.
use crate::repository::{NewRecord, RecordId, RecordKind, Repository, StoreError};
use crate::Target;
use crate::{
    authorize, AccountId, Action, DataClass, Decision, Grant, HouseholdId, ProfileId, Scope,
    Session,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    PracticeAppointment,
    PracticeSchoolNote,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewState {
    Pending,
    Accepted,
    Rejected,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewError {
    Invalid,
    Unavailable,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub source: Source,
    pub revision: u64,
    pub record: Option<RecordId>,
    pub state: ReviewState,
}
pub struct CandidateView {
    pub source: Source,
    pub child: ProfileId,
    pub suggested_kind: RecordKind,
    pub suggested_title: &'static str,
    pub revision: u64,
    pub state: ReviewState,
}
/// Trusted, fixed synthetic candidate. Neither suggested content nor child scope
/// may be supplied by a client. No attachment bytes or actual medical facts.
pub struct InboxItem {
    household: HouseholdId,
    child: ProfileId,
    members: BTreeSet<AccountId>,
    source: Source,
    record: RecordId,
    revision: u64,
    state: ReviewState,
}
impl InboxItem {
    pub fn fixture(
        household: HouseholdId,
        child: ProfileId,
        members: impl IntoIterator<Item = AccountId>,
        source: Source,
        record: RecordId,
    ) -> Self {
        Self {
            household,
            child,
            members: members.into_iter().collect(),
            source,
            record,
            revision: 1,
            state: ReviewState::Pending,
        }
    }
    fn proposal(&self) -> (RecordKind, DataClass, &'static str) {
        match self.source {
            Source::PracticeAppointment => (
                RecordKind::Appointment,
                DataClass::Schedule,
                "Fictional imported appointment",
            ),
            Source::PracticeSchoolNote => (
                RecordKind::Note,
                DataClass::Note,
                "Fictional imported school note",
            ),
        }
    }
    fn allowed(
        &self,
        session: &Session,
        class: DataClass,
        action: Action,
        now: u64,
        grants: &[Grant],
    ) -> bool {
        self.members.contains(&session.account)
            && authorize(
                session,
                &Target {
                    household: self.household,
                    scopes: vec![Scope::Child(self.child)],
                    class,
                },
                action,
                now,
                grants,
            ) == Decision::Allow
    }
    pub fn inspect(
        &self,
        session: &Session,
        now: u64,
        grants: &[Grant],
    ) -> Result<CandidateView, ReviewError> {
        let (kind, class, title) = self.proposal();
        if !self.allowed(session, DataClass::Document, Action::Read, now, grants)
            || !self.allowed(session, class, Action::Read, now, grants)
        {
            return Err(ReviewError::Unavailable);
        }
        Ok(CandidateView {
            source: self.source,
            child: self.child,
            suggested_kind: kind,
            suggested_title: title,
            revision: self.revision,
            state: self.state,
        })
    }
    /// Compare-and-set explicit review. The accepted record uses the existing
    /// authorized repository; a failed create cannot consume the candidate.
    /// This is a single-threaded fixture, not a durable transaction.
    pub fn accept(
        &mut self,
        repository: &mut Repository,
        session: &Session,
        expected: u64,
        confirmed: bool,
        now: u64,
        grants: &[Grant],
    ) -> Result<Receipt, ReviewError> {
        self.check_review(session, expected, confirmed, now, grants)?;
        let (kind, class, title) = self.proposal();
        if !self.allowed(session, class, Action::Write, now, grants) {
            return Err(ReviewError::Unavailable);
        }
        repository
            .create(
                session,
                NewRecord {
                    id: self.record,
                    kind,
                    scopes: vec![Scope::Child(self.child)],
                    title: title.into(),
                    due_at: None,
                },
                now,
            )
            .map_err(|_: StoreError| ReviewError::Unavailable)?;
        self.state = ReviewState::Accepted;
        self.revision += 1;
        Ok(self.receipt(Some(self.record)))
    }
    pub fn reject(
        &mut self,
        session: &Session,
        expected: u64,
        confirmed: bool,
        now: u64,
        grants: &[Grant],
    ) -> Result<Receipt, ReviewError> {
        self.check_review(session, expected, confirmed, now, grants)?;
        self.state = ReviewState::Rejected;
        self.revision += 1;
        Ok(self.receipt(None))
    }
    fn check_review(
        &self,
        session: &Session,
        expected: u64,
        confirmed: bool,
        now: u64,
        grants: &[Grant],
    ) -> Result<(), ReviewError> {
        if !confirmed || expected == 0 {
            return Err(ReviewError::Invalid);
        }
        self.inspect(session, now, grants)?;
        if self.state != ReviewState::Pending
            || self.revision != expected
            || !self.allowed(session, DataClass::Document, Action::Write, now, grants)
        {
            return Err(ReviewError::Unavailable);
        }
        Ok(())
    }
    fn receipt(&self, record: Option<RecordId>) -> Receipt {
        Receipt {
            source: self.source,
            revision: self.revision,
            record,
            state: self.state,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const H: HouseholdId = HouseholdId(1);
    const C: ProfileId = ProfileId(10);
    const A: AccountId = AccountId(1);
    fn session() -> Session {
        Session {
            account: A,
            household: H,
            active: true,
            step_up_at: None,
        }
    }
    fn grants() -> Vec<Grant> {
        [DataClass::Document, DataClass::Schedule, DataClass::Note]
            .into_iter()
            .map(|class| Grant {
                account: A,
                household: H,
                scope: Scope::Child(C),
                classes: [class].into_iter().collect(),
                actions: [Action::Read, Action::Write].into_iter().collect(),
                starts_at: 1,
                expires_at: 100,
                revoked: false,
            })
            .collect()
    }
    fn repo() -> Repository {
        Repository::from_fixture(vec![(C, H)], vec![(H, A)], grants()).unwrap()
    }
    fn item() -> InboxItem {
        InboxItem::fixture(H, C, [A], Source::PracticeAppointment, RecordId(99))
    }
    #[test]
    fn inspect_never_commits() {
        let r = repo();
        let i = item();
        assert_eq!(
            i.inspect(&session(), 10, &grants()).unwrap().state,
            ReviewState::Pending
        );
        assert!(r.list(&session(), None, 10).is_empty());
    }
    #[test]
    fn confirmed_accept_creates_exact_record_and_receipt() {
        let mut r = repo();
        let mut i = item();
        let receipt = i
            .accept(&mut r, &session(), 1, true, 10, &grants())
            .unwrap();
        assert_eq!(
            receipt,
            Receipt {
                source: Source::PracticeAppointment,
                revision: 2,
                record: Some(RecordId(99)),
                state: ReviewState::Accepted
            }
        );
        let v = r.get(&session(), RecordId(99), 10).unwrap();
        assert_eq!(v.scopes, vec![Scope::Child(C)]);
        assert_eq!(v.kind, RecordKind::Appointment);
        assert_eq!(v.title, "Fictional imported appointment");
        assert_eq!(v.due_at, None);
    }
    #[test]
    fn no_confirmation_or_stale_revision() {
        let mut r = repo();
        let mut i = item();
        assert_eq!(
            i.accept(&mut r, &session(), 1, false, 10, &grants()),
            Err(ReviewError::Invalid)
        );
        assert_eq!(
            i.accept(&mut r, &session(), 2, true, 10, &grants()),
            Err(ReviewError::Unavailable)
        );
        assert!(r.list(&session(), None, 10).is_empty());
    }
    #[test]
    fn reject_is_terminal_without_record() {
        let mut r = repo();
        let mut i = item();
        assert_eq!(
            i.reject(&session(), 1, true, 10, &grants()).unwrap().record,
            None
        );
        assert_eq!(
            i.accept(&mut r, &session(), 2, true, 10, &grants()),
            Err(ReviewError::Unavailable)
        );
        assert!(r.list(&session(), None, 10).is_empty());
    }
    #[test]
    fn accepted_candidate_not_replayed() {
        let mut r = repo();
        let mut i = item();
        i.accept(&mut r, &session(), 1, true, 10, &grants())
            .unwrap();
        assert_eq!(
            i.accept(&mut r, &session(), 1, true, 10, &grants()),
            Err(ReviewError::Unavailable)
        );
        assert_eq!(r.list(&session(), None, 10).len(), 1);
    }
    #[test]
    fn missing_source_or_destination_grants() {
        let mut i = item();
        let mut r = repo();
        for n in [0, 1] {
            let mut g = grants();
            g.remove(n);
            assert_eq!(
                i.inspect(&session(), 10, &g).err(),
                Some(ReviewError::Unavailable)
            );
            assert_eq!(
                i.accept(&mut r, &session(), 1, true, 10, &g),
                Err(ReviewError::Unavailable)
            );
        }
    }
    #[test]
    fn read_only_source_or_destination_cannot_accept() {
        let mut i = item();
        let mut r = repo();
        for n in [0, 1] {
            let mut g = grants();
            g[n].actions.remove(&Action::Write);
            assert_eq!(
                i.accept(&mut r, &session(), 1, true, 10, &g),
                Err(ReviewError::Unavailable)
            );
        }
        assert!(r.list(&session(), None, 10).is_empty());
    }
    #[test]
    fn expiry_revocation_household_and_child_isolation() {
        let i = item();
        let mut s = session();
        s.household = HouseholdId(2);
        assert!(i.inspect(&s, 10, &grants()).is_err());
        assert!(i.inspect(&session(), 100, &grants()).is_err());
        let mut g = grants();
        g[0].revoked = true;
        assert!(i.inspect(&session(), 10, &g).is_err());
        g = grants();
        g[0].scope = Scope::Child(ProfileId(11));
        assert!(i.inspect(&session(), 10, &g).is_err());
    }
    #[test]
    fn repository_failure_preserves_pending_state() {
        let mut r = repo();
        let mut i = item();
        r.create(
            &session(),
            NewRecord {
                id: RecordId(99),
                kind: RecordKind::Note,
                scopes: vec![Scope::Child(C)],
                title: "Existing fixture".into(),
                due_at: None,
            },
            10,
        )
        .unwrap();
        assert_eq!(
            i.accept(&mut r, &session(), 1, true, 10, &grants()),
            Err(ReviewError::Unavailable)
        );
        assert_eq!(
            i.inspect(&session(), 10, &grants()).unwrap().state,
            ReviewState::Pending
        );
        assert_eq!(r.list(&session(), None, 10).len(), 1);
    }
}
