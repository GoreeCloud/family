//! Transport-neutral synthetic API contract. No HTTP listener or production identity.
use crate::collaboration::{ChangeHistory, EditOutcome, EditPatch};
use crate::repository::{
    GraphQuery, GraphView, NewRecord, RecordId, RecordKind, RecordView, Repository, StoreError,
    MAX_TITLE_BYTES,
};
use crate::{ProfileId, Scope, Session};
use std::collections::BTreeSet;

pub const MAX_PAGE_SIZE: usize = 50;
pub const MAX_REVISION: u64 = i64::MAX as u64;
pub const MAX_DUE_TIMESTAMP: u64 = 253_402_300_799; // 9999-12-31 UTC, inclusive.

#[derive(Clone, Copy)]
pub struct PageRequest {
    pub after: Option<RecordId>,
    pub limit: usize,
}
pub struct Page {
    pub records: Vec<RecordView>,
    pub next_after: Option<RecordId>,
}

pub const MAX_CREATE_CHILDREN: usize = 64;

/// Explicit household-only or child scope; never a wildcard.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CreateScope {
    Household,
    Children(Vec<ProfileId>),
}
pub struct CreateRecord {
    pub kind: RecordKind,
    pub scope: CreateScope,
    pub title: String,
    pub due_at: Option<u64>,
}

