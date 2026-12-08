//! Synthetic, account-bound Sharing Passes. No invitation delivery or real identity.
use crate::{AccountId, HouseholdId, ProfileId};

pub const MAX_INVITES: usize = 64;
pub const MAX_SELECTIONS: usize = 16;
pub const MAX_OFFER_LIFETIME: u64 = 86_400;
pub const MAX_ACCESS_LIFETIME: u64 = 30 * 86_400;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct InviteId(pub u128);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Category {
    Schedule,
    Task,
    Note,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Permission {
    View,
    Edit,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub child: ProfileId,
    pub category: Category,
    pub permission: Permission,
}
pub struct Offer {
    /// Trusted fixture allocator, not a bearer secret or client-generated token.
    pub id: InviteId,
    pub recipient: AccountId,
    pub selections: Vec<Selection>,
    pub offer_expires: u64,
    pub access_expires: u64,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Pending,
    Accepted,
    Revoked,
    Expired,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    pub id: InviteId,
    pub revision: u64,
    pub state: State,
    pub selections: Vec<Selection>,
    pub offer_expires: u64,
    pub access_expires: u64,
}
/// Minimal impact projection for the issuing administrator only. No titles,
/// old values, counts of hidden records or unrelated recipient permissions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AccessImpact {
    pub id: crate::repository::RecordId,
    pub kind: crate::repository::RecordKind,
    pub revision: u64,
    pub permission: Permission,
}
pub(crate) struct Invitation {
    pub household: HouseholdId,
    pub issuer: AccountId,
    pub offer: Offer,
    pub revision: u64,
    pub state: State,
    pub changed_at: u64,
    pub grants: Vec<usize>,
}
impl Invitation {
    pub fn state_at(&self, now: u64) -> State {
        if (self.state == State::Pending && now >= self.offer.offer_expires)
            || (self.state == State::Accepted && now >= self.offer.access_expires)
        {
            State::Expired
        } else {
            self.state
        }
    }
    pub fn preview(&self, now: u64) -> Preview {
        Preview {
            id: self.offer.id,
            revision: self.revision,
            state: self.state_at(now),
            selections: self.offer.selections.clone(),
            offer_expires: self.offer.offer_expires,
            access_expires: self.offer.access_expires,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::{NewRecord, RecordId, RecordKind, Repository, StoreError};
    use crate::{Action, DataClass, Grant, Scope, Session};
    const H: HouseholdId = HouseholdId(1);
    const A: AccountId = AccountId(1);
    const B: AccountId = AccountId(2);
    const C: ProfileId = ProfileId(10);
    const D: ProfileId = ProfileId(11);
    const I: InviteId = InviteId(1);
    fn session(account: AccountId, now: u64) -> Session {
        Session {
            account,
            household: H,
            active: true,
            step_up_at: Some(now),
        }
    }
    fn grant(account: AccountId, child: ProfileId, write: bool) -> Grant {
        Grant {
            account,
            household: H,
            scope: Scope::Child(child),
            classes: [DataClass::Schedule].into_iter().collect(),
            actions: if write {
                [Action::Read, Action::Write].into_iter().collect()
            } else {
                [Action::Read].into_iter().collect()
            },
            starts_at: 1,
            expires_at: 1000,
            revoked: false,
        }
    }
    fn setup(extra: bool) -> Repository {
        let mut members = vec![(H, A)];
        let mut grants = vec![grant(A, C, true), grant(A, D, extra)];
        if extra {
            members.push((H, B));
            grants.push(grant(B, D, false));
        }
        let mut r = Repository::from_collaboration_fixture(
            vec![(C, H), (D, H)],
            members,
            grants,
            vec![(H, A)],
        )
        .unwrap();
        r.create(
            &session(A, 10),
            NewRecord {
                id: RecordId(1),
                kind: RecordKind::Appointment,
                scopes: vec![Scope::Child(C)],
                title: "Synthetic fixture".into(),
                due_at: None,
            },
            10,
        )
        .unwrap();
        if extra {
            r.create(
                &session(A, 10),
                NewRecord {
                    id: RecordId(2),
                    kind: RecordKind::Appointment,
                    scopes: vec![Scope::Child(D)],
                    title: "Independent fixture".into(),
                    due_at: None,
                },
                10,
            )
            .unwrap();
        }
        r
    }
    fn offer(permission: Permission) -> Offer {
        Offer {
            id: I,
            recipient: B,
            selections: vec![Selection {
                child: C,
                category: Category::Schedule,
                permission,
            }],
            offer_expires: 30,
            access_expires: 100,
        }
    }
    #[test]
    fn explicit_acceptance_enables_only_selected_access() {
        let mut r = setup(false);
        let p = r
            .offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        assert_eq!(p.state, State::Pending);
        assert!(r.get(&session(B, 11), RecordId(1), 11).is_err());
        assert_eq!(
            r.preview_invitation(&session(B, 11), I, 11)
                .unwrap()
                .selections
                .len(),
            1
        );
        assert!(r
            .accept_invitation(&session(B, 11), I, 1, false, 11)
            .is_err());
        assert_eq!(
            r.accept_invitation(&session(B, 12), I, 1, true, 12)
                .unwrap()
                .state,
            State::Accepted
        );
        assert!(r.get(&session(B, 13), RecordId(1), 13).is_ok());
        assert!(r
            .update(
                &session(B, 13),
                RecordId(1),
                1,
                "Edited fixture".into(),
                None,
                13
            )
            .is_ok());
        assert!(r
            .create(
                &session(B, 13),
                NewRecord {
                    id: RecordId(2),
                    kind: RecordKind::Note,
                    scopes: vec![Scope::Child(C)],
                    title: "Denied".into(),
                    due_at: None
                },
                13
            )
            .is_err());
        assert!(r
            .create(
                &session(B, 13),
                NewRecord {
                    id: RecordId(2),
                    kind: RecordKind::Appointment,
                    scopes: vec![Scope::Child(D)],
                    title: "Denied".into(),
                    due_at: None
                },
                13
            )
            .is_err());
        assert!(r
            .accept_invitation(&session(B, 14), I, 1, true, 14)
            .is_err());
    }
    #[test]
    fn viewer_cannot_edit_or_access_history() {
        let mut r = setup(false);
        r.offer_invitation(&session(A, 10), offer(Permission::View), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        assert!(r.get(&session(B, 11), RecordId(1), 11).is_ok());
        assert!(r
            .update(&session(B, 11), RecordId(1), 1, "Denied".into(), None, 11)
            .is_err());
        assert!(r.change_history(&session(B, 11), RecordId(1), 11).is_err());
    }
    #[test]
    fn account_household_and_step_up_binding() {
        let mut r = setup(false);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        let stranger = session(AccountId(99), 11);
        assert_eq!(
            r.preview_invitation(&stranger, I, 11).err(),
            Some(StoreError::Unavailable)
        );
        assert!(r.accept_invitation(&stranger, I, 1, true, 11).is_err());
        let mut s = session(B, 11);
        s.household = HouseholdId(2);
        assert!(r.accept_invitation(&s, I, 1, true, 11).is_err());
        let mut s = session(B, 11);
        s.step_up_at = None;
        assert!(r.accept_invitation(&s, I, 1, true, 11).is_err());
        let s = session(B, 12);
        assert!(r.accept_invitation(&s, I, 1, true, 11).is_err());
        assert!(r
            .accept_invitation(&session(B, 11), I, 2, true, 11)
            .is_err());
    }
    #[test]
    fn expiry_and_revoke_pending() {
        let mut r = setup(false);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        assert_eq!(
            r.preview_invitation(&session(B, 30), I, 30).unwrap().state,
            State::Expired
        );
        assert!(r
            .accept_invitation(&session(B, 30), I, 1, true, 30)
            .is_err());
        let mut r = setup(false);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        assert_eq!(
            r.revoke_invitation(&session(B, 11), I, 1, 11)
                .unwrap()
                .state,
            State::Revoked
        );
        assert!(r
            .accept_invitation(&session(B, 12), I, 2, true, 12)
            .is_err());
    }
    #[test]
    fn revocation_removes_only_invitation_grants() {
        let mut r = setup(true);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        r.revoke_invitation(&session(A, 12), I, 2, 12).unwrap();
        assert!(r.get(&session(B, 12), RecordId(1), 12).is_err());
        assert!(r.get(&session(B, 12), RecordId(2), 12).is_ok());
    }
    #[test]
    fn access_expires_even_without_revocation() {
        let mut r = setup(false);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        assert!(r.get(&session(B, 99), RecordId(1), 99).is_ok());
        assert!(r.get(&session(B, 100), RecordId(1), 100).is_err());
        assert_eq!(
            r.preview_invitation(&session(B, 100), I, 100)
                .unwrap()
                .state,
            State::Expired
        );
    }
    #[test]
    fn no_delegation_of_admin_or_unheld_permission() {
        let mut r = setup(false);
        let mut o = offer(Permission::Edit);
        o.selections[0].child = D;
        assert!(r.offer_invitation(&session(A, 10), o, true, 10).is_err());
        let mut o = offer(Permission::Edit);
        o.access_expires = 1001;
        assert!(r.offer_invitation(&session(A, 10), o, true, 10).is_err());
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        let mut o = offer(Permission::View);
        o.id = InviteId(2);
        o.recipient = AccountId(3);
        assert!(r.offer_invitation(&session(B, 12), o, true, 12).is_err());
    }
    #[test]
    fn duplicate_selection_pending_and_malformed_rejected() {
        let mut r = setup(false);
        let mut o = offer(Permission::Edit);
        o.selections.push(o.selections[0]);
        assert!(r.offer_invitation(&session(A, 10), o, true, 10).is_err());
        let mut o = offer(Permission::Edit);
        o.offer_expires = 10;
        assert!(r.offer_invitation(&session(A, 10), o, true, 10).is_err());
        assert!(r
            .offer_invitation(&session(A, 10), offer(Permission::Edit), false, 10)
            .is_err());
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        let mut o = offer(Permission::View);
        o.id = InviteId(2);
        assert!(r.offer_invitation(&session(A, 11), o, true, 11).is_err());
    }
    #[test]
    fn simultaneous_acceptance_creates_one_grant_set() {
        use std::sync::{Barrier, Mutex};
        let mut repo = setup(false);
        repo.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        let repo = Mutex::new(repo);
        let barrier = Barrier::new(2);
        let accepted = std::thread::scope(|scope| {
            let handles = [0, 1].map(|_| {
                let r = &repo;
                let b = &barrier;
                scope.spawn(move || {
                    b.wait();
                    r.lock()
                        .unwrap()
                        .accept_invitation(&session(B, 11), I, 1, true, 11)
                        .is_ok()
                })
            });
            handles.map(|h| h.join().unwrap())
        });
        assert_eq!(accepted.iter().filter(|ok| **ok).count(), 1);
        let mut r = repo.lock().unwrap();
        assert!(r.get(&session(B, 11), RecordId(1), 11).is_ok());
        r.revoke_invitation(&session(B, 12), I, 2, 12).unwrap();
        assert!(r.get(&session(B, 12), RecordId(1), 12).is_err());
    }
    #[test]
    fn preview_excludes_unselected_and_shared_child_records() {
        let mut r = setup(true);
        r.create(
            &session(A, 10),
            NewRecord {
                id: RecordId(3),
                kind: RecordKind::Appointment,
                scopes: vec![Scope::Child(C), Scope::Child(D)],
                title: "Synthetic shared fixture".into(),
                due_at: None,
            },
            10,
        )
        .unwrap();
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        let impact = r.privacy_preview(&session(A, 11), I, 11).unwrap();
        assert_eq!(
            impact,
            vec![AccessImpact {
                id: RecordId(1),
                kind: RecordKind::Appointment,
                revision: 1,
                permission: Permission::Edit
            }]
        );
        assert!(r.privacy_preview(&session(B, 11), I, 11).is_err());
        assert!(r.get(&session(B, 11), RecordId(1), 11).is_err());
        assert!(r.get(&session(B, 11), RecordId(2), 11).is_ok());
        r.accept_invitation(&session(B, 12), I, 1, true, 12)
            .unwrap();
        // Independent grants and the pass cannot combine incomplete scopes.
        assert!(r.get(&session(B, 12), RecordId(3), 12).is_err());
        assert!(r.privacy_preview(&session(A, 12), I, 12).is_err());
    }
    #[test]
    fn preview_mixed_permissions_on_shared_record() {
        let mut r = setup(true);
        r.create(
            &session(A, 10),
            NewRecord {
                id: RecordId(3),
                kind: RecordKind::Appointment,
                scopes: vec![Scope::Child(C), Scope::Child(D)],
                title: "Synthetic shared fixture".into(),
                due_at: None,
            },
            10,
        )
        .unwrap();
        let mut o = offer(Permission::Edit);
        o.selections.push(Selection {
            child: D,
            category: Category::Schedule,
            permission: Permission::View,
        });
        r.offer_invitation(&session(A, 10), o, true, 10).unwrap();
        let impact = r.privacy_preview(&session(A, 11), I, 11).unwrap();
        assert_eq!(
            impact
                .iter()
                .map(|v| (v.id, v.permission))
                .collect::<Vec<_>>(),
            vec![
                (RecordId(1), Permission::Edit),
                (RecordId(2), Permission::View),
                (RecordId(3), Permission::View)
            ]
        );
        r.accept_invitation(&session(B, 12), I, 1, true, 12)
            .unwrap();
        for v in impact {
            assert!(r.get(&session(B, 12), v.id, 12).is_ok());
        }
        assert!(r
            .update(&session(B, 12), RecordId(3), 1, "Denied".into(), None, 12)
            .is_err());
    }
    #[test]
    fn issuer_grant_withdrawal_revokes_pending_and_accepted_passes() {
        let mut r = setup(true);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        let mut o = offer(Permission::View);
        o.id = InviteId(2);
        o.recipient = AccountId(3);
        r.offer_invitation(&session(A, 12), o, true, 12).unwrap();
        assert_eq!(r.withdraw_fixture_grant(0, 13).unwrap(), 2);
        assert_eq!(
            r.preview_invitation(&session(B, 13), I, 13).unwrap().state,
            State::Revoked
        );
        assert_eq!(
            r.preview_invitation(&session(AccountId(3), 13), InviteId(2), 13)
                .unwrap()
                .state,
            State::Revoked
        );
        assert!(r
            .accept_invitation(&session(AccountId(3), 14), InviteId(2), 2, true, 14)
            .is_err());
        assert!(r.get(&session(B, 13), RecordId(1), 13).is_err());
        assert!(r.get(&session(B, 13), RecordId(2), 13).is_ok());
        assert_eq!(r.withdraw_fixture_grant(0, 14).unwrap(), 0);
    }
    #[test]
    fn issuer_administrator_withdrawal_revokes_and_preserves_independent_grants() {
        let mut r = setup(true);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        assert_eq!(r.withdraw_fixture_administration(H, A, 12).unwrap(), 1);
        assert!(r.get(&session(B, 12), RecordId(1), 12).is_err());
        assert!(r.get(&session(B, 12), RecordId(2), 12).is_ok());
        assert!(r.get(&session(A, 12), RecordId(1), 12).is_ok());
        assert!(r.preview_invitation(&session(A, 12), I, 12).is_err());
        assert_eq!(
            r.preview_invitation(&session(B, 12), I, 12).unwrap().state,
            State::Revoked
        );
    }
    #[test]
    fn unrelated_withdrawal_and_backdated_event_do_not_revoke_pass() {
        let mut r = setup(true);
        r.offer_invitation(&session(A, 10), offer(Permission::Edit), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 12), I, 1, true, 12)
            .unwrap();
        assert_eq!(r.withdraw_fixture_grant(0, 11), Err(StoreError::Invalid));
        assert_eq!(r.withdraw_fixture_grant(1, 13).unwrap(), 0);
        assert_eq!(r.withdraw_fixture_grant(3, 13), Err(StoreError::Invalid));
        assert!(r.get(&session(B, 13), RecordId(1), 13).is_ok());
    }
    #[test]
    fn view_pass_does_not_unlock_independent_write_only_grant() {
        let mut write_only = grant(B, C, true);
        write_only.actions = [Action::Write].into_iter().collect();
        let mut r = Repository::from_collaboration_fixture(
            vec![(C, H)],
            vec![(H, A), (H, B)],
            vec![grant(A, C, true), write_only],
            vec![(H, A)],
        )
        .unwrap();
        r.create(
            &session(A, 10),
            NewRecord {
                id: RecordId(1),
                kind: RecordKind::Appointment,
                scopes: vec![Scope::Child(C)],
                title: "Synthetic fixture".into(),
                due_at: None,
            },
            10,
        )
        .unwrap();
        r.offer_invitation(&session(A, 10), offer(Permission::View), true, 10)
            .unwrap();
        r.accept_invitation(&session(B, 11), I, 1, true, 11)
            .unwrap();
        assert!(r.get(&session(B, 12), RecordId(1), 12).is_ok());
        assert!(r
            .update(&session(B, 12), RecordId(1), 1, "Denied".into(), None, 12)
            .is_err());
        assert!(r.change_history(&session(B, 12), RecordId(1), 12).is_err());
        assert!(r
            .create(
                &session(B, 12),
                NewRecord {
                    id: RecordId(2),
                    kind: RecordKind::Appointment,
                    scopes: vec![Scope::Child(C)],
                    title: "Denied".into(),
                    due_at: None
                },
                12
            )
            .is_err());
    }
}
