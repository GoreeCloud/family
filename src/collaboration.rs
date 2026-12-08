//! Synthetic collaboration contracts; no actual multi-user sessions or sync.
use crate::{repository::RecordId, AccountId};

pub const MAX_CHANGE_HISTORY: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeKind {
    Created,
    Edited { title: bool, due_at: bool },
}

/// Content-free revision metadata; returned only to current authorized editors.
/// Account identifiers are private application metadata, not notification text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Change {
    pub revision: u64,
    pub actor: AccountId,
    pub at: u64,
    pub kind: ChangeKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangeHistory {
    pub changes: Vec<Change>,
    pub older_changes_omitted: bool,
}

/// None leaves a field unchanged. Some(None) clears the due date.
pub struct EditPatch {
    pub id: RecordId,
    pub expected_revision: u64,
    pub title: Option<String>,
    pub due_at: Option<Option<u64>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditOutcome {
    Updated {
        revision: u64,
    },
    Unchanged {
        revision: u64,
    },
    /// Visible only to a currently authorized editor. Fetch the record again
    /// and explicitly resolve; no automatic merge or forced overwrite.
    Conflict {
        current_revision: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::{NewRecord, RecordKind, Repository, StoreError};
    use crate::{Action, DataClass, Grant, HouseholdId, ProfileId, Scope, Session};
    const H: HouseholdId = HouseholdId(1);
    const C: ProfileId = ProfileId(10);
    const D: ProfileId = ProfileId(11);
    const A: AccountId = AccountId(1);
    const B: AccountId = AccountId(2);
    const R: RecordId = RecordId(1);
    fn session(account: AccountId, household: HouseholdId) -> Session {
        Session {
            account,
            household,
            active: true,
            step_up_at: None,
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
    fn setup(write: bool, shared: bool) -> Repository {
        let mut r = Repository::from_fixture(
            vec![(C, H), (D, H)],
            vec![(H, A), (H, B)],
            vec![grant(A, C, true), grant(A, D, true), grant(B, C, write)],
        )
        .unwrap();
        r.create(
            &session(A, H),
            NewRecord {
                id: R,
                kind: RecordKind::Appointment,
                scopes: if shared {
                    vec![Scope::Child(C), Scope::Child(D)]
                } else {
                    vec![Scope::Child(C)]
                },
                title: "Fictional appointment".into(),
                due_at: Some(20),
            },
            10,
        )
        .unwrap();
        r
    }
    fn patch(rev: u64, title: Option<&str>, due_at: Option<Option<u64>>) -> EditPatch {
        EditPatch {
            id: R,
            expected_revision: rev,
            title: title.map(str::to_owned),
            due_at,
        }
    }
    #[test]
    fn two_editors_share_record_and_history() {
        let mut r = setup(true, false);
        assert_eq!(
            r.collaborative_edit(
                &session(A, H),
                patch(1, Some("Updated appointment"), None),
                11
            ),
            Ok(EditOutcome::Updated { revision: 2 })
        );
        assert_eq!(
            r.collaborative_edit(&session(B, H), patch(2, None, Some(Some(30))), 12),
            Ok(EditOutcome::Updated { revision: 3 })
        );
        let v = r.get(&session(A, H), R, 12).unwrap();
        assert_eq!(v.title, "Updated appointment");
        assert_eq!(v.due_at, Some(30));
        let h = r.change_history(&session(B, H), R, 12).unwrap();
        assert_eq!(
            h.changes,
            vec![
                Change {
                    revision: 1,
                    actor: A,
                    at: 10,
                    kind: ChangeKind::Created
                },
                Change {
                    revision: 2,
                    actor: A,
                    at: 11,
                    kind: ChangeKind::Edited {
                        title: true,
                        due_at: false
                    }
                },
                Change {
                    revision: 3,
                    actor: B,
                    at: 12,
                    kind: ChangeKind::Edited {
                        title: false,
                        due_at: true
                    }
                }
            ]
        );
    }
    #[test]
    fn stale_edit_cannot_overwrite_and_requires_fresh_revision() {
        let mut r = setup(true, false);
        r.collaborative_edit(&session(A, H), patch(1, Some("First edit"), None), 11)
            .unwrap();
        assert_eq!(
            r.collaborative_edit(&session(B, H), patch(1, Some("Other edit"), None), 12),
            Ok(EditOutcome::Conflict {
                current_revision: 2
            })
        );
        assert_eq!(r.get(&session(A, H), R, 12).unwrap().title, "First edit");
        assert_eq!(
            r.change_history(&session(A, H), R, 12)
                .unwrap()
                .changes
                .len(),
            2
        );
        r.collaborative_edit(&session(B, H), patch(2, Some("Reviewed edit"), None), 13)
            .unwrap();
        assert_eq!(r.get(&session(A, H), R, 13).unwrap().title, "Reviewed edit");
    }
    #[test]
    fn clears_due_date_and_noop_does_not_increment() {
        let mut r = setup(true, false);
        assert_eq!(
            r.collaborative_edit(&session(B, H), patch(1, None, Some(None)), 11),
            Ok(EditOutcome::Updated { revision: 2 })
        );
        assert_eq!(r.get(&session(A, H), R, 11).unwrap().due_at, None);
        assert_eq!(
            r.collaborative_edit(&session(B, H), patch(2, None, Some(None)), 12),
            Ok(EditOutcome::Unchanged { revision: 2 })
        );
        assert_eq!(
            r.change_history(&session(A, H), R, 12)
                .unwrap()
                .changes
                .len(),
            2
        );
    }
    #[test]
    fn read_only_cannot_edit_or_see_editor_metadata() {
        let mut r = setup(false, false);
        assert!(r.get(&session(B, H), R, 11).is_ok());
        assert_eq!(
            r.collaborative_edit(&session(B, H), patch(99, Some("Denied"), None), 11),
            Err(StoreError::Unavailable)
        );
        assert_eq!(
            r.change_history(&session(B, H), R, 11),
            Err(StoreError::Unavailable)
        );
    }
    #[test]
    fn shared_child_scope_cross_household_and_missing_denied() {
        let mut r = setup(true, true);
        for s in [
            session(B, H),
            session(A, HouseholdId(2)),
            session(AccountId(99), H),
        ] {
            assert_eq!(
                r.collaborative_edit(&s, patch(1, Some("Denied"), None), 11),
                Err(StoreError::Unavailable)
            );
            assert_eq!(r.change_history(&s, R, 11), Err(StoreError::Unavailable));
        }
        let mut p = patch(1, Some("Missing"), None);
        p.id = RecordId(99);
        assert_eq!(
            r.collaborative_edit(&session(A, H), p, 11),
            Err(StoreError::Unavailable)
        );
    }
    #[test]
    fn expired_and_inactive_permissions_do_not_expose_conflict() {
        let mut r = setup(true, false);
        let mut s = session(B, H);
        s.active = false;
        assert_eq!(
            r.collaborative_edit(&s, patch(9, Some("Denied"), None), 11),
            Err(StoreError::Unavailable)
        );
        assert_eq!(
            r.change_history(&session(B, H), R, 1000),
            Err(StoreError::Unavailable)
        );
        assert_eq!(
            r.collaborative_edit(&session(B, H), patch(9, Some("Denied"), None), 1000),
            Err(StoreError::Unavailable)
        );
    }
    #[test]
    fn malformed_edits_leave_record_and_history_unchanged() {
        let mut r = setup(true, false);
        for p in [
            patch(0, Some("Invalid"), None),
            patch(1, None, None),
            patch(1, Some(""), None),
            patch(1, None, Some(Some(crate::api::MAX_DUE_TIMESTAMP + 1))),
        ] {
            assert_eq!(
                r.collaborative_edit(&session(A, H), p, 11),
                Err(StoreError::Invalid)
            );
        }
        assert_eq!(r.get(&session(A, H), R, 11).unwrap().revision, 1);
        assert_eq!(
            r.change_history(&session(A, H), R, 11)
                .unwrap()
                .changes
                .len(),
            1
        );
    }
    #[test]
    fn existing_update_path_is_attributed_and_bounded() {
        let mut r = setup(true, false);
        for n in 1..=40 {
            r.update(
                &session(B, H),
                R,
                n,
                format!("Fictional revision {n}"),
                None,
                10 + n,
            )
            .unwrap();
        }
        let h = r.change_history(&session(A, H), R, 60).unwrap();
        assert_eq!(h.changes.len(), MAX_CHANGE_HISTORY);
        assert!(h.older_changes_omitted);
        assert_eq!(h.changes.first().unwrap().revision, 10);
        assert_eq!(h.changes.last().unwrap().revision, 41);
        assert!(h.changes.iter().all(|c| c.actor == B));
    }
    #[test]
    fn simultaneous_editors_have_one_winner_and_one_conflict() {
        use std::sync::{Barrier, Mutex};
        let repository = Mutex::new(setup(true, false));
        let barrier = Barrier::new(2);
        let results = std::thread::scope(|scope| {
            let handles = [(A, "First editor"), (B, "Second editor")].map(|(account, title)| {
                let r = &repository;
                let b = &barrier;
                scope.spawn(move || {
                    b.wait();
                    r.lock()
                        .unwrap()
                        .collaborative_edit(&session(account, H), patch(1, Some(title), None), 11)
                        .unwrap()
                })
            });
            handles.map(|h| h.join().unwrap())
        });
        assert_eq!(
            results
                .iter()
                .filter(|o| **o == EditOutcome::Updated { revision: 2 })
                .count(),
            1
        );
        assert_eq!(
            results
                .iter()
                .filter(|o| **o
                    == EditOutcome::Conflict {
                        current_revision: 2
                    })
                .count(),
            1
        );
        let r = repository.lock().unwrap();
        assert_eq!(r.get(&session(A, H), R, 11).unwrap().revision, 2);
        assert_eq!(
            r.change_history(&session(A, H), R, 11)
                .unwrap()
                .changes
                .len(),
            2
        );
    }
}
