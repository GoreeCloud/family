//! Transport-neutral synthetic API contract. No HTTP listener or production identity.
use crate::repository::{
    GraphQuery, GraphView, RecordId, RecordView, Repository, StoreError, MAX_TITLE_BYTES,
};
use crate::{ProfileId, Session};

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

pub enum Request {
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

fn validate_page(page: PageRequest) -> Result<(), ApiError> {
    if (1..=MAX_PAGE_SIZE).contains(&page.limit) {
        Ok(())
    } else {
        Err(ApiError::InvalidRequest)
    }
}

/// The adapter must already be bound to a trusted, current request context.
/// Validation occurs before storage access. Public error mapping must be uniform.
pub fn dispatch(storage: &mut impl ScopedStorage, request: Request) -> Result<Response, ApiError> {
    match request {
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
            if expected_revision == 0
                || expected_revision > MAX_REVISION
                || title.trim().is_empty()
                || title.len() > MAX_TITLE_BYTES
                || title.chars().any(char::is_control)
                || due_at.is_some_and(|t| t > MAX_DUE_TIMESTAMP)
            {
                return Err(ApiError::InvalidRequest);
            }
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
}
impl<'a> FixtureAdapter<'a> {
    pub fn new(repository: &'a mut Repository, session: &'a Session, now: u64) -> Self {
        Self {
            repository,
            session,
            now,
        }
    }
}
impl ScopedStorage for FixtureAdapter<'_> {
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
    use crate::repository::{NewRecord, RecordKind};
    use crate::{AccountId, Action, DataClass, Grant, HouseholdId, Scope};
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
}
