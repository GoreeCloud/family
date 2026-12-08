//! Driver-neutral validation of decoded PostgreSQL fixture records.
//! No connection, SQL execution, JSON parser, or authentication implementation.
use crate::api::{ApiError, MAX_DUE_TIMESTAMP, MAX_PAGE_SIZE, MAX_REVISION};
use crate::collaboration::{ChangeHistory, ChangeKind, EditOutcome, MAX_CHANGE_HISTORY};
use crate::repository::{
    GraphNode, GraphQuery, GraphView, RecordId, RecordKind, RecordView, MAX_TITLE_BYTES,
};
use crate::{ProfileId, Scope};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Values supplied by a future typed database driver, never by a client.
/// All malformed backend values fail closed without echoing their contents.
pub struct DecodedRow {
    pub id: u128,
    pub kind: String,
    pub scope_kind: String,
    pub profile_ids: Vec<u128>,
    pub revision: i64,
    pub title: String,
    pub due_at: Option<i64>,
}
pub fn decode_record(row: DecodedRow) -> Result<RecordView, ApiError> {
    let invalid = ApiError::BackendUnavailable;
    let kind = match row.kind.as_str() {
        "appointment" => RecordKind::Appointment,
        "event" => RecordKind::Event,
        "task" => RecordKind::Task,
        "note" => RecordKind::Note,
        "reminder" => RecordKind::Reminder,
        _ => return Err(invalid),
    };
    if row.id == 0
        || row.revision <= 0
        || row.title.trim().is_empty()
        || row.title.len() > MAX_TITLE_BYTES
        || row.title.chars().any(char::is_control)
        || row
            .due_at
            .is_some_and(|t| t < 0 || t as u64 > MAX_DUE_TIMESTAMP)
    {
        return Err(invalid);
    }
    let scopes = match row.scope_kind.as_str() {
        "household" if row.profile_ids.is_empty() => vec![Scope::Household],
        "child"
            if (1..=64).contains(&row.profile_ids.len())
                && row.profile_ids.iter().all(|id| *id != 0)
                && row.profile_ids.windows(2).all(|w| w[0] < w[1]) =>
        {
            row.profile_ids
                .into_iter()
                .map(|id| Scope::Child(ProfileId(id)))
                .collect()
        }
        _ => return Err(invalid),
    };
    Ok(RecordView {
        id: RecordId(row.id),
        kind,
        scopes,
        revision: row.revision as u64,
        title: row.title,
        due_at: row.due_at.map(|t| t as u64),
    })
}