pub enum Request {
    Patch(EditPatch),
    History {
        id: RecordId,
    },
    Create(CreateRecord),
    Graph {
        query: GraphQuery,
    },
    Get {
        id: RecordId,
    },
    List {
        child: Option<ProfileId>,
        page: PageRequest,
    },
    Related {
        id: RecordId,
        page: PageRequest,
    },
    Update {
        id: RecordId,
        expected_revision: u64,
        title: String,
        due_at: Option<u64>,
    },
}
pub enum Response {
    Patched(EditOutcome),
    History(ChangeHistory),
    Created { id: RecordId, revision: u64 },
    Graph(GraphView),
    Record(RecordView),
    Page(Page),
    Updated { revision: u64 },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApiError {
    InvalidRequest,
    Unavailable,
    BackendUnavailable,
}

/// Implementations must scope every operation to the current trusted principal.
/// No caller-supplied account, household, class or grants are accepted by Request.
/// Future SQL implementation must bind parameters, not interpolate user input,
/// and must preserve unavailable semantics for missing, denied and stale writes.
pub trait ScopedStorage {
    fn patch(&mut self, input: EditPatch) -> Result<EditOutcome, ApiError>;
    fn history(&mut self, id: RecordId) -> Result<ChangeHistory, ApiError>;
    /// The adapter allocates the identifier, not the request.
    fn create(&mut self, input: CreateRecord) -> Result<RecordId, ApiError>;
    fn graph(&mut self, query: GraphQuery) -> Result<GraphView, ApiError>;
    fn get(&mut self, id: RecordId) -> Result<RecordView, ApiError>;
    fn list(&mut self, child: Option<ProfileId>, page: PageRequest) -> Result<Page, ApiError>;
    fn related(&mut self, id: RecordId, page: PageRequest) -> Result<Page, ApiError>;
    fn update(
        &mut self,
        id: RecordId,
        expected_revision: u64,
        title: String,
        due_at: Option<u64>,
    ) -> Result<u64, ApiError>;
}

pub(crate) fn validate_page(page: PageRequest) -> Result<(), ApiError> {
    if (1..=MAX_PAGE_SIZE).contains(&page.limit) {
        Ok(())
    } else {
        Err(ApiError::InvalidRequest)
    }
}

pub(crate) fn validate_content(title: &str, due_at: Option<u64>) -> Result<(), ApiError> {
    if title.trim().is_empty()
        || title.len() > MAX_TITLE_BYTES
        || title.chars().any(char::is_control)
        || due_at.is_some_and(|t| t > MAX_DUE_TIMESTAMP)
    {
        return Err(ApiError::InvalidRequest);
    }
    Ok(())
}
pub(crate) fn normalize_create(mut input: CreateRecord) -> Result<CreateRecord, ApiError> {
    validate_content(&input.title, input.due_at)?;
    if let CreateScope::Children(ref mut ids) = input.scope {
        if ids.is_empty()
            || ids.len() > MAX_CREATE_CHILDREN
            || ids.iter().any(|id| id.0 == 0)
            || ids.iter().copied().collect::<BTreeSet<_>>().len() != ids.len()
        {
            return Err(ApiError::InvalidRequest);
        }
        ids.sort_unstable();
    }
    Ok(input)
}

pub(crate) fn validate_patch(input: &EditPatch) -> Result<(), ApiError> {
    if input.id.0 == 0
        || input.expected_revision == 0
        || input.expected_revision > MAX_REVISION
        || (input.title.is_none() && input.due_at.is_none())
    {
        return Err(ApiError::InvalidRequest);
    }
    validate_content(
        input.title.as_deref().unwrap_or("unchanged"),
        input.due_at.flatten(),
    )
}
pub(crate) fn validate_history_id(id: RecordId) -> Result<(), ApiError> {
    if id.0 == 0 {
        Err(ApiError::InvalidRequest)
    } else {
        Ok(())
    }
}
/// Validate and normalize before acquiring a database connection.
pub(crate) fn prepare_request(request: Request) -> Result<Request, ApiError> {
    match request {
        Request::Patch(ref input) => {
            validate_patch(input)?;
            Ok(request)
        }
        Request::History { id } => {
            validate_history_id(id)?;
            Ok(request)
        }
        Request::Create(input) => normalize_create(input).map(Request::Create),
        Request::Graph { query } if !query.valid() => Err(ApiError::InvalidRequest),
        Request::List { page, .. } | Request::Related { page, .. } => {
            validate_page(page)?;
            Ok(request)
        }
        Request::Update {
            expected_revision,
            ref title,
            due_at,
            ..
        } => {
            if expected_revision == 0 || expected_revision > MAX_REVISION {
                return Err(ApiError::InvalidRequest);
            }
            validate_content(title, due_at)?;
            Ok(request)
        }
        other => Ok(other),
    }
}
/// The adapter must already be bound to a trusted, current request context.
/// Validation occurs before storage access. Public error mapping must be uniform.
pub fn dispatch(storage: &mut impl ScopedStorage, request: Request) -> Result<Response, ApiError> {
    match request {
        Request::Patch(input) => {
            validate_patch(&input)?;
            storage.patch(input).map(Response::Patched)
        }
        Request::History { id } => {
            validate_history_id(id)?;
            storage.history(id).map(Response::History)
        }
        Request::Create(input) => {
            let input = normalize_create(input)?;
            let id = storage.create(input)?;
            Ok(Response::Created { id, revision: 1 })
        }
        Request::Graph { query } => {
            if !query.valid() {
                return Err(ApiError::InvalidRequest);
            }
            storage.graph(query).map(Response::Graph)
        }
        Request::Get { id } => storage.get(id).map(Response::Record),
        Request::List { child, page } => {
            validate_page(page)?;
            storage.list(child, page).map(Response::Page)
        }
        Request::Related { id, page } => {
            validate_page(page)?;
            storage.related(id, page).map(Response::Page)
        }
        Request::Update {
            id,
            expected_revision,
            title,
            due_at,
        } => {
            if expected_revision == 0 || expected_revision > MAX_REVISION {
                return Err(ApiError::InvalidRequest);
            }
            validate_content(&title, due_at)?;
            storage
                .update(id, expected_revision, title, due_at)
                .map(|revision| Response::Updated { revision })
        }
    }
}

fn unavailable(error: StoreError) -> ApiError {
    match error {
        StoreError::Unavailable | StoreError::Conflict => ApiError::Unavailable,
        StoreError::Invalid => ApiError::InvalidRequest,
        StoreError::Capacity => ApiError::BackendUnavailable,
    }
}

fn paginate(mut visible: Vec<RecordView>, page: PageRequest) -> Result<Page, ApiError> {
    validate_page(page)?;
    visible.sort_unstable_by_key(|r| r.id);
    visible.retain(|r| page.after.is_none_or(|after| r.id > after));
    let more = visible.len() > page.limit;
    visible.truncate(page.limit);
    let next_after = if more {
        visible.last().map(|r| r.id)
    } else {
        None
    };
    Ok(Page {
        records: visible,
        next_after,
    })
}

/// Borrowed, request-local synthetic adapter; session and time must come from
/// trusted fixtures. Not a production authentication boundary.
pub struct FixtureAdapter<'a> {
    repository: &'a mut Repository,
    session: &'a Session,
    now: u64,
    create_id: Option<RecordId>,
}
impl<'a> FixtureAdapter<'a> {
    pub fn new(repository: &'a mut Repository, session: &'a Session, now: u64) -> Self {
        Self {
            repository,
            session,
            now,
            create_id: None,
        }
    }
    /// Inject one trusted fixture ID; not a random generator or client input.
    /// A fresh adapter/allocation is required for another attempt.
    pub fn with_create_id(mut self, id: RecordId) -> Self {
        self.create_id = Some(id);
        self
    }
}
impl ScopedStorage for FixtureAdapter<'_> {
    fn patch(&mut self, input: EditPatch) -> Result<EditOutcome, ApiError> {
        validate_patch(&input)?;
        self.repository
            .collaborative_edit(self.session, input, self.now)
            .map_err(unavailable)
    }
    fn history(&mut self, id: RecordId) -> Result<ChangeHistory, ApiError> {
        validate_history_id(id)?;
        self.repository
            .change_history(self.session, id, self.now)
            .map_err(unavailable)
    }

    fn create(&mut self, input: CreateRecord) -> Result<RecordId, ApiError> {
        let input = normalize_create(input)?;
        let id = self
            .create_id
            .take()
            .filter(|id| id.0 != 0)
            .ok_or(ApiError::BackendUnavailable)?;
        let scopes = match input.scope {
            CreateScope::Household => vec![Scope::Household],
            CreateScope::Children(ids) => ids.into_iter().map(Scope::Child).collect(),
        };
        self.repository
            .create(
                self.session,
                NewRecord {
                    id,
                    kind: input.kind,
                    scopes,
                    title: input.title,
                    due_at: input.due_at,
                },
                self.now,
            )
            .map_err(|e| match e {
                StoreError::Invalid => ApiError::InvalidRequest,
                StoreError::Unavailable | StoreError::Conflict | StoreError::Capacity => {
                    ApiError::Unavailable
                }
            })?;
        Ok(id)
    }
    fn graph(&mut self, query: GraphQuery) -> Result<GraphView, ApiError> {
        self.repository
            .graph(self.session, query, self.now)
            .map_err(unavailable)
    }
    fn get(&mut self, id: RecordId) -> Result<RecordView, ApiError> {
        self.repository
            .get(self.session, id, self.now)
            .map_err(unavailable)
    }
    fn list(&mut self, child: Option<ProfileId>, page: PageRequest) -> Result<Page, ApiError> {
        paginate(self.repository.list(self.session, child, self.now), page)
    }
    fn related(&mut self, id: RecordId, page: PageRequest) -> Result<Page, ApiError> {
        paginate(
            self.repository
                .related(self.session, id, self.now)
                .map_err(unavailable)?,
            page,
        )
    }
    fn update(
        &mut self,
        id: RecordId,
        expected_revision: u64,
        title: String,
        due_at: Option<u64>,
    ) -> Result<u64, ApiError> {
        if expected_revision >= MAX_REVISION {
            return Err(ApiError::Unavailable);
        }
        self.repository
            .update(self.session, id, expected_revision, title, due_at, self.now)
            .map(|view| view.revision)
            .map_err(unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccountId, Action, DataClass, Grant, HouseholdId};
    const H: HouseholdId = HouseholdId(1);
    const H2: HouseholdId = HouseholdId(2);
    const A: AccountId = AccountId(1);
    const B: AccountId = AccountId(2);
    const C: ProfileId = ProfileId(1);
    const D: ProfileId = ProfileId(2);
    fn session(account: AccountId, household: HouseholdId) -> Session {
        Session {
            account,
            household,
            active: true,
            step_up_at: None,
        }
    }
    fn grant(account: AccountId, scope: Scope, write: bool) -> Grant {
        Grant {
            account,
            household: H,
            scope,
            classes: [DataClass::Schedule].into_iter().collect(),
            actions: if write {
                [Action::Read, Action::Write].into_iter().collect()
            } else {
                [Action::Read].into_iter().collect()
            },
            starts_at: 1,
            expires_at: 100,
            revoked: false,
        }
    }
    fn setup() -> Repository {
        let mut r = Repository::from_fixture(
            vec![(C, H), (D, H)],
            vec![(H, A), (H, B), (H2, A)],
            vec![
                grant(A, Scope::Child(C), true),
                grant(A, Scope::Child(D), true),
                grant(B, Scope::Child(C), false),
            ],
        )
        .unwrap();
        let owner = session(A, H);
        for (id, scopes) in [
            (1, vec![Scope::Child(C)]),
            (2, vec![Scope::Child(D)]),
            (3, vec![Scope::Child(C), Scope::Child(D)]),
            (4, vec![Scope::Child(C)]),
            (5, vec![Scope::Child(D)]),
        ] {
            r.create(
                &owner,
                NewRecord {
                    id: RecordId(id),
                    kind: RecordKind::Appointment,
                    scopes,
                    title: "Synthetic fixture".into(),
                    due_at: None,
                },
                10,
            )
            .unwrap();
        }
        for other in [2, 4, 5] {
            r.link(&owner, RecordId(1), RecordId(other), 10).unwrap();
        }
        r
    }
    fn page(after: Option<u128>, limit: usize) -> PageRequest {
        PageRequest {
            after: after.map(RecordId),
            limit,
        }
    }
    fn ids(response: Response) -> (Vec<u128>, Option<RecordId>) {
        match response {
            Response::Page(p) => (p.records.iter().map(|r| r.id.0).collect(), p.next_after),
            _ => panic!("expected page"),
        }
    }
    fn err(result: Result<Response, ApiError>) -> ApiError {
        result.err().expect("expected rejection")
    }
    #[test]
    fn visible_pagination_not_hidden_count() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::List {
                    child: None,
                    page: page(None, 1)
                }
            )
            .unwrap()),
            (vec![1], Some(RecordId(1)))
        );
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::List {
                    child: None,
                    page: page(Some(1), 1)
                }
            )
            .unwrap()),
            (vec![4], None)
        );
    }
    #[test]
    fn child_filter_and_shared_scope() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::List {
                    child: Some(C),
                    page: page(None, 50)
                }
            )
            .unwrap()),
            (vec![1, 4], None)
        );
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::List {
                    child: Some(D),
                    page: page(None, 50)
                }
            )
            .unwrap()),
            (vec![], None)
        );
    }
    #[test]
    fn related_pagination_filters_first() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::Related {
                    id: RecordId(1),
                    page: page(None, 1)
                }
            )
            .unwrap()),
            (vec![4], None)
        );
        assert_eq!(
            err(dispatch(
                &mut a,
                Request::Related {
                    id: RecordId(2),
                    page: page(None, 1)
                }
            )),
            ApiError::Unavailable
        );
    }
    #[test]
    fn missing_and_forbidden_same() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        for id in [2, 3, 99] {
            assert_eq!(
                err(dispatch(&mut a, Request::Get { id: RecordId(id) })),
                ApiError::Unavailable
            );
        }
    }
    fn update(id: u128, rev: u64, title: &str, due: Option<u64>) -> Request {
        Request::Update {
            id: RecordId(id),
            expected_revision: rev,
            title: title.into(),
            due_at: due,
        }
    }
    #[test]
    fn update_returns_revision_only_and_stale_is_unavailable() {
        let mut r = setup();
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert!(matches!(
            dispatch(&mut a, update(1, 1, "Changed", Some(200))).unwrap(),
            Response::Updated { revision: 2 }
        ));
        assert_eq!(
            err(dispatch(&mut a, update(1, 1, "Stale", None))),
            ApiError::Unavailable
        );
        assert_eq!(
            err(dispatch(&mut a, update(99, 1, "Missing", None))),
            ApiError::Unavailable
        );
        match dispatch(&mut a, Request::Get { id: RecordId(1) }).unwrap() {
            Response::Record(r) => {
                assert_eq!(r.title, "Changed");
                assert_eq!(r.revision, 2);
                assert_eq!(r.due_at, Some(200));
            }
            _ => panic!("record"),
        }
    }
    #[test]
    fn read_only_cannot_update() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        for id in [1, 2, 99] {
            assert_eq!(
                err(dispatch(&mut a, update(id, 1, "Blocked", None))),
                ApiError::Unavailable
            );
        }
    }
    #[test]
    fn tenant_and_expiry_filter() {
        let mut r = setup();
        let s = session(A, H2);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::List {
                    child: None,
                    page: page(None, 50)
                }
            )
            .unwrap()),
            (vec![], None)
        );
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 100);
        assert_eq!(
            err(dispatch(&mut a, Request::Get { id: RecordId(1) })),
            ApiError::Unavailable
        );
    }
    #[test]
    fn invalid_input_never_calls_storage() {
        struct Unreachable;
        impl ScopedStorage for Unreachable {
            fn patch(&mut self, _: EditPatch) -> Result<EditOutcome, ApiError> {
                panic!("storage called")
            }
            fn history(&mut self, _: RecordId) -> Result<ChangeHistory, ApiError> {
                panic!("storage called")
            }

            fn create(&mut self, _: CreateRecord) -> Result<RecordId, ApiError> {
                panic!("storage called")
            }
            fn graph(&mut self, _: GraphQuery) -> Result<GraphView, ApiError> {
                panic!("storage called")
            }
            fn get(&mut self, _: RecordId) -> Result<RecordView, ApiError> {
                panic!("storage called")
            }
            fn list(&mut self, _: Option<ProfileId>, _: PageRequest) -> Result<Page, ApiError> {
                panic!("storage called")
            }
            fn related(&mut self, _: RecordId, _: PageRequest) -> Result<Page, ApiError> {
                panic!("storage called")
            }
            fn update(
                &mut self,
                _: RecordId,
                _: u64,
                _: String,
                _: Option<u64>,
            ) -> Result<u64, ApiError> {
                panic!("storage called")
            }
        }
        let mut a = Unreachable;
        for scope in [
            CreateScope::Children(vec![]),
            CreateScope::Children(vec![C, C]),
            CreateScope::Children(vec![ProfileId(0)]),
            CreateScope::Children((1..=65).map(ProfileId).collect()),
        ] {
            assert_eq!(
                err(dispatch(&mut a, create(scope, "Valid", None))),
                ApiError::InvalidRequest
            );
        }
        for title in ["", "   ", "\n"] {
            assert_eq!(
                err(dispatch(
                    &mut a,
                    create(CreateScope::Children(vec![C]), title, None)
                )),
                ApiError::InvalidRequest
            );
        }
        assert_eq!(
            err(dispatch(
                &mut a,
                create(CreateScope::Children(vec![C]), &"é".repeat(121), None)
            )),
            ApiError::InvalidRequest
        );
        assert_eq!(
            err(dispatch(
                &mut a,
                create(
                    CreateScope::Children(vec![C]),
                    "Valid",
                    Some(MAX_DUE_TIMESTAMP + 1)
                )
            )),
            ApiError::InvalidRequest
        );
        for (depth, limit) in [(0, 1), (4, 1), (1, 0), (1, 33)] {
            assert_eq!(
                err(dispatch(
                    &mut a,
                    Request::Graph {
                        query: GraphQuery {
                            root: RecordId(1),
                            child: None,
                            depth,
                            limit
                        }
                    }
                )),
                ApiError::InvalidRequest
            );
        }
        for limit in [0, 51, usize::MAX] {
            assert_eq!(
                err(dispatch(
                    &mut a,
                    Request::List {
                        child: None,
                        page: page(None, limit)
                    }
                )),
                ApiError::InvalidRequest
            );
        }
        assert_eq!(
            err(dispatch(
                &mut a,
                Request::Related {
                    id: RecordId(1),
                    page: page(None, 0)
                }
            )),
            ApiError::InvalidRequest
        );
        for req in [
            update(1, 0, "Valid", None),
            update(1, u64::MAX, "Valid", None),
            update(1, 1, " ", None),
            update(1, 1, "line\nbreak", None),
            update(1, 1, &"x".repeat(MAX_TITLE_BYTES + 1), None),
            update(1, 1, "Valid", Some(MAX_DUE_TIMESTAMP + 1)),
        ] {
            assert_eq!(err(dispatch(&mut a, req)), ApiError::InvalidRequest);
        }
    }
    #[test]
    fn final_page_at_end() {
        let mut r = setup();
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert_eq!(
            ids(dispatch(
                &mut a,
                Request::List {
                    child: None,
                    page: page(Some(5), 1)
                }
            )
            .unwrap()),
            (vec![], None)
        );
    }
    fn graph_request(root: u128, child: Option<ProfileId>, depth: u8, limit: usize) -> Request {
        Request::Graph {
            query: GraphQuery {
                root: RecordId(root),
                child,
                depth,
                limit,
            },
        }
    }
    fn graph_result(response: Response) -> GraphView {
        match response {
            Response::Graph(g) => g,
            _ => panic!("expected graph"),
        }
    }
    fn graph_ids(g: &GraphView) -> Vec<(u128, u8)> {
        g.nodes
            .iter()
            .map(|n| (n.record.id.0, n.distance))
            .collect()
    }
    #[test]
    fn graph_breadth_first_cycle_and_edges() {
        let mut r = setup();
        let s = session(A, H);
        r.link(&s, RecordId(2), RecordId(3), 10).unwrap();
        r.link(&s, RecordId(2), RecordId(4), 10).unwrap();
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        let g = graph_result(dispatch(&mut a, graph_request(1, None, 2, 32)).unwrap());
        assert_eq!(graph_ids(&g), vec![(1, 0), (2, 1), (4, 1), (5, 1), (3, 2)]);
        assert_eq!(g.edges.len(), 5);
        assert!(!g.truncated);
    }
    #[test]
    fn graph_hidden_bridge_does_not_reveal_visible_destination() {
        let mut r = setup();
        let s = session(A, H);
        r.create(
            &s,
            NewRecord {
                id: RecordId(6),
                kind: RecordKind::Appointment,
                scopes: vec![Scope::Child(C)],
                title: "Fictional destination".into(),
                due_at: None,
            },
            10,
        )
        .unwrap();
        r.link(&s, RecordId(2), RecordId(6), 10).unwrap();
        let restricted = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &restricted, 10);
        let g = graph_result(dispatch(&mut a, graph_request(1, None, 3, 32)).unwrap());
        assert_eq!(graph_ids(&g), vec![(1, 0), (4, 1)]);
        assert_eq!(g.edges, vec![(RecordId(1), RecordId(4))]);
        assert!(!g.truncated);
    }
    #[test]
    fn graph_child_filter_and_missing_root() {
        let mut r = setup();
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        let g = graph_result(dispatch(&mut a, graph_request(1, Some(C), 3, 32)).unwrap());
        assert_eq!(graph_ids(&g), vec![(1, 0), (4, 1)]);
        for id in [2, 99] {
            assert_eq!(
                err(dispatch(&mut a, graph_request(id, Some(C), 3, 32))),
                ApiError::Unavailable
            );
        }
    }
    #[test]
    fn graph_node_cap_and_depth_are_distinct() {
        let mut r = setup();
        let s = session(A, H);
        r.link(&s, RecordId(2), RecordId(3), 10).unwrap();
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        let g = graph_result(dispatch(&mut a, graph_request(1, None, 1, 4)).unwrap());
        assert_eq!(g.nodes.len(), 4);
        assert!(!g.truncated);
        let g = graph_result(dispatch(&mut a, graph_request(1, None, 2, 2)).unwrap());
        assert_eq!(graph_ids(&g), vec![(1, 0), (2, 1)]);
        assert!(g.truncated);
        assert_eq!(g.edges.len(), 1);
    }
    #[test]
    fn graph_denied_root_expiry_and_tenant() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        for id in [2, 3, 99] {
            assert_eq!(
                err(dispatch(&mut a, graph_request(id, None, 2, 32))),
                ApiError::Unavailable
            );
        }
        let s = session(A, H2);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        assert_eq!(
            err(dispatch(&mut a, graph_request(1, None, 2, 32))),
            ApiError::Unavailable
        );
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 100);
        assert_eq!(
            err(dispatch(&mut a, graph_request(1, None, 2, 32))),
            ApiError::Unavailable
        );
    }
    #[test]
    fn graph_hidden_neighbors_do_not_signal_truncation() {
        let mut r = setup();
        let s = session(B, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10);
        let g = graph_result(dispatch(&mut a, graph_request(1, None, 3, 2)).unwrap());
        assert_eq!(g.nodes.len(), 2);
        assert!(!g.truncated);
    }
    fn create(scope: CreateScope, title: &str, due_at: Option<u64>) -> Request {
        Request::Create(CreateRecord {
            kind: RecordKind::Appointment,
            scope,
            title: title.into(),
            due_at,
        })
    }
    #[test]
    fn creation_receipt_and_canonical_scope() {
        let mut r = setup();
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 10).with_create_id(RecordId(90));
        assert!(matches!(
            dispatch(
                &mut a,
                create(
                    CreateScope::Children(vec![D, C]),
                    "Fictional shared",
                    Some(MAX_DUE_TIMESTAMP)
                )
            )
            .unwrap(),
            Response::Created {
                id: RecordId(90),
                revision: 1
            }
        ));
        match dispatch(&mut a, Request::Get { id: RecordId(90) }).unwrap() {
            Response::Record(v) => {
                assert_eq!(v.scopes, vec![Scope::Child(C), Scope::Child(D)]);
                assert_eq!(v.due_at, Some(MAX_DUE_TIMESTAMP));
                assert_eq!(v.revision, 1);
            }
            _ => panic!("record"),
        }
        assert_eq!(
            err(dispatch(
                &mut a,
                create(CreateScope::Children(vec![C]), "Another", None)
            )),
            ApiError::BackendUnavailable
        );
        let s = session(B, H);
        assert_eq!(
            r.get(&s, RecordId(90), 10).err(),
            Some(StoreError::Unavailable)
        );
    }
    #[test]
    fn create_denies_missing_foreign_scope_and_read_only() {
        let mut r = setup();
        for (s, now, scope) in [
            (session(B, H), 10, CreateScope::Children(vec![C])),
            (session(A, H2), 10, CreateScope::Children(vec![C])),
            (
                session(A, H),
                10,
                CreateScope::Children(vec![ProfileId(99)]),
            ),
            (session(A, H), 100, CreateScope::Children(vec![C])),
            (session(A, H), 10, CreateScope::Household),
        ] {
            let mut a = FixtureAdapter::new(&mut r, &s, now).with_create_id(RecordId(90));
            assert_eq!(
                err(dispatch(&mut a, create(scope, "Fictional", None))),
                ApiError::Unavailable
            );
        }
        assert_eq!(r.list(&session(A, H), None, 10).len(), 5);
    }
    #[test]
    fn create_household_explicit_grant() {
        let s = session(A, H);
        let mut r =
            Repository::from_fixture(vec![], vec![(H, A)], vec![grant(A, Scope::Household, true)])
                .unwrap();
        let mut a = FixtureAdapter::new(&mut r, &s, 10).with_create_id(RecordId(90));
        assert!(matches!(
            dispatch(
                &mut a,
                create(CreateScope::Household, "Household fixture", None)
            )
            .unwrap(),
            Response::Created {
                id: RecordId(90),
                revision: 1
            }
        ));
        assert_eq!(
            r.get(&s, RecordId(90), 10).unwrap().scopes,
            vec![Scope::Household]
        );
    }
    #[test]
    fn create_conflict_does_not_replace_record() {
        let mut r = setup();
        let s = session(A, H);
        for id in [1, 2] {
            let mut a = FixtureAdapter::new(&mut r, &s, 10).with_create_id(RecordId(id));
            assert_eq!(
                err(dispatch(
                    &mut a,
                    create(CreateScope::Children(vec![C]), "Replacement", None)
                )),
                ApiError::Unavailable
            );
        }
        assert_eq!(
            r.get(&s, RecordId(1), 10).unwrap().title,
            "Synthetic fixture"
        );
        assert_eq!(r.list(&s, None, 10).len(), 5);
    }
    #[test]
    fn create_hidden_collision_matches_visible_collision() {
        let mut r = Repository::from_fixture(
            vec![(C, H), (D, H)],
            vec![(H, A), (H, B)],
            vec![
                grant(A, Scope::Child(C), true),
                grant(A, Scope::Child(D), true),
                grant(B, Scope::Child(C), true),
            ],
        )
        .unwrap();
        let s = session(A, H);
        for (id, child) in [(1, C), (2, D)] {
            r.create(
                &s,
                NewRecord {
                    id: RecordId(id),
                    kind: RecordKind::Appointment,
                    scopes: vec![Scope::Child(child)],
                    title: "Fixture".into(),
                    due_at: None,
                },
                10,
            )
            .unwrap();
        }
        let restricted = session(B, H);
        for id in [1, 2] {
            let mut a = FixtureAdapter::new(&mut r, &restricted, 10).with_create_id(RecordId(id));
            assert_eq!(
                err(dispatch(
                    &mut a,
                    create(CreateScope::Children(vec![C]), "New", None)
                )),
                ApiError::Unavailable
            );
        }
        assert_eq!(r.list(&s, None, 10).len(), 2);
    }
    #[test]
    fn create_capacity_rejection_matches_denial() {
        let mut r = setup();
        let s = session(A, H);
        for id in 6..=crate::repository::MAX_RECORDS as u128 {
            r.create(
                &s,
                NewRecord {
                    id: RecordId(id),
                    kind: RecordKind::Appointment,
                    scopes: vec![Scope::Child(C)],
                    title: "Fixture".into(),
                    due_at: None,
                },
                10,
            )
            .unwrap();
        }
        let mut a = FixtureAdapter::new(&mut r, &s, 10).with_create_id(RecordId(999));
        assert_eq!(
            err(dispatch(
                &mut a,
                create(CreateScope::Children(vec![C]), "Full", None)
            )),
            ApiError::Unavailable
        );
        assert_eq!(r.list(&s, None, 10).len(), crate::repository::MAX_RECORDS);
    }
    #[test]
    fn create_no_allocation_fails_closed() {
        let mut r = setup();
        let s = session(A, H);
        for allocation in [None, Some(RecordId(0))] {
            let mut a = FixtureAdapter::new(&mut r, &s, 10);
            if let Some(id) = allocation {
                a = a.with_create_id(id);
            }
            assert_eq!(
                err(dispatch(
                    &mut a,
                    create(CreateScope::Children(vec![C]), "New", None)
                )),
                ApiError::BackendUnavailable
            );
        }
        assert_eq!(r.list(&s, None, 10).len(), 5);
    }
    #[test]
    fn typed_collaboration_conflict_and_history() {
        let mut r = setup();
        let s = session(A, H);
        let mut a = FixtureAdapter::new(&mut r, &s, 11);
        let patch = |revision| {
            Request::Patch(EditPatch {
                id: RecordId(1),
                expected_revision: revision,
                title: Some("Reviewed fixture".into()),
                due_at: None,
            })
        };
        assert!(matches!(
            dispatch(&mut a, patch(1)).unwrap(),
            Response::Patched(EditOutcome::Updated { revision: 2 })
        ));
        assert!(matches!(
            dispatch(&mut a, patch(1)).unwrap(),
            Response::Patched(EditOutcome::Conflict {
                current_revision: 2
            })
        ));
        assert!(matches!(
            dispatch(&mut a, patch(2)).unwrap(),
            Response::Patched(EditOutcome::Unchanged { revision: 2 })
        ));
        assert!(
            matches!(dispatch(&mut a,Request::History{id:RecordId(1)}).unwrap(),Response::History(h) if h.changes.len()==2)
        );
        let s = session(B, H);
        let mut b = FixtureAdapter::new(&mut r, &s, 11);
        assert_eq!(err(dispatch(&mut b, patch(1))), ApiError::Unavailable);
        assert_eq!(
            err(dispatch(&mut b, Request::History { id: RecordId(1) })),
            ApiError::Unavailable
        );
    }
    #[test]
    fn collaboration_request_validation() {
        for input in [
            EditPatch {
                id: RecordId(0),
                expected_revision: 1,
                title: Some("Valid".into()),
                due_at: None,
            },
            EditPatch {
                id: RecordId(1),
                expected_revision: 0,
                title: Some("Valid".into()),
                due_at: None,
            },
            EditPatch {
                id: RecordId(1),
                expected_revision: 1,
                title: None,
                due_at: None,
            },
            EditPatch {
                id: RecordId(1),
                expected_revision: 1,
                title: None,
                due_at: Some(Some(MAX_DUE_TIMESTAMP + 1)),
            },
        ] {
            assert!(matches!(
                prepare_request(Request::Patch(input)),
                Err(ApiError::InvalidRequest)
            ));
        }
        assert!(matches!(
            prepare_request(Request::History { id: RecordId(0) }),
            Err(ApiError::InvalidRequest)
        ));
    }
}
