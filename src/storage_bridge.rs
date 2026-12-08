//! Driver-neutral bridge to the typed API. No concrete database connection.
//! The port must be bound to an independently authenticated database principal.
use crate::api::{
    normalize_create, validate_content, validate_history_id, validate_page, validate_patch,
    ApiError, CreateRecord, Page, PageRequest, ScopedStorage, MAX_REVISION,
};
use crate::collaboration::{ChangeHistory, EditOutcome, EditPatch};
use crate::repository::{GraphQuery, GraphView, RecordId, RecordView};
use crate::storage_contract::{
    decode_created, decode_get, decode_graph, decode_history, decode_page, decode_patch,
    decode_updated, DecodedGraph, DecodedHistory, DecodedRow,
};
use crate::ProfileId;

/// No raw database diagnostics or credentials cross this boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PortFailure;

/// Future implementation must use bound SQL parameters, a trusted principal,
/// bounded decoding and a single coherent authorization context per operation.
/// Related must distinguish an unreadable origin from an empty visible page
/// without a separate racy existence check. Mutations are never retried here.
pub trait ScopedDatabasePort {
    fn patch(&mut self, input: EditPatch) -> Result<Option<(String, i64)>, PortFailure>;
    fn history(&mut self, id: RecordId) -> Result<Option<DecodedHistory>, PortFailure>;