/// Verify the SQL page shape before exposing records or a continuation cursor.
/// This verifies response invariants, not authorization or database identity.
pub fn decode_page(
    rows: Vec<DecodedRow>,
    after: Option<RecordId>,
    child: Option<ProfileId>,
    limit: usize,
) -> Result<crate::api::Page, ApiError> {
    if !(1..=MAX_PAGE_SIZE).contains(&limit) || rows.len() > limit + 1 {
        return Err(ApiError::BackendUnavailable);
    }
    let mut records = Vec::with_capacity(rows.len());
    let mut previous = after;
    for row in rows {
        let record = decode_record(row)?;
        if previous.is_some_and(|p| record.id <= p)
            || child.is_some_and(|c| !record.scopes.contains(&Scope::Child(c)))
        {
            return Err(ApiError::BackendUnavailable);
        }
        previous = Some(record.id);
        records.push(record);
    }
    let more = records.len() > limit;
    records.truncate(limit);
    let next_after = if more {
        records.last().map(|r| r.id)
    } else {
        None
    };
    Ok(crate::api::Page {
        records,
        next_after,
    })
}
/// Validate metadata-only mutation receipts. NULL means unavailable; unexpected
/// revisions are backend failures, not success. No automatic retry.
pub fn decode_created(id: Option<u128>) -> Result<RecordId, ApiError> {
    match id {
        Some(0) => Err(ApiError::BackendUnavailable),
        Some(id) => Ok(RecordId(id)),
        None => Err(ApiError::Unavailable),
    }
}
pub fn decode_updated(expected: u64, actual: Option<i64>) -> Result<u64, ApiError> {
    match actual {
        None => Err(ApiError::Unavailable),
        Some(n) if expected > 0 && expected < MAX_REVISION && n > 0 && n as u64 == expected + 1 => {
            Ok(n as u64)
        }
        _ => Err(ApiError::BackendUnavailable),
    }
}
/// A future adapter must reject graph edges with endpoints absent from its
/// returned node set. This is response-shape checking, not graph authorization.
pub fn validate_edges(nodes: &[RecordId], edges: &[(RecordId, RecordId)]) -> Result<(), ApiError> {
    let visible: BTreeSet<_> = nodes.iter().copied().collect();
    if nodes.is_empty()
        || nodes.len() > 32
        || visible.len() != nodes.len()
        || edges.windows(2).any(|w| w[0] >= w[1])
        || edges
            .iter()
            .any(|(a, b)| a >= b || !visible.contains(a) || !visible.contains(b))
    {
        return Err(ApiError::BackendUnavailable);
    }
    Ok(())
}
/// A graph projected by the database driver, not a client request.
pub struct DecodedGraph {
    pub nodes: Vec<(DecodedRow, i64)>,
    pub edges: Vec<(RecordId, RecordId)>,
    pub truncated: bool,
}
/// Reject wrong IDs even when the returned record is otherwise well formed.
pub fn decode_get(id: RecordId, row: Option<DecodedRow>) -> Result<RecordView, ApiError> {
    let record = decode_record(row.ok_or(ApiError::Unavailable)?)?;
    if record.id != id {
        return Err(ApiError::BackendUnavailable);
    }
    Ok(record)
}
/// Recompute the breadth-first traversal over the returned induced graph.
/// This verifies structural integrity, not the truth/completeness of the
/// database's authorization decisions or omitted-neighbor claims.
pub fn decode_graph(
    query: GraphQuery,
    response: Option<DecodedGraph>,
) -> Result<GraphView, ApiError> {
    if !query.valid() {
        return Err(ApiError::InvalidRequest);
    }
    let raw = response.ok_or(ApiError::Unavailable)?;
    let bad = ApiError::BackendUnavailable;
    let count = raw.nodes.len();
    if count == 0
        || count > query.limit
        || raw.edges.len() > count * (count - 1) / 2
        || (raw.truncated && count != query.limit)
    {
        return Err(bad);
    }
    let mut nodes = Vec::with_capacity(count);
    for (row, distance) in raw.nodes {
        let record = decode_record(row)?;
        if !(0..=i64::from(query.depth)).contains(&distance)
            || query
                .child
                .is_some_and(|c| !record.scopes.contains(&Scope::Child(c)))
        {
            return Err(bad);
        }
        nodes.push(GraphNode {
            record,
            distance: distance as u8,
        });
    }
    if nodes[0].record.id != query.root || nodes[0].distance != 0 {
        return Err(bad);
    }
    let ids: Vec<_> = nodes.iter().map(|n| n.record.id).collect();
    validate_edges(&ids, &raw.edges)?;
    let mut adjacency: BTreeMap<RecordId, BTreeSet<RecordId>> = BTreeMap::new();
    for &(a, b) in &raw.edges {
        adjacency.entry(a).or_default().insert(b);
        adjacency.entry(b).or_default().insert(a);
    }
    let mut seen = BTreeSet::from([query.root]);
    let mut queue = VecDeque::from([(query.root, 0u8)]);
    for node in &nodes {
        let (id, distance) = queue.pop_front().ok_or(bad)?;
        if node.record.id != id || node.distance != distance {
            return Err(bad);
        }
        if distance < query.depth {
            if let Some(neighbors) = adjacency.get(&id) {
                for &other in neighbors {
                    if seen.insert(other) {
                        queue.push_back((other, distance + 1));
                    }
                }
            }
        }
    }
    if !queue.is_empty() {
        return Err(bad);
    }
    Ok(GraphView {
        nodes,
        edges: raw.edges,
        truncated: raw.truncated,
    })
}

