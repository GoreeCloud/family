//! Bounded synthetic repository, not a production persistence or authentication boundary.
use crate::collaboration::{
    Change, ChangeHistory, ChangeKind, EditOutcome, EditPatch, MAX_CHANGE_HISTORY,
};
use crate::invitations::{
    AccessImpact, Category, Invitation, InviteId, Offer, Permission, Preview, State,
    MAX_ACCESS_LIFETIME, MAX_INVITES, MAX_OFFER_LIFETIME, MAX_SELECTIONS,
};
use crate::{
    authorize, AccountId, Action, DataClass, Decision, Grant, HouseholdId, ProfileId, Scope,
    Session, Target,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[path = "parenting_access.rs"]
mod parenting_access;
use crate::parenting_plan::PlanScope;
pub use parenting_access::{ParentingAccessError, ParentingView, PlanClock};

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
    fixture_grant_count: usize,
    invitation_admins: BTreeSet<(HouseholdId, AccountId)>,
    invitations: BTreeMap<(HouseholdId, InviteId), Invitation>,
    records: BTreeMap<(HouseholdId, RecordId), Record>,
    links: BTreeSet<(HouseholdId, RecordId, RecordId)>,
    parenting_plans: BTreeMap<PlanScope, parenting_access::Entry>,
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
            fixture_grant_count: grants.len(),
            invitation_admins: BTreeSet::new(),
            invitations: BTreeMap::new(),
            grants,
            records: BTreeMap::new(),
            links: BTreeSet::new(),
            parenting_plans: BTreeMap::new(),
        })
    }
    /// Trusted fixture setup only: administrator designation is not an edit grant.
    pub fn from_collaboration_fixture(
        profiles: Vec<(ProfileId, HouseholdId)>,
        memberships: Vec<(HouseholdId, AccountId)>,
        grants: Vec<Grant>,
        admins: Vec<(HouseholdId, AccountId)>,
    ) -> Result<Self, StoreError> {
        let mut repo = Self::from_fixture(profiles, memberships, grants)?;
        if admins
            .iter()
            .any(|p| p.0 .0 == 0 || p.1 .0 == 0 || !repo.memberships.contains(p))
        {
            return Err(StoreError::Invalid);
        }
        repo.invitation_admins = admins.into_iter().collect();
        Ok(repo)
    }
    fn fresh_invitation_session(s: &Session, now: u64) -> bool {
        s.active
            && s.account.0 != 0
            && s.household.0 != 0
            && s.step_up_at
                .is_some_and(|t| t <= now && now - t <= crate::STEP_UP_MAX_AGE)
    }
    fn invitation_admin(&self, s: &Session, now: u64) -> bool {
        Self::fresh_invitation_session(s, now)
            && self.invitation_admins.contains(&(s.household, s.account))
            && self.memberships.contains(&(s.household, s.account))
    }
    fn invitation_covered(
        &self,
        h: HouseholdId,
        issuer: AccountId,
        offer: &Offer,
        now: u64,
    ) -> bool {
        self.invitation_admins.contains(&(h, issuer))
            && self.memberships.contains(&(h, issuer))
            && offer.selections.iter().all(|s| {
                let class = match s.category {
                    Category::Schedule => DataClass::Schedule,
                    Category::Task => DataClass::Task,
                    Category::Note => DataClass::Note,
                };
                self.profiles.get(&s.child) == Some(&h)
                    && [Action::Read, Action::Write]
                        .into_iter()
                        .filter(|a| *a == Action::Read || s.permission == Permission::Edit)
                        .all(|action| {
                            self.grants[..self.fixture_grant_count].iter().any(|g| {
                                g.account == issuer
                                    && g.household == h
                                    && g.scope == Scope::Child(s.child)
                                    && g.classes.contains(&class)
                                    && g.actions.contains(&action)
                                    && !g.revoked
                                    && g.starts_at <= now
                                    && g.expires_at >= offer.access_expires
                            })
                        })
            })
    }
    pub fn offer_invitation(
        &mut self,
        s: &Session,
        offer: Offer,
        confirmed: bool,
        now: u64,
    ) -> Result<Preview, StoreError> {
        if !self.invitation_admin(s, now) {
            return Err(StoreError::Unavailable);
        }
        if !confirmed
            || offer.id.0 == 0
            || offer.recipient.0 == 0
            || offer.recipient == s.account
            || offer.selections.is_empty()
            || offer.selections.len() > MAX_SELECTIONS
            || offer.selections.iter().any(|x| x.child.0 == 0)
            || offer
                .selections
                .iter()
                .map(|x| (x.child, x.category))
                .collect::<BTreeSet<_>>()
                .len()
                != offer.selections.len()
            || offer.offer_expires <= now
            || offer.offer_expires - now > MAX_OFFER_LIFETIME
            || offer.access_expires <= offer.offer_expires
            || offer.access_expires - now > MAX_ACCESS_LIFETIME
        {
            return Err(StoreError::Invalid);
        }
        if !self.invitation_covered(s.household, s.account, &offer, now) {
            return Err(StoreError::Unavailable);
        }
        let key = (s.household, offer.id);
        if self.invitations.contains_key(&key)
            || self.invitations.values().any(|i| {
                i.household == s.household
                    && i.offer.recipient == offer.recipient
                    && matches!(i.state_at(now), State::Pending | State::Accepted)
            })
        {
            return Err(StoreError::Unavailable);
        }
        if self
            .invitations
            .keys()
            .filter(|(h, _)| *h == s.household)
            .count()
            >= MAX_INVITES
        {
            return Err(StoreError::Capacity);
        }
        let invitation = Invitation {
            household: s.household,
            issuer: s.account,
            offer,
            revision: 1,
            state: State::Pending,
            changed_at: now,
            grants: vec![],
        };
        let preview = invitation.preview(now);
        self.invitations.insert(key, invitation);
        Ok(preview)
    }
    pub fn preview_invitation(
        &self,
        s: &Session,
        id: InviteId,
        now: u64,
    ) -> Result<Preview, StoreError> {
        let i = self
            .invitations
            .get(&(s.household, id))
            .ok_or(StoreError::Unavailable)?;
        if !Self::fresh_invitation_session(s, now)
            || now < i.changed_at
            || !(s.account == i.offer.recipient || self.invitation_admin(s, now))
        {
            return Err(StoreError::Unavailable);
        }
        Ok(i.preview(now))
    }
    fn pass_grants(i: &Invitation, now: u64) -> Vec<Grant> {
        i.offer
            .selections
            .iter()
            .map(|selection| Grant {
                account: i.offer.recipient,
                household: i.household,
                scope: Scope::Child(selection.child),
                classes: [match selection.category {
                    Category::Schedule => DataClass::Schedule,
                    Category::Task => DataClass::Task,
                    Category::Note => DataClass::Note,
                }]
                .into_iter()
                .collect(),
                actions: if selection.permission == Permission::Edit {
                    [Action::Read, Action::Write].into_iter().collect()
                } else {
                    [Action::Read].into_iter().collect()
                },
                starts_at: now,
                expires_at: i.offer.access_expires,
                revoked: false,
            })
            .collect()
    }
    /// Preview only the pass's own proposed record permissions, not the
    /// recipient's independent grants. No data or membership is changed.
    pub fn privacy_preview(
        &self,
        s: &Session,
        id: InviteId,
        now: u64,
    ) -> Result<Vec<AccessImpact>, StoreError> {
        let i = self
            .invitations
            .get(&(s.household, id))
            .ok_or(StoreError::Unavailable)?;
        if !self.invitation_admin(s, now)
            || s.account != i.issuer
            || now < i.changed_at
            || i.state_at(now) != State::Pending
            || !self.invitation_covered(i.household, i.issuer, &i.offer, now)
        {
            return Err(StoreError::Unavailable);
        }
        let proposed = Self::pass_grants(i, now);
        let recipient = Session {
            account: i.offer.recipient,
            household: i.household,
            active: true,
            step_up_at: None,
        };
        Ok(self
            .records
            .values()
            .filter_map(|record| {
                let target = record.target();
                if !self.allowed(s, record, Action::Read, now)
                    || authorize(&recipient, &target, Action::Read, now, &proposed)
                        != Decision::Allow
                {
                    return None;
                }
                let edit = self.allowed(s, record, Action::Write, now)
                    && authorize(&recipient, &target, Action::Write, now, &proposed)
                        == Decision::Allow;
                Some(AccessImpact {
                    id: record.view.id,
                    kind: record.view.kind,
                    revision: record.view.revision,
                    permission: if edit {
                        Permission::Edit
                    } else {
                        Permission::View
                    },
                })
            })
            .collect())
    }
    /// Trusted fixture authority synchronization, NOT a client/admin API.
    /// Index denotes a complete original fixture grant. No new grants are
    /// created here. Independent recipient grants are unaffected.
    pub fn withdraw_fixture_grant(&mut self, index: usize, now: u64) -> Result<usize, StoreError> {
        if index >= self.fixture_grant_count {
            return Err(StoreError::Invalid);
        }
        let g = &self.grants[index];
        let (h, issuer) = (g.household, g.account);
        self.check_authority_time(h, issuer, now)?;
        self.grants[index].revoked = true;
        Ok(self.invalidate_unsupported_passes(h, issuer, now))
    }
    /// Trusted fixture authority synchronization, NOT a client/admin API.
    pub fn withdraw_fixture_administration(
        &mut self,
        h: HouseholdId,
        issuer: AccountId,
        now: u64,
    ) -> Result<usize, StoreError> {
        if !self.invitation_admins.contains(&(h, issuer)) {
            return Err(StoreError::Unavailable);
        }
        self.check_authority_time(h, issuer, now)?;
        self.invitation_admins.remove(&(h, issuer));
        Ok(self.invalidate_unsupported_passes(h, issuer, now))
    }
    fn check_authority_time(
        &self,
        h: HouseholdId,
        issuer: AccountId,
        now: u64,
    ) -> Result<(), StoreError> {
        if self
            .invitations
            .values()
            .any(|i| i.household == h && i.issuer == issuer && now < i.changed_at)
        {
            return Err(StoreError::Invalid);
        }
        Ok(())
    }
    fn invalidate_unsupported_passes(
        &mut self,
        h: HouseholdId,
        issuer: AccountId,
        now: u64,
    ) -> usize {
        let invalid: Vec<_> = self
            .invitations
            .iter()
            .filter(|(_, i)| {
                i.household == h
                    && i.issuer == issuer
                    && matches!(i.state_at(now), State::Pending | State::Accepted)
                    && !self.invitation_covered(h, issuer, &i.offer, now)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in &invalid {
            if let Some(i) = self.invitations.get_mut(key) {
                for &index in &i.grants {
                    self.grants[index].revoked = true;
                }
                i.state = State::Revoked;
                i.revision += 1;
                i.changed_at = now;
            }
        }
        invalid.len()
    }
    pub fn accept_invitation(
        &mut self,
        s: &Session,
        id: InviteId,
        expected: u64,
        confirmed: bool,
        now: u64,
    ) -> Result<Preview, StoreError> {
        let key = (s.household, id);
        let i = self.invitations.get(&key).ok_or(StoreError::Unavailable)?;
        if !confirmed
            || !Self::fresh_invitation_session(s, now)
            || s.account != i.offer.recipient
            || i.revision != expected
            || now < i.changed_at
            || i.state_at(now) != State::Pending
            || !self.invitation_covered(i.household, i.issuer, &i.offer, now)
        {
            return Err(StoreError::Unavailable);
        }
        let new_grants = Self::pass_grants(i, now);
        let indices = (self.grants.len()..self.grants.len() + new_grants.len()).collect();
        self.memberships.insert((s.household, s.account));
        self.grants.extend(new_grants);
        let i = self
            .invitations
            .get_mut(&key)
            .ok_or(StoreError::Unavailable)?;
        i.grants = indices;
        i.state = State::Accepted;
        i.revision += 1;
        i.changed_at = now;
        Ok(i.preview(now))
    }
    pub fn revoke_invitation(
        &mut self,
        s: &Session,
        id: InviteId,
        expected: u64,
        now: u64,
    ) -> Result<Preview, StoreError> {
        let admin = self.invitation_admin(s, now);
        let i = self
            .invitations
            .get_mut(&(s.household, id))
            .ok_or(StoreError::Unavailable)?;
        if !Self::fresh_invitation_session(s, now)
            || (!admin && s.account != i.offer.recipient)
            || i.revision != expected
            || now < i.changed_at
            || !matches!(i.state, State::Pending | State::Accepted)
        {
            return Err(StoreError::Unavailable);
        }
        for &index in &i.grants {
            self.grants[index].revoked = true;
        }
        i.state = State::Revoked;
        i.revision += 1;
        i.changed_at = now;
        Ok(i.preview(now))
    }
    fn allowed(&self, session: &Session, record: &Record, action: Action, now: u64) -> bool {
        if !self
            .memberships
            .contains(&(session.household, session.account))
        {
            return false;
        }
        let target = record.target();
        // Never compose incomplete scope coverage across independent grants and
        // a Sharing Pass. Non-read authority must include read in the same source.
        let permits = |grants: &[Grant]| {
            authorize(session, &target, action, now, grants) == Decision::Allow
                && (action == Action::Read
                    || authorize(session, &target, Action::Read, now, grants) == Decision::Allow)
        };
        if permits(&self.grants[..self.fixture_grant_count]) {
            return true;
        }
        self.invitations.values().any(|i| {
            if i.household != session.household
                || i.offer.recipient != session.account
                || i.state_at(now) != State::Accepted
                || now < i.changed_at
                || !self.invitation_covered(i.household, i.issuer, &i.offer, now)
            {
                return false;
            }
            // Acceptance appends one contiguous grant set. The range is private
            // repository metadata and never supplied by a request.
            let Some(first) = i.grants.first().copied() else {
                return false;
            };
            let Some(end) = first.checked_add(i.grants.len()) else {
                return false;
            };
            self.grants.get(first..end).is_some_and(permits)
        })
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