    fn create(&mut self, input: CreateRecord) -> Result<Option<u128>, PortFailure>;
    fn get(&mut self, id: RecordId) -> Result<Option<DecodedRow>, PortFailure>;
    fn list(
        &mut self,
        child: Option<ProfileId>,
        page: PageRequest,
    ) -> Result<Vec<DecodedRow>, PortFailure>;
    fn related(
        &mut self,
        id: RecordId,
        page: PageRequest,
    ) -> Result<Option<Vec<DecodedRow>>, PortFailure>;
    fn graph(&mut self, query: GraphQuery) -> Result<Option<DecodedGraph>, PortFailure>;
    fn update(
        &mut self,
        id: RecordId,
        expected: u64,
        title: String,
        due_at: Option<u64>,
    ) -> Result<Option<i64>, PortFailure>;
}
/// Borrows a request-local port. Constructing this type does not authenticate it.
pub struct ValidatedStorage<'a, P> {
    port: &'a mut P,
}
impl<'a, P: ScopedDatabasePort> ValidatedStorage<'a, P> {
    pub fn new(port: &'a mut P) -> Self {
        Self { port }
    }
}
fn backend(_: PortFailure) -> ApiError {
    ApiError::BackendUnavailable
}
impl<P: ScopedDatabasePort> ScopedStorage for ValidatedStorage<'_, P> {
    fn patch(&mut self, input: EditPatch) -> Result<EditOutcome, ApiError> {
        validate_patch(&input)?;
        let revision = input.expected_revision;
        decode_patch(revision, self.port.patch(input).map_err(backend)?)
    }
    fn history(&mut self, id: RecordId) -> Result<ChangeHistory, ApiError> {
        validate_history_id(id)?;
        decode_history(self.port.history(id).map_err(backend)?)
    }

    fn create(&mut self, input: CreateRecord) -> Result<RecordId, ApiError> {
        let input = normalize_create(input)?;
        decode_created(self.port.create(input).map_err(backend)?)
    }
    fn get(&mut self, id: RecordId) -> Result<RecordView, ApiError> {
        decode_get(id, self.port.get(id).map_err(backend)?)
    }
    fn list(&mut self, child: Option<ProfileId>, page: PageRequest) -> Result<Page, ApiError> {
        validate_page(page)?;
        decode_page(
            self.port.list(child, page).map_err(backend)?,
            page.after,
            child,
            page.limit,
        )
    }
    fn related(&mut self, id: RecordId, page: PageRequest) -> Result<Page, ApiError> {
        validate_page(page)?;
        let rows = self
            .port
            .related(id, page)
            .map_err(backend)?
            .ok_or(ApiError::Unavailable)?;
        if rows.iter().any(|r| r.id == id.0) {
            return Err(ApiError::BackendUnavailable);
        }
        decode_page(rows, page.after, None, page.limit)
    }
    fn graph(&mut self, query: GraphQuery) -> Result<GraphView, ApiError> {
        if !query.valid() {
            return Err(ApiError::InvalidRequest);
        }
        decode_graph(query, self.port.graph(query).map_err(backend)?)
    }
    fn update(
        &mut self,
        id: RecordId,
        expected: u64,
        title: String,
        due_at: Option<u64>,
    ) -> Result<u64, ApiError> {
        if expected == 0 || expected > MAX_REVISION {
            return Err(ApiError::InvalidRequest);
        }
        validate_content(&title, due_at)?;
        if expected == MAX_REVISION {
            return Err(ApiError::Unavailable);
        }
        decode_updated(
            expected,
            self.port
                .update(id, expected, title, due_at)
                .map_err(backend)?,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{dispatch, CreateScope, Request, Response};
    use crate::repository::RecordKind;
    #[derive(Default)]
    struct FakePort {
        calls: usize,
        fail: bool,
        denied: bool,
        malformed: bool,
    }
    impl FakePort {
        fn call(&mut self) -> Result<(), PortFailure> {
            self.calls += 1;
            if self.fail {
                Err(PortFailure)
            } else {
                Ok(())
            }
        }
    }
    fn row(id: u128) -> DecodedRow {
        DecodedRow {
            id,
            kind: "appointment".into(),
            scope_kind: "child".into(),
            profile_ids: vec![1, 2],
            revision: 1,
            title: "Synthetic fixture".into(),
            due_at: None,
        }
    }
    impl ScopedDatabasePort for FakePort {
        fn patch(&mut self, input: EditPatch) -> Result<Option<(String, i64)>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some((
                    "updated".into(),
                    input.expected_revision as i64 + if self.malformed { 0 } else { 1 },
                ))
            })
        }
        fn history(&mut self, _: RecordId) -> Result<Option<DecodedHistory>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some(DecodedHistory {
                    current_revision: 1,
                    history: ChangeHistory {
                        older_changes_omitted: false,
                        changes: vec![crate::collaboration::Change {
                            revision: if self.malformed { 2 } else { 1 },
                            actor: crate::AccountId(1),
                            at: 100,
                            kind: crate::collaboration::ChangeKind::Created,
                        }],
                    },
                })
            })
        }

        fn create(&mut self, input: CreateRecord) -> Result<Option<u128>, PortFailure> {
            self.call()?;
            assert_eq!(
                input.scope,
                CreateScope::Children(vec![ProfileId(1), ProfileId(2)])
            );
            Ok(if self.denied {
                None
            } else {
                Some(if self.malformed { 0 } else { 9 })
            })
        }
        fn get(&mut self, id: RecordId) -> Result<Option<DecodedRow>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some(row(if self.malformed { id.0 + 1 } else { id.0 }))
            })
        }
        fn list(
            &mut self,
            _: Option<ProfileId>,
            _: PageRequest,
        ) -> Result<Vec<DecodedRow>, PortFailure> {
            self.call()?;
            Ok(if self.malformed {
                vec![row(2), row(1)]
            } else {
                vec![row(1), row(2)]
            })
        }
        fn related(
            &mut self,
            id: RecordId,
            _: PageRequest,
        ) -> Result<Option<Vec<DecodedRow>>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else if self.malformed {
                Some(vec![row(1), row(id.0)])
            } else {
                Some(vec![])
            })
        }
        fn graph(&mut self, q: GraphQuery) -> Result<Option<DecodedGraph>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some(DecodedGraph {
                    nodes: vec![(row(q.root.0), if self.malformed { 1 } else { 0 })],
                    edges: vec![],
                    truncated: false,
                })
            })
        }
        fn update(
            &mut self,
            _: RecordId,
            expected: u64,
            _: String,
            _: Option<u64>,
        ) -> Result<Option<i64>, PortFailure> {
            self.call()?;
            Ok(if self.denied {
                None
            } else {
                Some(if self.malformed {
                    expected as i64
                } else {
                    expected as i64 + 1
                })
            })
        }
    }
    fn input() -> CreateRecord {
        CreateRecord {
            kind: RecordKind::Appointment,
            scope: CreateScope::Children(vec![ProfileId(2), ProfileId(1)]),
            title: "Synthetic fixture".into(),
            due_at: None,
        }
    }
    fn page() -> PageRequest {
        PageRequest {
            after: None,
            limit: 1,
        }
    }
    fn graph() -> GraphQuery {
        GraphQuery {
            root: RecordId(1),
            child: None,
            depth: 1,
            limit: 2,
        }
    }
    #[test]
    fn dispatch_all_operations_through_bridge() {
        let mut p = FakePort::default();
        let mut a = ValidatedStorage::new(&mut p);
        assert!(matches!(
            dispatch(&mut a, Request::Create(input())).unwrap(),
            Response::Created {
                id: RecordId(9),
                revision: 1
            }
        ));
        assert_eq!(a.get(RecordId(1)).unwrap().id, RecordId(1));
        assert_eq!(a.list(None, page()).unwrap().next_after, Some(RecordId(1)));
        assert!(a.related(RecordId(1), page()).unwrap().records.is_empty());
        assert_eq!(a.graph(graph()).unwrap().nodes.len(), 1);
        assert_eq!(
            a.update(RecordId(1), 1, "Changed fixture".into(), None),
            Ok(2)
        );
        assert_eq!(p.calls, 6);
    }
    #[test]
    fn malformed_responses_fail_closed() {
        let mut p = FakePort {
            malformed: true,
            ..Default::default()
        };
        let mut a = ValidatedStorage::new(&mut p);
        let bad = Some(ApiError::BackendUnavailable);
        assert_eq!(a.create(input()).err(), bad);
        assert_eq!(a.get(RecordId(1)).err(), bad);
        assert_eq!(a.list(None, page()).err(), bad);
        assert_eq!(a.related(RecordId(1), page()).err(), bad);
        assert_eq!(a.graph(graph()).err(), bad);
        assert_eq!(a.update(RecordId(1), 1, "Valid".into(), None).err(), bad);
    }
    #[test]
    fn unavailable_and_empty_related_are_distinct() {
        let mut p = FakePort {
            denied: true,
            ..Default::default()
        };
        let mut a = ValidatedStorage::new(&mut p);
        assert_eq!(
            a.related(RecordId(1), page()).err(),
            Some(ApiError::Unavailable)
        );
        assert_eq!(a.get(RecordId(1)).err(), Some(ApiError::Unavailable));
        assert_eq!(a.create(input()).err(), Some(ApiError::Unavailable));
        assert_eq!(a.graph(graph()).err(), Some(ApiError::Unavailable));
        assert_eq!(
            a.update(RecordId(1), 1, "Valid".into(), None).err(),
            Some(ApiError::Unavailable)
        );
    }
    #[test]
    fn no_retry_on_port_failure() {
        let mut p = FakePort {
            fail: true,
            ..Default::default()
        };
        let mut a = ValidatedStorage::new(&mut p);
        assert_eq!(a.create(input()).err(), Some(ApiError::BackendUnavailable));
        assert_eq!(p.calls, 1);
        let mut a = ValidatedStorage::new(&mut p);
        assert_eq!(
            a.update(RecordId(1), 1, "Valid".into(), None).err(),
            Some(ApiError::BackendUnavailable)
        );
        assert_eq!(p.calls, 2);
    }
    #[test]
    fn direct_adapter_validation_precedes_io() {
        let mut p = FakePort::default();
        let mut a = ValidatedStorage::new(&mut p);
        let mut i = input();
        i.scope = CreateScope::Children(vec![]);
        assert_eq!(a.create(i).err(), Some(ApiError::InvalidRequest));
        assert_eq!(
            a.list(
                None,
                PageRequest {
                    limit: 0,
                    after: None
                }
            )
            .err(),
            Some(ApiError::InvalidRequest)
        );
        assert_eq!(
            a.related(
                RecordId(1),
                PageRequest {
                    limit: 51,
                    after: None
                }
            )
            .err(),
            Some(ApiError::InvalidRequest)
        );
        let mut q = graph();
        q.depth = 4;
        assert_eq!(a.graph(q).err(), Some(ApiError::InvalidRequest));
        assert_eq!(
            a.update(RecordId(1), 1, "".into(), None).err(),
            Some(ApiError::InvalidRequest)
        );
        assert_eq!(
            a.update(RecordId(1), MAX_REVISION, "Valid".into(), None)
                .err(),
            Some(ApiError::Unavailable)
        );
        assert_eq!(p.calls, 0);
    }
    #[test]
    fn related_rejects_self_link_even_in_lookahead() {
        let mut p = FakePort {
            malformed: true,
            ..Default::default()
        };
        let mut a = ValidatedStorage::new(&mut p);
        assert_eq!(
            a.related(RecordId(2), page()).err(),
            Some(ApiError::BackendUnavailable)
        );
    }
    #[test]
    fn collaboration_bridge_success_denial_malformed() {
        for mode in 0..3 {
            let mut p = FakePort {
                denied: mode == 1,
                malformed: mode == 2,
                ..Default::default()
            };
            let mut a = ValidatedStorage::new(&mut p);
            let patch = a.patch(EditPatch {
                id: RecordId(1),
                expected_revision: 1,
                title: Some("New".into()),
                due_at: None,
            });
            let history = a.history(RecordId(1));
            match mode {
                0 => {
                    assert_eq!(patch, Ok(EditOutcome::Updated { revision: 2 }));
                    assert_eq!(history.unwrap().changes.len(), 1);
                }
                1 => {
                    assert_eq!(patch.err(), Some(ApiError::Unavailable));
                    assert_eq!(history.err(), Some(ApiError::Unavailable));
                }
                _ => {
                    assert_eq!(patch.err(), Some(ApiError::BackendUnavailable));
                    assert_eq!(history.err(), Some(ApiError::BackendUnavailable));
                }
            }
            assert_eq!(p.calls, 2);
        }
    }
}