/// A future driver must map database login names to verified application account
/// IDs, and preserve exact revision values (never floating-point JSON numbers).
pub struct DecodedHistory {
    pub current_revision: i64,
    pub history: ChangeHistory,
}
pub fn decode_patch(expected: u64, raw: Option<(String, i64)>) -> Result<EditOutcome, ApiError> {
    let (status, revision) = raw.ok_or(ApiError::Unavailable)?;
    if expected == 0 || expected > MAX_REVISION || revision <= 0 {
        return Err(ApiError::BackendUnavailable);
    }
    let revision = revision as u64;
    match status.as_str() {
        "updated" if expected < MAX_REVISION && revision == expected + 1 => {
            Ok(EditOutcome::Updated { revision })
        }
        "unchanged" if revision == expected => Ok(EditOutcome::Unchanged { revision }),
        "conflict" if revision != expected => Ok(EditOutcome::Conflict {
            current_revision: revision,
        }),
        _ => Err(ApiError::BackendUnavailable),
    }
}
pub fn decode_history(raw: Option<DecodedHistory>) -> Result<ChangeHistory, ApiError> {
    let raw = raw.ok_or(ApiError::Unavailable)?;
    let h = raw.history;
    let bad = ApiError::BackendUnavailable;
    if raw.current_revision <= 0 || h.changes.is_empty() || h.changes.len() > MAX_CHANGE_HISTORY {
        return Err(bad);
    }
    let latest = raw.current_revision as u64;
    let count = latest.min(MAX_CHANGE_HISTORY as u64) as usize;
    if h.changes.len() != count || h.older_changes_omitted != (latest > MAX_CHANGE_HISTORY as u64) {
        return Err(bad);
    }
    let first = latest - count as u64 + 1;
    for (i, c) in h.changes.iter().enumerate() {
        if c.revision != first + i as u64
            || c.actor.0 == 0
            || c.at > MAX_DUE_TIMESTAMP
            || (c.revision == 1) != (c.kind == ChangeKind::Created)
        {
            return Err(bad);
        }
    }
    Ok(h)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: u128) -> DecodedRow {
        DecodedRow {
            id,
            kind: "appointment".into(),
            scope_kind: "child".into(),
            profile_ids: vec![10, 11],
            revision: 1,
            title: "Synthetic record".into(),
            due_at: Some(0),
        }
    }
    #[test]
    fn valid_record_and_household() {
        let v = decode_record(row(1)).unwrap();
        assert_eq!(
            v.scopes,
            vec![Scope::Child(ProfileId(10)), Scope::Child(ProfileId(11))]
        );
        let mut r = row(2);
        r.scope_kind = "household".into();
        r.profile_ids.clear();
        assert_eq!(decode_record(r).unwrap().scopes, vec![Scope::Household]);
    }
    #[test]
    fn malformed_identity_kind_scope() {
        let mut r = row(0);
        assert!(decode_record(r).is_err());
        r = row(1);
        r.kind = "health".into();
        assert!(decode_record(r).is_err());
        for ids in [
            vec![],
            vec![0],
            vec![10, 10],
            vec![11, 10],
            (1..=65).collect(),
        ] {
            let mut r = row(1);
            r.profile_ids = ids;
            assert!(decode_record(r).is_err());
        }
        let mut r = row(1);
        r.scope_kind = "household".into();
        assert!(decode_record(r).is_err());
    }
    #[test]
    fn malformed_content_and_revision() {
        for title in ["", "\n", "\u{2003}"] {
            let mut r = row(1);
            r.title = title.into();
            assert!(decode_record(r).is_err());
        }
        let mut r = row(1);
        r.title = "é".repeat(121);
        assert!(decode_record(r).is_err());
        for revision in [0, -1] {
            let mut r = row(1);
            r.revision = revision;
            assert!(decode_record(r).is_err());
        }
        for due in [-1, MAX_DUE_TIMESTAMP as i64 + 1] {
            let mut r = row(1);
            r.due_at = Some(due);
            assert!(decode_record(r).is_err());
        }
    }
    #[test]
    fn page_lookahead_and_final() {
        let p = decode_page(
            vec![row(2), row(3)],
            Some(RecordId(1)),
            Some(ProfileId(10)),
            1,
        )
        .unwrap();
        assert_eq!(p.records.len(), 1);
        assert_eq!(p.next_after, Some(RecordId(2)));
        assert_eq!(
            decode_page(vec![row(3)], Some(RecordId(2)), None, 1)
                .unwrap()
                .next_after,
            None
        );
    }
    #[test]
    fn page_rejects_cursor_duplicate_scope_and_excess() {
        assert!(decode_page(vec![row(1)], Some(RecordId(1)), None, 1).is_err());
        assert!(decode_page(vec![row(1), row(1)], None, None, 1).is_err());
        assert!(decode_page(vec![row(2), row(1)], None, None, 1).is_err());
        assert!(decode_page(vec![row(1)], None, Some(ProfileId(99)), 1).is_err());
        assert!(decode_page(vec![row(1), row(2), row(3)], None, None, 1).is_err());
        assert!(decode_page(vec![], None, None, usize::MAX).is_err());
    }
    #[test]
    fn mutation_receipts_fail_closed() {
        assert_eq!(decode_created(None), Err(ApiError::Unavailable));
        assert_eq!(decode_created(Some(0)), Err(ApiError::BackendUnavailable));
        assert_eq!(decode_created(Some(1)), Ok(RecordId(1)));
        assert_eq!(decode_updated(1, Some(2)), Ok(2));
        assert_eq!(decode_updated(1, None), Err(ApiError::Unavailable));
        for n in [0, 1, 3, -1] {
            assert_eq!(
                decode_updated(1, Some(n)),
                Err(ApiError::BackendUnavailable)
            );
        }
        assert!(decode_updated(MAX_REVISION, Some(i64::MAX)).is_err());
    }
    #[test]
    fn graph_edge_response_integrity() {
        let a = RecordId(1);
        let b = RecordId(2);
        let c = RecordId(3);
        assert!(validate_edges(&[a, b], &[(a, b)]).is_ok());
        for edges in [
            vec![(a, c)],
            vec![(a, a)],
            vec![(b, a)],
            vec![(a, b), (a, b)],
        ] {
            assert!(validate_edges(&[a, b], &edges).is_err());
        }
        assert!(validate_edges(&[a, a], &[]).is_err());
    }
    fn query(limit: usize) -> GraphQuery {
        GraphQuery {
            root: RecordId(1),
            child: Some(ProfileId(10)),
            depth: 3,
            limit,
        }
    }
    fn graph() -> DecodedGraph {
        DecodedGraph {
            nodes: vec![(row(1), 0), (row(2), 1), (row(3), 2)],
            edges: vec![(RecordId(1), RecordId(2)), (RecordId(2), RecordId(3))],
            truncated: false,
        }
    }
    #[test]
    fn graph_decodes_valid_bfs() {
        let g = decode_graph(query(3), Some(graph())).unwrap();
        assert_eq!(g.nodes.len(), 3);
        assert_eq!(g.nodes[2].distance, 2);
        let mut g = graph();
        g.truncated = true;
        assert!(decode_graph(query(3), Some(g)).is_ok());
    }
    #[test]
    fn graph_unavailable_and_invalid_query() {
        assert_eq!(
            decode_graph(query(3), None).err(),
            Some(ApiError::Unavailable)
        );
        assert_eq!(
            decode_graph(query(33), Some(graph())).err(),
            Some(ApiError::InvalidRequest)
        );
    }
    #[test]
    fn graph_rejects_root_scope_and_distance() {
        let mut g = graph();
        g.nodes[0].0.id = 9;
        assert!(decode_graph(query(3), Some(g)).is_err());
        let mut g = graph();
        g.nodes[2].0.profile_ids = vec![11];
        assert!(decode_graph(query(3), Some(g)).is_err());
        let mut g = graph();
        g.nodes[2].1 = -1;
        assert!(decode_graph(query(3), Some(g)).is_err());
        let mut g = graph();
        g.nodes[2].1 = 1;
        assert!(decode_graph(query(3), Some(g)).is_err());
    }
    #[test]
    fn graph_rejects_disconnected_duplicate_and_excess() {
        let mut g = graph();
        g.edges.pop();
        assert!(decode_graph(query(3), Some(g)).is_err());
        let mut g = graph();
        g.nodes[2].0.id = 2;
        assert!(decode_graph(query(3), Some(g)).is_err());
        assert!(decode_graph(query(2), Some(graph())).is_err());
    }
    #[test]
    fn graph_rejects_forged_shortest_path_and_order() {
        let mut g = graph();
        g.edges.insert(1, (RecordId(1), RecordId(3)));
        assert!(decode_graph(query(3), Some(g)).is_err());
        let mut g = graph();
        g.edges.insert(1, (RecordId(1), RecordId(3)));
        g.nodes[2].1 = 1;
        g.nodes.swap(1, 2);
        assert!(decode_graph(query(3), Some(g)).is_err());
    }
    #[test]
    fn graph_rejects_inconsistent_truncation() {
        let mut g = graph();
        g.truncated = true;
        assert!(decode_graph(query(4), Some(g)).is_err());
    }
    #[test]
    fn get_rejects_unexpected_identity() {
        assert_eq!(
            decode_get(RecordId(1), None).err(),
            Some(ApiError::Unavailable)
        );
        assert_eq!(
            decode_get(RecordId(1), Some(row(2))).err(),
            Some(ApiError::BackendUnavailable)
        );
        assert_eq!(
            decode_get(RecordId(1), Some(row(1))).unwrap().id,
            RecordId(1)
        );
    }
    #[test]
    fn patch_receipt_validation() {
        for (status, rev) in [
            ("updated", 1),
            ("unchanged", 2),
            ("conflict", 1),
            ("unknown", 2),
            ("updated", -1),
        ] {
            assert_eq!(
                decode_patch(1, Some((status.into(), rev))).err(),
                Some(ApiError::BackendUnavailable)
            );
        }
        assert_eq!(decode_patch(1, None).err(), Some(ApiError::Unavailable));
        assert_eq!(
            decode_patch(1, Some(("updated".into(), 2))),
            Ok(EditOutcome::Updated { revision: 2 })
        );
        assert_eq!(
            decode_patch(2, Some(("conflict".into(), 1))),
            Ok(EditOutcome::Conflict {
                current_revision: 1
            })
        );
        assert_eq!(
            decode_patch(MAX_REVISION, Some(("unchanged".into(), i64::MAX))),
            Ok(EditOutcome::Unchanged {
                revision: MAX_REVISION
            })
        );
    }
    fn history(rev: i64) -> DecodedHistory {
        use crate::{collaboration::Change, AccountId};
        let start = (rev - 31).max(1);
        DecodedHistory {
            current_revision: rev,
            history: ChangeHistory {
                older_changes_omitted: start > 1,
                changes: (start..=rev)
                    .map(|n| Change {
                        revision: n as u64,
                        actor: AccountId(1),
                        at: 100,
                        kind: if n == 1 {
                            ChangeKind::Created
                        } else {
                            ChangeKind::Edited {
                                title: true,
                                due_at: false,
                            }
                        },
                    })
                    .collect(),
            },
        }
    }
    #[test]
    fn history_validates_contiguous_retained_revisions() {
        assert_eq!(decode_history(Some(history(1))).unwrap().changes.len(), 1);
        assert_eq!(
            decode_history(Some(history(41))).unwrap().changes[0].revision,
            10
        );
        assert_eq!(decode_history(None).err(), Some(ApiError::Unavailable));
        let mut h = history(41);
        h.history.changes.pop();
        assert!(decode_history(Some(h)).is_err());
        let mut h = history(41);
        h.history.older_changes_omitted = false;
        assert!(decode_history(Some(h)).is_err());
        let mut h = history(2);
        h.history.changes[1].revision = 1;
        assert!(decode_history(Some(h)).is_err());
        let mut h = history(2);
        h.history.changes[1].actor = crate::AccountId(0);
        assert!(decode_history(Some(h)).is_err());
        let mut h = history(2);
        h.history.changes[1].kind = ChangeKind::Created;
        assert!(decode_history(Some(h)).is_err());
    }
}
