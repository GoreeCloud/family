//! Bounded synthetic repository, not a production persistence or authentication boundary.
use crate::collaboration::{
    Change, ChangeHistory, ChangeKind, EditOutcome, EditPatch, MAX_CHANGE_HISTORY,
};
use crate::{
    authorize, AccountId, Action, DataClass, Decision, Grant, HouseholdId, ProfileId, Scope,
    Session, Target,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RecordId(pub u128);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordKind {
    Appointment,
    Event,
    Task,
    Note,
    Reminder,
}
impl RecordKind {
    fn class(self) -> DataClass {
        match self {
            Self::Appointment | Self::Event | Self::Reminder => DataClass::Schedule,
            Self::Task => DataClass::Task,
            Self::Note => DataClass::Note,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordView {
    pub id: RecordId,
    pub kind: RecordKind,
    pub scopes: Vec<Scope>,
    pub revision: u64,
    pub title: String,
    pub due_at: Option<u64>,
}
#[derive(Clone)]
struct Record {
    household: HouseholdId,
    view: RecordView,
    changes: VecDeque<Change>,
}
impl Record {
    fn target(&self) -> Target {
        Target {
            household: self.household,
            scopes: self.view.scopes.clone(),
            class: self.view.kind.class(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    Unavailable,
    Invalid,
    Conflict,
    Capacity,
}
pub const MAX_RECORDS: usize = 256;
pub const MAX_TITLE_BYTES: usize = 240;

pub const MAX_GRAPH_DEPTH: u8 = 3;
pub const MAX_GRAPH_NODES: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GraphQuery {
    pub root: RecordId,
    pub child: Option<ProfileId>,
    pub depth: u8,
    pub limit: usize,
}
impl GraphQuery {
    pub fn valid(self) -> bool {
        (1..=MAX_GRAPH_DEPTH).contains(&self.depth) && (1..=MAX_GRAPH_NODES).contains(&self.limit)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphNode {
    pub record: RecordView,
    pub distance: u8,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphView {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<(RecordId, RecordId)>,
    /// Additional visible nodes within the requested depth were omitted by the node cap.
    pub truncated: bool,
}

pub struct NewRecord {
    pub id: RecordId,
    pub kind: RecordKind,
    pub scopes: Vec<Scope>,
    pub title: String,
    pub due_at: Option<u64>,
}

/// Trusted synthetic fixtures only. No client may construct grants or sessions in production.
/// All operations are synchronous; mutable borrowing serializes writes within this instance.
pub struct Repository {
    profiles: BTreeMap<ProfileId, HouseholdId>,
    memberships: BTreeSet<(HouseholdId, AccountId)>,
    grants: Vec<Grant>,
    records: BTreeMap<(HouseholdId, RecordId), Record>,
    links: BTreeSet<(HouseholdId, RecordId, RecordId)>,
}
impl Repository {
    pub fn from_fixture(
        profiles: Vec<(ProfileId, HouseholdId)>,
        memberships: Vec<(HouseholdId, AccountId)>,
        grants: Vec<Grant>,
    ) -> Result<Self, StoreError> {
        let count = profiles.len();
        let profiles: BTreeMap<_, _> = profiles.into_iter().collect();
        let memberships: BTreeSet<_> = memberships.into_iter().collect();
        if profiles.len() != count || grants.iter().any(|g| {
            !memberships.contains(&(g.household, g.account))
                || g.starts_at >= g.expires_at
                || matches!(g.scope, Scope::Child(id) if profiles.get(&id) != Some(&g.household))
        }) {
            return Err(StoreError::Invalid);
        }
        Ok(Self {
            profiles,
            memberships,
            grants,
            records: BTreeMap::new(),
            links: BTreeSet::new(),
        })
    }
    fn allowed(&self, session: &Session, record: &Record, action: Action, now: u64) -> bool {
        self.memberships
            .contains(&(session.household, session.account))
            && authorize(session, &record.target(), action, now, &self.grants) == Decision::Allow
    }
    fn valid_title(title: &str) -> bool {
        !title.trim().is_empty()
            && title.len() <= MAX_TITLE_BYTES
            && !title.chars().any(char::is_control)
    }
    fn resolve(
        &self,
        session: &Session,
        id: RecordId,
        action: Action,
        now: u64,
    ) -> Result<&Record, StoreError> {
        self.records
            .get(&(session.household, id))
            .filter(|r| self.allowed(session, r, action, now))
            .ok_or(StoreError::Unavailable)
    }
    pub fn create(
        &mut self,
        session: &Session,
        input: NewRecord,
        now: u64,
    ) -> Result<RecordView, StoreError> {
        if input.scopes.iter().any(
            |s| matches!(s, Scope::Child(id) if self.profiles.get(id) != Some(&session.household)),
        ) {
            return Err(StoreError::Unavailable);
        }
        let record = Record {
            household: session.household,
            changes: VecDeque::from([Change {
                revision: 1,
                actor: session.account,
                at: now,
                kind: ChangeKind::Created,
            }]),
            view: RecordView {
                id: input.id,
                kind: input.kind,
                scopes: input.scopes,
                revision: 1,
                title: input.title,
                due_at: input.due_at,
            },
        };
        if !self.allowed(session, &record, Action::Read, now)
            || !self.allowed(session, &record, Action::Write, now)
        {
            return Err(StoreError::Unavailable);
        }
        if !Self::valid_title(&record.view.title) {
            return Err(StoreError::Invalid);
        }
        let key = (session.household, record.view.id);
        if let Some(existing) = self.records.get(&key) {
            return Err(if self.allowed(session, existing, Action::Read, now) {
                StoreError::Conflict
            } else {
                StoreError::Unavailable
            });
        }
        if self
            .records
            .keys()
            .filter(|(h, _)| *h == session.household)
            .count()
            >= MAX_RECORDS
        {
            return Err(StoreError::Capacity);
        }
        let view = record.view.clone();
        self.records.insert(key, record);
        Ok(view)
    }
    /// Single-child, revision-bound transfer eligibility; no record content returned.
    pub(crate) fn transfer_eligible(
        &self,
        session: &Session,
        id: RecordId,
        child: ProfileId,
        revision: u64,
        now: u64,
    ) -> bool {
        self.resolve(session, id, Action::Read, now)
            .is_ok_and(|record| {
                record.view.scopes.as_slice() == [Scope::Child(child)]
                    && record.view.revision == revision
                    && self.allowed(session, record, Action::Export, now)
            })
    }
    pub fn get(&self, session: &Session, id: RecordId, now: u64) -> Result<RecordView, StoreError> {
        Ok(self.resolve(session, id, Action::Read, now)?.view.clone())
    }
    pub fn list(&self, session: &Session, child: Option<ProfileId>, now: u64) -> Vec<RecordView> {
        self.records
            .values()
            .filter(|r| {
                self.allowed(session, r, Action::Read, now)
                    && child.is_none_or(|id| r.view.scopes.contains(&Scope::Child(id)))
            })
            .map(|r| r.view.clone())
            .collect()
    }
    /// Update content only. Scope and class changes require a separate, reviewed operation.
    pub fn update(
        &mut self,
        session: &Session,
        id: RecordId,
        expected: u64,
        title: String,
        due_at: Option<u64>,
        now: u64,
    ) -> Result<RecordView, StoreError> {
        let record = self.resolve(session, id, Action::Read, now)?;
        if !self.allowed(session, record, Action::Write, now) {
            return Err(StoreError::Unavailable);
        }
        if record.view.revision != expected {
            return Err(StoreError::Conflict);
        }
        if !Self::valid_title(&title) {
            return Err(StoreError::Invalid);
        }
        let revision = expected.checked_add(1).ok_or(StoreError::Conflict)?;
        let record = self
            .records
            .get_mut(&(session.household, id))
            .ok_or(StoreError::Unavailable)?;
        let change = Change {
            revision,
            actor: session.account,
            at: now,
            kind: ChangeKind::Edited {
                title: record.view.title != title,
                due_at: record.view.due_at != due_at,
            },
        };
        if record.changes.len() >= MAX_CHANGE_HISTORY {
            record.changes.pop_front();
        }
        record.changes.push_back(change);
        record.view.title = title;
        record.view.due_at = due_at;
        record.view.revision = revision;
        Ok(record.view.clone())
    }
    /// Current read AND write grants are required for actor metadata.
    pub fn change_history(
        &self,
        session: &Session,
        id: RecordId,
        now: u64,
    ) -> Result<ChangeHistory, StoreError> {
        let record = self.resolve(session, id, Action::Read, now)?;
        if !self.allowed(session, record, Action::Write, now) {
            return Err(StoreError::Unavailable);
        }
        Ok(ChangeHistory {
            older_changes_omitted: record.changes.front().is_some_and(|c| c.revision > 1),
            changes: record.changes.iter().copied().collect(),
        })
    }
    /// Explicit field patch with optimistic concurrency. No hidden-field merge,
    /// automatic overwrite, scope change, or client-supplied editor identity.
    pub fn collaborative_edit(
        &mut self,
        session: &Session,
        patch: EditPatch,
        now: u64,
    ) -> Result<EditOutcome, StoreError> {
        if patch.expected_revision == 0
            || patch.expected_revision > crate::api::MAX_REVISION
            || (patch.title.is_none() && patch.due_at.is_none())
            || patch.title.as_ref().is_some_and(|t| !Self::valid_title(t))
            || patch
                .due_at
                .flatten()
                .is_some_and(|t| t > crate::api::MAX_DUE_TIMESTAMP)
        {
            return Err(StoreError::Invalid);
        }
        let record = self.resolve(session, patch.id, Action::Read, now)?;
        if !self.allowed(session, record, Action::Write, now) {
            return Err(StoreError::Unavailable);
        }
        let current = record.view.revision;
        if current != patch.expected_revision {
            return Ok(EditOutcome::Conflict {
                current_revision: current,
            });
        }
        let title = patch.title.unwrap_or_else(|| record.view.title.clone());
        let due_at = patch.due_at.unwrap_or(record.view.due_at);
        if title == record.view.title && due_at == record.view.due_at {
            return Ok(EditOutcome::Unchanged { revision: current });
        }
        if current >= crate::api::MAX_REVISION {
            return Err(StoreError::Unavailable);
        }
        let updated = self.update(session, patch.id, current, title, due_at, now)?;
        Ok(EditOutcome::Updated {
            revision: updated.revision,
        })
    }
    pub fn link(
        &mut self,
        session: &Session,
        a: RecordId,
        b: RecordId,
        now: u64,
    ) -> Result<(), StoreError> {
        for id in [a, b] {
            let record = self.resolve(session, id, Action::Read, now)?;
            if !self.allowed(session, record, Action::Write, now) {
                return Err(StoreError::Unavailable);
            }
        }
        if a == b {
            return Err(StoreError::Invalid);
        }
        let key = (session.household, a.min(b), a.max(b));
        if self.links.contains(&key) {
            return Ok(());
        }
        if self
            .links
            .iter()
            .filter(|(h, _, _)| *h == session.household)
            .count()
            >= MAX_RECORDS
        {
            return Err(StoreError::Capacity);
        }
        self.links.insert(key);
        Ok(())
    }
    /// Bounded breadth-first graph over records readable by this fixture session.
    /// A hidden or child-filtered record is never a traversal bridge.
    pub fn graph(
        &self,
        session: &Session,
        query: GraphQuery,
        now: u64,
    ) -> Result<GraphView, StoreError> {
        if !query.valid() {
            return Err(StoreError::Invalid);
        }
        let visible: BTreeMap<_, _> = self
            .list(session, query.child, now)
            .into_iter()
            .map(|record| (record.id, record))
            .collect();
        if !visible.contains_key(&query.root) {
            return Err(StoreError::Unavailable);
        }
        let mut adjacency: BTreeMap<RecordId, BTreeSet<RecordId>> = BTreeMap::new();
        for &(household, a, b) in &self.links {
            if household == session.household
                && visible.contains_key(&a)
                && visible.contains_key(&b)
            {
                adjacency.entry(a).or_default().insert(b);
                adjacency.entry(b).or_default().insert(a);
            }
        }
        let mut seen = BTreeSet::from([query.root]);
        let mut queue = VecDeque::from([(query.root, 0)]);
        let mut nodes = Vec::new();
        let mut truncated = false;
        while let Some((id, distance)) = queue.pop_front() {
            nodes.push(GraphNode {
                record: visible[&id].clone(),
                distance,
            });
            if distance >= query.depth {
                continue;
            }
            if let Some(neighbors) = adjacency.get(&id) {
                for &other in neighbors {
                    if seen.contains(&other) {
                        continue;
                    }
                    if seen.len() >= query.limit {
                        truncated = true;
                        continue;
                    }
                    seen.insert(other);
                    queue.push_back((other, distance + 1));
                }
            }
        }
        let edges = self
            .links
            .iter()
            .filter_map(|&(household, a, b)| {
                (household == session.household && seen.contains(&a) && seen.contains(&b))
                    .then_some((a, b))
            })
            .collect();
        Ok(GraphView {
            nodes,
            edges,
            truncated,
        })
    }
    pub fn related(
        &self,
        session: &Session,
        id: RecordId,
        now: u64,
    ) -> Result<Vec<RecordView>, StoreError> {
        self.resolve(session, id, Action::Read, now)?;
        Ok(self
            .links
            .iter()
            .filter_map(|&(h, a, b)| {
                if h != session.household {
                    return None;
                }
                let other = if a == id {
                    b
                } else if b == id {
                    a
                } else {
                    return None;
                };
                self.get(session, other, now).ok()
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: HouseholdId = HouseholdId(1);
    const H2: HouseholdId = HouseholdId(2);
    const A: AccountId = AccountId(1);
    const B: AccountId = AccountId(2);
    const C: ProfileId = ProfileId(1);
    const D: ProfileId = ProfileId(2);
    const E: ProfileId = ProfileId(3);
    fn session(account: AccountId, household: HouseholdId) -> Session {
        Session {
            account,
            household,
            active: true,
            step_up_at: None,
        }
    }
    fn grant(account: AccountId, household: HouseholdId, scope: Scope) -> Grant {
        Grant {
            account,
            household,
            scope,
            classes: [DataClass::Schedule, DataClass::Task, DataClass::Note]
                .into_iter()
                .collect(),
            actions: [Action::Read, Action::Write].into_iter().collect(),
            starts_at: 1,
            expires_at: 100,
            revoked: false,
        }
    }
    fn repo() -> Repository {
        Repository::from_fixture(
            vec![(C, H), (D, H), (E, H2)],
            vec![(H, A), (H, B), (H2, A)],
            vec![
                grant(A, H, Scope::Child(C)),
                grant(A, H, Scope::Child(D)),
                grant(A, H, Scope::Household),
                grant(B, H, Scope::Child(C)),
                grant(A, H2, Scope::Child(E)),
            ],
        )
        .unwrap()
    }
    fn input(id: u128, scopes: Vec<Scope>) -> NewRecord {
        NewRecord {
            id: RecordId(id),
            kind: RecordKind::Appointment,
            scopes,
            title: "Synthetic appointment".into(),
            due_at: Some(50),
        }
    }
    #[test]
    fn revision_and_conflict() {
        let mut r = repo();
        let s = session(A, H);
        let v = r.create(&s, input(1, vec![Scope::Child(C)]), 10).unwrap();
        assert_eq!(v.revision, 1);
        let v = r
            .update(&s, v.id, 1, "Updated fixture".into(), None, 10)
            .unwrap();
        assert_eq!(v.revision, 2);
        assert_eq!(
            r.update(&s, v.id, 1, "Stale".into(), None, 10),
            Err(StoreError::Conflict)
        );
        assert_eq!(r.get(&s, v.id, 10).unwrap(), v);
    }
    #[test]
    fn shared_record_hidden() {
        let mut r = repo();
        let a = session(A, H);
        let b = session(B, H);
        r.create(&a, input(1, vec![Scope::Child(C), Scope::Child(D)]), 10)
            .unwrap();
        assert!(r.list(&b, None, 10).is_empty());
        assert!(r.list(&b, Some(C), 10).is_empty());
        assert_eq!(r.get(&b, RecordId(1), 10), Err(StoreError::Unavailable));
        assert_eq!(r.list(&a, Some(C), 10).len(), 1);
    }
    #[test]
    fn other_household_hidden() {
        let mut r = repo();
        let a = session(A, H);
        let b = session(A, H2);
        r.create(&a, input(1, vec![Scope::Child(C)]), 10).unwrap();
        assert_eq!(r.get(&b, RecordId(1), 10), Err(StoreError::Unavailable));
        assert_eq!(
            r.create(&b, input(2, vec![Scope::Child(C)]), 10),
            Err(StoreError::Unavailable)
        );
        assert!(r.list(&b, None, 10).is_empty());
        r.create(&b, input(1, vec![Scope::Child(E)]), 10).unwrap();
        assert_eq!(
            r.get(&a, RecordId(1), 10).unwrap().scopes,
            vec![Scope::Child(C)]
        );
    }
    #[test]
    fn no_membership() {
        let mut r = repo();
        let s = session(AccountId(99), H);
        assert_eq!(
            r.create(&s, input(1, vec![Scope::Child(C)]), 10),
            Err(StoreError::Unavailable)
        );
        assert!(r.list(&s, None, 10).is_empty());
    }
    #[test]
    fn invalid_scope() {
        let mut r = repo();
        let s = session(A, H);
        for scopes in [
            vec![],
            vec![Scope::Child(C), Scope::Child(C)],
            vec![Scope::Household, Scope::Child(C)],
            vec![Scope::Child(ProfileId(99))],
        ] {
            assert_eq!(
                r.create(&s, input(1, scopes), 10),
                Err(StoreError::Unavailable)
            );
        }
    }
    #[test]
    fn household_not_child() {
        let mut r = repo();
        let s = session(A, H);
        r.create(&s, input(1, vec![Scope::Household]), 10).unwrap();
        assert!(r.list(&s, Some(C), 10).is_empty());
        assert!(r.list(&session(B, H), None, 10).is_empty());
    }
    #[test]
    fn expired_inactive_hidden() {
        let mut r = repo();
        let mut s = session(A, H);
        r.create(&s, input(1, vec![Scope::Child(C)]), 10).unwrap();
        assert!(r.list(&s, None, 100).is_empty());
        s.active = false;
        assert_eq!(r.get(&s, RecordId(1), 10), Err(StoreError::Unavailable));
    }
    #[test]
    fn hidden_collision() {
        let mut r = repo();
        r.create(&session(A, H), input(1, vec![Scope::Child(D)]), 10)
            .unwrap();
        assert_eq!(
            r.create(&session(B, H), input(1, vec![Scope::Child(C)]), 10),
            Err(StoreError::Unavailable)
        );
    }
    #[test]
    fn title_validation() {
        let mut r = repo();
        let s = session(A, H);
        for title in [
            " ".into(),
            "line\nbreak".into(),
            "x".repeat(MAX_TITLE_BYTES + 1),
        ] {
            let mut x = input(1, vec![Scope::Child(C)]);
            x.title = title;
            assert_eq!(r.create(&s, x, 10), Err(StoreError::Invalid));
        }
        assert!(r.list(&s, None, 10).is_empty());
    }
    #[test]
    fn link_no_disclosure() {
        let mut r = repo();
        let a = session(A, H);
        let b = session(B, H);
        r.create(&a, input(1, vec![Scope::Child(C)]), 10).unwrap();
        r.create(&a, input(2, vec![Scope::Child(D)]), 10).unwrap();
        assert_eq!(
            r.link(&b, RecordId(1), RecordId(2), 10),
            Err(StoreError::Unavailable)
        );
        r.link(&a, RecordId(1), RecordId(2), 10).unwrap();
        r.link(&a, RecordId(2), RecordId(1), 10).unwrap();
        assert_eq!(r.related(&a, RecordId(1), 10).unwrap().len(), 1);
        assert!(r.related(&b, RecordId(1), 10).unwrap().is_empty());
        assert_eq!(r.related(&b, RecordId(2), 10), Err(StoreError::Unavailable));
    }
    #[test]
    fn wrong_fixture_grant() {
        assert!(matches!(
            Repository::from_fixture(
                vec![(C, H)],
                vec![(H2, A)],
                vec![grant(A, H2, Scope::Child(C))]
            ),
            Err(StoreError::Invalid)
        ));
    }
    #[test]
    fn kind_permissions() {
        let mut g = grant(A, H, Scope::Child(C));
        g.classes = [DataClass::Task].into_iter().collect();
        let mut r = Repository::from_fixture(vec![(C, H)], vec![(H, A)], vec![g]).unwrap();
        let s = session(A, H);
        assert_eq!(
            r.create(&s, input(1, vec![Scope::Child(C)]), 10),
            Err(StoreError::Unavailable)
        );
        let mut x = input(1, vec![Scope::Child(C)]);
        x.kind = RecordKind::Task;
        assert!(r.create(&s, x, 10).is_ok());
    }
    #[test]
    fn read_only_no_mutation() {
        let mut g = grant(A, H, Scope::Child(C));
        g.actions = [Action::Read].into_iter().collect();
        let mut r = Repository::from_fixture(vec![(C, H)], vec![(H, A)], vec![g]).unwrap();
        assert_eq!(
            r.create(&session(A, H), input(1, vec![Scope::Child(C)]), 10),
            Err(StoreError::Unavailable)
        );
    }
    #[test]
    fn capacity() {
        let mut r = repo();
        let s = session(A, H);
        for i in 0..MAX_RECORDS {
            r.create(&s, input(i as u128, vec![Scope::Child(C)]), 10)
                .unwrap();
        }
        assert_eq!(
            r.create(&s, input(MAX_RECORDS as u128, vec![Scope::Child(C)]), 10),
            Err(StoreError::Capacity)
        );
        assert_eq!(r.list(&s, None, 10).len(), MAX_RECORDS);
    }
}
