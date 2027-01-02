#!/usr/bin/env bash
# Synthetic only. Requires Docker and an existing, reviewed PostgreSQL 18 image ID.
set -euo pipefail
cd "$(dirname "$0")"
image="${FAMILY_POSTGRES_IMAGE:?Set FAMILY_POSTGRES_IMAGE to a locally inspected immutable image ID}"
[[ "$image" =~ ^sha256:[0-9a-f]{64}$ ]] || { echo 'Use a local immutable image ID' >&2; exit 2; }
docker image inspect "$image" >/dev/null
name="family-pg-fixture-$(date +%s)-$$"
work="$(mktemp -d)"
cid=""
cleanup() {
  if [[ -n "$cid" ]]; then docker rm -f "$cid" >/dev/null; fi
  rm -f "$work/a" "$work/b" "$work/revoke" "$work/writer" "$work/reader"; rmdir "$work"
}
trap cleanup EXIT
cid="$(docker run -d --rm --name "$name" --pull never --network none --memory 1g --cpus 1 --pids-limit 128 --tmpfs /var/lib/postgresql:rw,nosuid,nodev,size=640m -e POSTGRES_HOST_AUTH_METHOD=trust "$image" -c listen_addresses='' -c log_statement=none)"
for i in $(seq 1 45); do
  if docker exec "$cid" pg_isready -U postgres >/dev/null 2>&1 && docker exec "$cid" psql -X -U postgres -Atqc "SELECT current_setting('listen_addresses')=''" | grep -qx t; then break; fi
  sleep 1
done
docker exec "$cid" psql -X -U postgres -Atqc 'SELECT version()'
db=family_fixture
admin=postgres
a=family_fixture_owner_a
b=family_fixture_child_a
c=family_fixture_owner_b
beat=family_fixture_clock
sql() { docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -Atq -U "$1" -d "$db" "${@:2}"; }
docker exec "$cid" psql -X -v ON_ERROR_STOP=1 -U postgres -q -c "CREATE ROLE family_fixture_schema_owner NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $a LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $b LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $c LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $beat LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;"
docker exec "$cid" createdb -U postgres -O family_fixture_schema_owner "$db"
sql "$admin" < schema.sql
sql "$admin" < seed.sql
h1=00000000-0000-0000-0000-000000000001
h2=00000000-0000-0000-0000-000000000002
r1=00000000-0000-0000-0000-000000000101
r2=00000000-0000-0000-0000-000000000102
r3=00000000-0000-0000-0000-000000000103
r5=00000000-0000-0000-0000-000000000105
p3=00000000-0000-0000-0000-000000000013
count=0
check() { local label="$1" expected="$2" login="$3" query="$4" actual; actual="$(sql "$login" -c "$query")"; [[ "$actual" == "$expected" ]] || { printf 'FAIL %s: expected %s got %s\n' "$label" "$expected" "$actual" >&2; exit 1; }; count=$((count+1)); printf 'PASS %s\n' "$label"; }
denied() { local label="$1" login="$2" query="$3" state="$4" err; if err="$(sql "$login" -v VERBOSITY=verbose -c "$query" 2>&1)"; then echo "FAIL $label accepted" >&2; exit 1; fi; [[ "$err" == *"$state:"* ]] || { echo "FAIL $label unexpected error $err" >&2; exit 1; }; count=$((count+1)); printf 'PASS %s\n' "$label"; }
# A restored database must refuse everything until a trusted operator starts a new
# epoch. Every restore below proves the lock first, then follows that procedure.
restored_locked() {
 local label="$1"
 check "${label}_lineage_not_current" f "$admin" 'SELECT family.lineage_current()'
 check "${label}_locked_reads" 0 "$a" 'SELECT count(*) FROM family.records'
 check "${label}_locked_creation" "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['00000000-0000-0000-0000-000000000011'::uuid],'Denied',NULL)"
 denied "${label}_locked_confirmation" "$admin" "SELECT family.confirm_grants('$h1','$a')" 55000
}
begin_epoch() { sql "$admin" -c "SELECT family.begin_epoch($1,'2026-01-01 UTC')"; }
confirm_all() { sql "$admin" -c "SELECT count(family.confirm_grants(household_id,login)) FROM family.memberships" >/dev/null; }
check owner_a_visibility 4 "$a" 'SELECT count(*) FROM family.records'
check restricted_child_visibility 1 "$b" 'SELECT count(*) FROM family.records'
check owner_b_visibility 1 "$c" 'SELECT count(*) FROM family.records'
check cross_household_hidden 0 "$a" "SELECT count(*) FROM family.records WHERE household_id='$h2'"
check shared_record_hidden 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r3'"
denied empty_child_scope_rejected "$admin" "INSERT INTO family.records(household_id,id,kind,scope_kind,title) VALUES ('$h1','$r5','note','child','Invalid fixture')" 23514
denied remove_last_child_rejected "$admin" "DELETE FROM family.record_children WHERE household_id='$h1' AND record_id='$r1'" 23514
denied wrong_grant_scope "$admin" "INSERT INTO family.grants(household_id,login,scope_id,class,action,starts_at,expires_at) VALUES ('$h1','$a','$p3','schedule','read','2000-01-01','2100-01-01')" 23503
check nonlogin_definer t "$admin" "SELECT NOT rolcanlogin AND NOT rolsuper AND NOT rolbypassrls FROM pg_roles WHERE rolname='family_fixture_schema_owner'"
check function_owner family_fixture_schema_owner "$admin" "SELECT pg_get_userbyid(proowner) FROM pg_proc WHERE oid='family.update_record(uuid,uuid,bigint,text,timestamptz)'::regprocedure"
denied assume_owner_role "$a" 'SET ROLE family_fixture_schema_owner' 42501
denied create_shadow_object "$a" 'CREATE TABLE public.shadow(id int)' 42501
denied non_read_committed "$a" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT family.update_record('$h1','$r1',1,'Blocked',NULL)" 25000
check child_association_filtered 1 "$b" 'SELECT count(*) FROM family.record_children'
check related_hidden 0 "$b" 'SELECT count(*) FROM family.links'
check owner_link_visible 1 "$a" 'SELECT count(*) FROM family.links'
check page_lookahead 2 "$a" "SELECT count(*) FROM family.record_page('$h1',NULL,NULL,1)"
check page_cursor 1 "$a" "SELECT count(*) FROM family.record_page('$h1',NULL,'00000000-0000-0000-0000-000000000103',1)"
check page_child_filter 2 "$a" "SELECT count(*) FROM family.record_page('$h1','00000000-0000-0000-0000-000000000011',NULL,50)"
check page_hidden_no_lookahead 1 "$b" "SELECT count(*) FROM family.record_page('$h1',NULL,NULL,1)"
check page_shared_hidden 1 "$b" "SELECT count(*) FROM family.record_page('$h1','00000000-0000-0000-0000-000000000011',NULL,50)"
check page_scope_array 1 "$b" "SELECT cardinality(profile_ids) FROM family.record_page('$h1',NULL,NULL,1)"
check page_invalid_limit 0 "$a" "SELECT count(*) FROM family.record_page('$h1',NULL,NULL,2147483647)"
check page_cross_household 0 "$a" "SELECT count(*) FROM family.record_page('$h2',NULL,NULL,50)"
check related_page_owner 1 "$a" "SELECT count(*) FROM family.related_page('$h1','$r1',NULL,50)"
check related_page_hidden 0 "$b" "SELECT count(*) FROM family.related_page('$h1','$r1',NULL,50)"
check related_page_denied_origin 0 "$b" "SELECT count(*) FROM family.related_page('$h1','$r2',NULL,50)"
check prepared_parameters 1 "$b" "PREPARE fixture_page(uuid,uuid,uuid,integer) AS SELECT count(*) FROM family.record_page(\$1,\$2,\$3,\$4); EXECUTE fixture_page('$h1',NULL,NULL,50)"

# Unified origin-status and page projection.
check related_result_owner 1 "$a" "SELECT jsonb_array_length(family.related_result('$h1','$r1',NULL,50))"
check related_result_visible_empty '[]' "$b" "SELECT family.related_result('$h1','$r1',NULL,50)"
check related_result_hidden_origin "" "$b" "SELECT family.related_result('$h1','$r2',NULL,50)"
check related_result_missing_origin "" "$b" "SELECT family.related_result('$h1','$r5',NULL,50)"
check related_result_cross_tenant "" "$a" "SELECT family.related_result('$h2','$r1',NULL,50)"
check related_result_other_tenant_same_id '[]' "$c" "SELECT family.related_result('$h2','$r1',NULL,50)"
check related_result_cursor_exhausted '[]' "$a" "SELECT family.related_result('$h1','$r1','$r2',50)"
check related_result_invalid_limit "" "$a" "SELECT family.related_result('$h1','$r1',NULL,2147483647)"
check related_result_null_limit "" "$a" "SELECT family.related_result('$h1','$r1',NULL,NULL)"
check related_result_null_origin "" "$a" "SELECT family.related_result('$h1',NULL,NULL,50)"
check related_result_prepared "$r2" "$a" "PREPARE fixture_related(uuid,uuid,uuid,integer) AS SELECT family.related_result(\$1,\$2,\$3,\$4)#>>'{0,id}'; EXECUTE fixture_related('$h1','$r1',NULL,50)"
check related_result_invoker t "$admin" "SELECT NOT prosecdef FROM pg_proc WHERE oid='family.related_result(uuid,uuid,uuid,integer)'::regprocedure"

denied direct_update_forbidden "$a" "UPDATE family.records SET title='Blocked'" 42501
denied grant_table_private "$b" 'SELECT * FROM family.grants' 42501
denied cross_household_child_fk "$admin" "INSERT INTO family.record_children(household_id,record_id,profile_id) VALUES ('$h1','$r1','$p3')" 23503
check create_active_read_only_denied "" "$b" "SELECT family.create_record('$h1','appointment','child',ARRAY['00000000-0000-0000-0000-000000000011'::uuid],'Denied',NULL)"
check read_only_cas_denied "" "$b" "SELECT family.update_record('$h1','$r1',1,'Blocked',NULL)"
check cross_household_cas_denied "" "$a" "SELECT family.update_record('$h2','$r1',1,'Blocked',NULL)"
check cas_success 2 "$a" "SELECT family.update_record('$h1','$r1',1,'Updated synthetic',NULL)"
check stale_cas_denied "" "$a" "SELECT family.update_record('$h1','$r1',1,'Stale',NULL)"
check unchanged_after_stale 'Updated synthetic|2' "$a" "SELECT title,revision FROM family.records WHERE id='$r1'"
denied invalid_title "$a" "SELECT family.update_record('$h1','$r1',2,'',NULL)" 23514
check rollback_preserves_revision 2 "$a" "SELECT revision FROM family.records WHERE id='$r1'"
# Two independent sessions attempt the same revision; exactly one wins.
sql "$a" -c "SELECT coalesce(family.update_record('$h1','$r1',2,'Concurrent A',NULL),0)" >"$work/a" &
pid_a=$!
sql "$a" -c "SELECT coalesce(family.update_record('$h1','$r1',2,'Concurrent B',NULL),0)" >"$work/b" &
pid_b=$!
wait "$pid_a"; wait "$pid_b"
[[ "$(cat "$work/a" "$work/b" | sort -n | tr '\n' ' ')" == '0 3 ' ]] || { echo 'FAIL concurrent CAS' >&2; exit 1; }
count=$((count+1)); echo 'PASS concurrent_cas_exactly_one'
check concurrent_revision 3 "$a" "SELECT revision FROM family.records WHERE id='$r1'"
# Administrator holds the household lock during a grant revocation. A writer that
# begins while revocation is uncommitted must wait and recheck after commit.
sql "$admin" -c "BEGIN; SET LOCAL application_name='family-revoke-fixture'; UPDATE family.grants SET revoked=true WHERE household_id='$h1' AND login='$a' AND scope_id='00000000-0000-0000-0000-000000000011' AND class='schedule' AND action='write'; SELECT pg_sleep(6); COMMIT" >"$work/revoke" &
pid_revoke=$!
ready=0
for i in $(seq 1 30); do
 if [[ "$(sql "$admin" -c "SELECT count(*) FROM pg_stat_activity WHERE application_name='family-revoke-fixture' AND wait_event='PgSleep'")" == 1 ]]; then ready=1; break; fi
 sleep 0.1
done
[[ "$ready" == 1 ]] || { echo 'FAIL revoke barrier'; exit 1; }
sql "$a" -c "SET application_name='family-writer-fixture'; SELECT coalesce(family.update_record('$h1','$r1',3,'Must not commit',NULL),0)" >"$work/writer" &
pid_writer=$!
blocked=0
for i in $(seq 1 30); do
 if [[ "$(sql "$admin" -c "SELECT count(*) FROM pg_stat_activity WHERE application_name='family-writer-fixture' AND wait_event_type='Lock'")" == 1 ]]; then blocked=1; break; fi
 sleep 0.1
done
wait "$pid_revoke"; wait "$pid_writer"
[[ "$blocked" == 1 && "$(cat "$work/writer")" == 0 ]] || { echo 'FAIL revocation race'; exit 1; }
count=$((count+1)); echo 'PASS waiting_writer_rechecks_revocation'
check revoked_write_unchanged 3 "$a" "SELECT revision FROM family.records WHERE id='$r1'"
# Revoke and expire grants as fixture administrator; current reads must change.
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE login='$b'"
check revoked_visibility 0 "$b" 'SELECT count(*) FROM family.records'
sql "$admin" -c "UPDATE family.grants SET revoked=false,expires_at='2001-01-01 UTC' WHERE login='$b'"
check expired_visibility 0 "$b" 'SELECT count(*) FROM family.records'
# Protected creation checks (after previous revocation/expiry checks).
p1=00000000-0000-0000-0000-000000000011
p2=00000000-0000-0000-0000-000000000012
check create_expired_grant_denied "" "$b" "SELECT family.create_record('$h1','appointment','child',ARRAY['$p1'::uuid],'Denied',NULL)"
check create_cross_tenant "" "$a" "SELECT family.create_record('$h2','note','child',ARRAY['$p3'::uuid],'Denied',NULL)"
check create_foreign_child "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['$p3'::uuid],'Denied',NULL)"
check create_revoked_write "" "$a" "SELECT family.create_record('$h1','appointment','child',ARRAY['$p1'::uuid],'Denied',NULL)"
check create_shared_revoked "" "$a" "SELECT family.create_record('$h1','event','child',ARRAY['$p1'::uuid,'$p2'::uuid],'Denied',NULL)"
check create_empty_scope "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY[]::uuid[],'Denied',NULL)"
check create_multidimensional_scope "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY[ARRAY['$p1'::uuid,'$p2'::uuid]],'Denied',NULL)"
check create_null_scope_member "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['$p1'::uuid,NULL],'Denied',NULL)"
check create_duplicate_scope "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['$p1'::uuid,'$p1'::uuid],'Denied',NULL)"
check create_mixed_scope "" "$a" "SELECT family.create_record('$h1','note','household',ARRAY['$p1'::uuid],'Denied',NULL)"
check create_invalid_kind "" "$a" "SELECT family.create_record('$h1','health','child',ARRAY['$p1'::uuid],'Denied',NULL)"
check create_invalid_date "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['$p1'::uuid],'Denied','infinity')"
check create_invalid_title "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['$p1'::uuid],'',NULL)"
denied create_non_read_committed "$a" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT family.create_record('$h1','note','child',ARRAY['$p1'::uuid],'Denied',NULL)" 25000
denied direct_create_forbidden "$a" "INSERT INTO family.records(household_id,id,kind,scope_kind,title) VALUES ('$h1','$r5','note','household','Denied')" 42501
check create_rejections_no_rows 4 "$a" "SELECT count(*) FROM family.records WHERE household_id='$h1'"
new_id="$(sql "$a" -c "SELECT family.create_record('$h1','note','child',ARRAY['$p1'::uuid,'$p2'::uuid],'Created synthetic note','2026-12-08 12:00 UTC')")"
[[ "$new_id" =~ ^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$ ]] || { echo 'FAIL generated ID'; exit 1; }
check create_shared_note 'note|1|Created synthetic note' "$a" "SELECT kind,revision,title FROM family.records WHERE id='$new_id'"
check create_associations 2 "$a" "SELECT count(*) FROM family.record_children WHERE record_id='$new_id'"
check create_hidden_other_tenant 0 "$c" "SELECT count(*) FROM family.records WHERE id='$new_id'"
check create_hidden_restricted 0 "$b" "SELECT count(*) FROM family.records WHERE id='$new_id'"
household_id="$(sql "$a" -c "SELECT family.create_record('$h1','task','household',ARRAY[]::uuid[],'Created household fixture',NULL)")"
[[ "$household_id" =~ ^[0-9a-f-]{36}$ ]] || { echo 'FAIL household creation'; exit 1; }
check create_household_scope household "$a" "SELECT scope_kind FROM family.records WHERE id='$household_id'"
check create_household_no_children 0 "$a" "SELECT count(*) FROM family.record_children WHERE record_id='$household_id'"

# Independent logical restore to a second empty database, same isolated cluster/roles.
docker exec "$cid" createdb -U postgres family_restore
docker exec "$cid" pg_dump -U postgres "$db" | docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -q -U postgres -d family_restore >/dev/null
before="$(sql "$a" -c 'SELECT household_id,id,title,revision FROM family.records ORDER BY id')"
db=family_restore
restored_locked restored
denied epoch_runtime_denied "$a" "SELECT family.begin_epoch(1,'2026-01-01 UTC')" 42501
denied epoch_witness_required "$admin" "SELECT family.begin_epoch(NULL,'2026-01-01 UTC')" 22023
denied epoch_infinite_witness_time "$admin" "SELECT family.begin_epoch(1,'-infinity')" 22023
denied epoch_clock_behind_witness "$admin" "SELECT family.begin_epoch(1,clock_timestamp()+interval '1 hour')" 22023
check epoch_unchanged_after_refusals 1 "$admin" 'SELECT family.current_epoch()'
check epoch_exceeds_witness 8 "$admin" "SELECT family.begin_epoch(7,'2026-01-01 UTC')"
check epoch_lineage_current t "$admin" 'SELECT family.lineage_current()'
check epoch_unconfirmed_grants_inert 0 "$a" 'SELECT count(*) FROM family.records'
check epoch_confirm_one_account t "$admin" "SELECT family.confirm_grants('$h1','$a')>0"
check epoch_confirm_idempotent 0 "$admin" "SELECT family.confirm_grants('$h1','$a')"
check epoch_other_account_still_inert 0 "$c" 'SELECT count(*) FROM family.records'
confirm_all
check restored_records "$before" "$a" 'SELECT household_id,id,title,revision FROM family.records ORDER BY id'
check restored_permissions 0 "$b" 'SELECT count(*) FROM family.records'
check restored_links 1 "$a" 'SELECT count(*) FROM family.links'
# Graph qualification in the restored disposable database.
check related_result_expired_origin "" "$b" "SELECT family.related_result('$h1','$r1',NULL,50)"
check graph_expired_root "" "$b" "SELECT family.record_graph('$h1','$r1',NULL,2,32)"
sql "$admin" -c "UPDATE family.grants SET revoked=false,expires_at='2100-01-01 UTC' WHERE login='$b'"
check graph_owner_nodes 2 "$a" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,2,32)->'nodes')"
check graph_owner_edges 1 "$a" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,2,32)->'edges')"
check graph_hidden_root "" "$b" "SELECT family.record_graph('$h1','$r2',NULL,2,32)"
check graph_missing_root "" "$b" "SELECT family.record_graph('$h1','$r5',NULL,2,32)"
check graph_filtered_root "" "$a" "SELECT family.record_graph('$h1','$r1','$p2',2,32)"
check graph_cross_household "" "$a" "SELECT family.record_graph('$h2','$r1',NULL,2,32)"
check graph_same_id_other_household 'Synthetic other household' "$c" "SELECT family.record_graph('$h2','$r1',NULL,2,32)#>>'{nodes,0,record,title}'"
check graph_restricted_single_node 1 "$b" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,3,32)->'nodes')"
check graph_hidden_no_truncation false "$b" "SELECT family.record_graph('$h1','$r1',NULL,3,1)->>'truncated'"
check graph_visible_truncation true "$a" "SELECT family.record_graph('$h1','$r1',NULL,3,1)->>'truncated'"
check graph_invalid_depth "" "$a" "SELECT family.record_graph('$h1','$r1',NULL,4,32)"
check graph_invalid_limit "" "$a" "SELECT family.record_graph('$h1','$r1',NULL,2,33)"
check graph_null_limit "" "$a" "SELECT family.record_graph('$h1','$r1',NULL,2,NULL)"
check graph_node_fields 'appointment|3|1' "$a" "SELECT concat_ws('|',g#>>'{nodes,0,record,kind}',g#>>'{nodes,0,record,revision}',jsonb_array_length(g#>'{nodes,0,record,profile_ids}')) FROM (SELECT family.record_graph('$h1','$r1',NULL,2,32) g) q"
# A child-visible record linked solely through a hidden sibling record.
sql "$admin" -c "BEGIN; INSERT INTO family.records(household_id,id,kind,scope_kind,title) VALUES ('$h1','$r5','appointment','child','Synthetic graph destination'); INSERT INTO family.record_children(household_id,record_id,profile_id) VALUES ('$h1','$r5','$p1'); INSERT INTO family.links VALUES ('$h1','$r2','$r5'); COMMIT"
check graph_hidden_bridge 1 "$b" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,3,32)->'nodes')"
check graph_child_filtered_bridge 1 "$a" "SELECT jsonb_array_length(family.record_graph('$h1','$r1','$p1',3,32)->'nodes')"
check graph_owner_two_hop 2 "$a" "SELECT family.record_graph('$h1','$r1',NULL,2,32)#>>'{nodes,2,distance}'"
check graph_depth_boundary 2 "$a" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,1,32)->'nodes')"
check graph_depth_not_truncation false "$a" "SELECT family.record_graph('$h1','$r1',NULL,1,2)->>'truncated'"
check graph_cap_truncation true "$a" "SELECT family.record_graph('$h1','$r1',NULL,2,2)->>'truncated'"
sql "$admin" -c "INSERT INTO family.links VALUES ('$h1','$r1','$r5')"
check graph_cycle_nodes 3 "$a" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,3,32)->'nodes')"
check graph_cycle_edges 3 "$a" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,3,32)->'edges')"
check graph_shortest_distance 1 "$a" "SELECT family.record_graph('$h1','$r1',NULL,3,32)#>>'{nodes,2,distance}'"
check graph_restricted_direct 2 "$b" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,3,32)->'nodes')"
check graph_restricted_induced_edges 1 "$b" "SELECT jsonb_array_length(family.record_graph('$h1','$r1',NULL,3,32)->'edges')"
check graph_restricted_cap_no_hidden_signal false "$b" "SELECT family.record_graph('$h1','$r1',NULL,3,2)->>'truncated'"

check related_result_restored_hidden_origin "" "$b" "SELECT family.related_result('$h1','$r2',NULL,50)"
check related_result_visible_lookahead 2 "$a" "SELECT jsonb_array_length(family.related_result('$h1','$r1',NULL,1))"
check related_result_order "$r2|$r5" "$a" "SELECT concat_ws('|',g#>>'{0,id}',g#>>'{1,id}') FROM (SELECT family.related_result('$h1','$r1',NULL,1) g) q"
check related_result_cursor "$r5" "$a" "SELECT family.related_result('$h1','$r1','$r2',1)#>>'{0,id}'"
check related_result_hidden_no_lookahead 1 "$b" "SELECT jsonb_array_length(family.related_result('$h1','$r1',NULL,1))"
check related_result_scope_projection "$p1" "$b" "SELECT family.related_result('$h1','$r1',NULL,1)#>>'{0,profile_ids,0}'"

# Read policies use one statement snapshot and one statement-start time.
denied private_write_authorizer "$b" "SELECT family.can_access('$h1','$r1','write')" 42501
check read_helper_visible t "$b" "SELECT family.can_read('$h1','$r1')"
check read_helper_hidden f "$b" "SELECT family.can_read('$h1','$r2')"
check repeatable_read_denied 0 "$b" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT count(*) FROM family.records; COMMIT"
check serializable_read_denied 0 "$b" "BEGIN ISOLATION LEVEL SERIALIZABLE; SELECT count(*) FROM family.record_page('$h1',NULL,NULL,50); COMMIT"
check repeatable_read_related_denied "" "$b" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT family.related_result('$h1','$r1',NULL,50); COMMIT"
check repeatable_read_graph_denied "" "$b" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT family.record_graph('$h1','$r1',NULL,2,32); COMMIT"
# Gate ensures the reader statement starts before the administrator commits.
# A delayed statement sees its original grant snapshot, the next statement denies.
sql "$b" -c "SET application_name='family-reader-fixture'; SET statement_timeout='10s'; WITH gate AS MATERIALIZED (SELECT '$r1'::uuid AS id,pg_sleep(3)) SELECT jsonb_array_length(family.related_result('$h1',gate.id,NULL,50)) FROM gate" >"$work/reader" &
pid_reader=$!
ready=0
for i in $(seq 1 25); do
 if [[ "$(sql "$admin" -c "SELECT count(*) FROM pg_stat_activity WHERE application_name='family-reader-fixture' AND wait_event='PgSleep'")" == 1 ]]; then ready=1; break; fi
 sleep 0.1
done
[[ "$ready" == 1 ]] || { echo 'FAIL read snapshot barrier'; exit 1; }
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE login='$b'"
wait "$pid_reader"
[[ "$(cat "$work/reader")" == 1 ]] || { echo 'FAIL consistent in-flight read'; exit 1; }
count=$((count+1)); echo 'PASS statement_snapshot_during_revocation'
check next_statement_related_denied "" "$b" "SELECT family.related_result('$h1','$r1',NULL,50)"
check next_statement_graph_denied "" "$b" "SELECT family.record_graph('$h1','$r1',NULL,2,32)"
check next_statement_page_denied 0 "$b" "SELECT count(*) FROM family.record_page('$h1',NULL,NULL,50)"
# A grant expiring during a bounded statement is evaluated at its start.
sql "$admin" -c "UPDATE family.grants SET revoked=false,expires_at=clock_timestamp()+interval '2 seconds' WHERE login='$b'"
check statement_clock_consistent 2 "$b" "WITH gate AS MATERIALIZED (SELECT '$r1'::uuid AS id,pg_sleep(3)) SELECT jsonb_array_length(family.record_graph('$h1',gate.id,NULL,2,32)->'nodes') FROM gate"
check expired_next_statement 0 "$b" "SELECT count(*) FROM family.records"

# Collaboration runs after prior isolation, restore and revocation regressions.
sql "$admin" -c "UPDATE family.grants SET revoked=false,expires_at='2100-01-01 UTC' WHERE login='$b'; UPDATE family.grants SET revoked=false WHERE login='$a' AND household_id='$h1'"
# A grant that was revoked at confirmation time stays inert when only the flag is cleared.
check history_unconfirmed_regrant_inert "" "$a" "SELECT family.change_history('$h1','$r1')"
confirm_all
check history_restored_current_revision 3 "$a" "SELECT family.change_history('$h1','$r1')->>'current_revision'"
check history_restored 3 "$a" "SELECT jsonb_array_length(family.change_history('$h1','$r1')->'changes')"
check history_read_only_denied "" "$b" "SELECT family.change_history('$h1','$r1')"
check patch_read_only_denied "" "$b" "SELECT family.patch_record('$h1','$r1',99,true,'Denied',false,NULL)"
check history_cross_tenant "" "$a" "SELECT family.change_history('$h2','$r1')"
check history_hidden_origin "" "$b" "SELECT family.change_history('$h1','$r2')"
denied history_direct_read "$a" "SELECT * FROM family.record_changes" 42501
denied history_direct_write "$a" "DELETE FROM family.record_changes" 42501
denied patch_isolation "$a" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT family.patch_record('$h1','$r1',3,true,'Denied',false,NULL)" 25000
check patch_missing "" "$a" "SELECT family.patch_record('$h1','00000000-0000-0000-0000-000000009999',1,true,'Missing',false,NULL)"
check patch_empty "" "$a" "SELECT family.patch_record('$h1','$r1',3,false,NULL,false,NULL)"
check patch_invalid_title "" "$a" "SELECT family.patch_record('$h1','$r1',3,true,'',false,NULL)"
check patch_invalid_date "" "$a" "SELECT family.patch_record('$h1','$r1',3,false,NULL,true,'infinity')"
check patch_unset_payload "" "$a" "SELECT family.patch_record('$h1','$r1',3,false,'Ignored',true,NULL)"
check patch_title updated "$a" "SELECT family.patch_record('$h1','$r1',3,true,'Collaboration fixture',false,NULL)->>'status'"
check patch_stale 'conflict|4' "$a" "SELECT concat_ws('|',x->>'status',x->>'revision') FROM (SELECT family.patch_record('$h1','$r1',3,true,'Stale',false,NULL) x) q"
check patch_noop 'unchanged|4' "$a" "SELECT concat_ws('|',x->>'status',x->>'revision') FROM (SELECT family.patch_record('$h1','$r1',4,true,'Collaboration fixture',false,NULL) x) q"
check history_noop_stale_no_change 4 "$a" "SELECT jsonb_array_length(family.change_history('$h1','$r1')->'changes')"
sql "$admin" -c "INSERT INTO family.grants(household_id,login,scope_id,class,action,starts_at,expires_at) VALUES ('$h1','$b','$p1','schedule','write','2000-01-01','2100-01-01')"
check patch_second_editor 'updated|5' "$b" "SELECT concat_ws('|',x->>'status',x->>'revision') FROM (SELECT family.patch_record('$h1','$r1',4,false,NULL,true,'2026-12-08 12:00 UTC') x) q"
check patch_retained_title 'Collaboration fixture|5' "$a" "SELECT title,revision FROM family.records WHERE id='$r1'"
check history_actor_fields "$b|false|true" "$a" "SELECT concat_ws('|',x->>'actor',x->>'title_changed',x->>'due_changed') FROM jsonb_array_elements(family.change_history('$h1','$r1')->'changes') x WHERE x->>'revision'='5'"
check patch_clear_date updated "$b" "SELECT family.patch_record('$h1','$r1',5,false,NULL,true,NULL)->>'status'"
check patch_date_cleared t "$a" "SELECT due_at IS NULL FROM family.records WHERE id='$r1'"
check patch_shared_scope_denied "" "$b" "SELECT family.patch_record('$h1','$r3',1,true,'Denied',false,NULL)"
# Distinct actual fixture database logins compete for revision 6.
sql "$a" -c "SELECT family.patch_record('$h1','$r1',6,true,'Editor A fixture',false,NULL)->>'status'" >"$work/a" &
pid_a=$!
sql "$b" -c "SELECT family.patch_record('$h1','$r1',6,true,'Editor B fixture',false,NULL)->>'status'" >"$work/b" &
pid_b=$!
wait "$pid_a"; wait "$pid_b"
[[ "$(cat "$work/a" "$work/b" | sort | tr '\n' ' ')" == 'conflict updated ' ]] || { echo 'FAIL concurrent collaborators'; exit 1; }
count=$((count+1)); echo 'PASS distinct_editor_race'
check patch_race_revision 7 "$a" "SELECT revision FROM family.records WHERE id='$r1'"
check patch_race_history 7 "$b" "SELECT jsonb_array_length(family.change_history('$h1','$r1')->'changes')"
# Explicit rollback must also roll back attribution.
sql "$b" -c "BEGIN; SELECT family.patch_record('$h1','$r1',7,true,'Rollback fixture',false,NULL); ROLLBACK"
check patch_rollback_revision 7 "$a" "SELECT revision FROM family.records WHERE id='$r1'"
check history_rollback 7 "$a" "SELECT jsonb_array_length(family.change_history('$h1','$r1')->'changes')"
for rev in $(seq 7 40); do
 [[ "$(sql "$a" -c "SELECT family.patch_record('$h1','$r1',$rev,true,'Revision fixture $rev',false,NULL)->>'status'")" == updated ]] || exit 1
done
check history_current_revision 41 "$a" "SELECT family.change_history('$h1','$r1')->>'current_revision'"
check history_matches_latest 41 "$a" "SELECT family.change_history('$h1','$r1')#>>'{changes,31,revision}'"
check history_bounded '32|true|10|41' "$a" "SELECT concat_ws('|',jsonb_array_length(x->'changes'),x->>'older_changes_omitted',x#>>'{changes,0,revision}',x#>>'{changes,31,revision}') FROM (SELECT family.change_history('$h1','$r1') x) q"
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE login='$b' AND action='write'"
check history_revoked_editor "" "$b" "SELECT family.change_history('$h1','$r1')"
check patch_revoked_editor "" "$b" "SELECT family.patch_record('$h1','$r1',41,true,'Denied',false,NULL)"
check revoked_editor_can_still_read 41 "$b" "SELECT revision FROM family.records WHERE id='$r1'"

# Sharing Pass provenance and lifecycle (fixture administrator provisions identity assertions).
sql "$admin" -c "INSERT INTO family.sharing_accounts VALUES ('$a'),('$b'),('$c'); INSERT INTO family.sharing_admins VALUES ('$h1','$a'); INSERT INTO family.sharing_step_up VALUES ('$h1','$a',clock_timestamp()),('$h1','$b',clock_timestamp()),('$h1','$c',clock_timestamp())"
denied pass_direct_table "$b" "SELECT * FROM family.sharing_passes" 42501
denied pass_direct_attestation "$b" "UPDATE family.sharing_step_up SET verified_at=clock_timestamp()" 42501
denied pass_private_helper "$b" "SELECT family.scope_permitted('$h1',ARRAY['$p1'::uuid],'schedule','read',clock_timestamp())" 42501
check pass_nonadmin_denied "" "$b" "SELECT family.offer_pass('$h1','$c',ARRAY['$p1'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
check pass_sensitive_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['health'],ARRAY[true],60,3600,true)"
check pass_foreign_scope_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p3'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
check pass_duplicate_scope_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid,'$p2'::uuid],ARRAY['schedule','schedule'],ARRAY[true,false],60,3600,true)"
check pass_unconfirmed_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,false)"
pass="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)")"
[[ "$pass" =~ ^[0-9a-f-]{36}$ ]] || { echo 'FAIL pass issuance'; exit 1; }
count=$((count+1)); echo 'PASS pass_issued'
check pass_pending pending "$b" "SELECT family.pass_status('$h1','$pass')->>'state'"
check pass_pending_no_access 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
check pass_stranger_hidden "" "$c" "SELECT family.pass_status('$h1','$pass')"
check pass_stranger_accept "" "$c" "SELECT family.accept_pass('$h1','$pass',1,true)"
check pass_decline_confirmation "" "$b" "SELECT family.accept_pass('$h1','$pass',1,false)"
check pass_wrong_revision "" "$b" "SELECT family.accept_pass('$h1','$pass',2,true)"
check pass_duplicate_active "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
sql "$b" -c "SELECT family.accept_pass('$h1','$pass',1,true)" >"$work/a" &
pid_a=$!
sql "$b" -c "SELECT family.accept_pass('$h1','$pass',1,true)" >"$work/b" &
pid_b=$!
wait "$pid_a"; wait "$pid_b"
[[ "$(cat "$work/a" "$work/b" | grep -c '^2$')" == 1 ]] || { echo 'FAIL pass acceptance race'; exit 1; }
count=$((count+1)); echo 'PASS pass_accept_once'
check pass_accepted accepted "$b" "SELECT family.pass_status('$h1','$pass')->>'state'"
check pass_selected_read 1 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
check pass_no_scope_composition 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r3'"
check pass_edit updated "$b" "SELECT family.patch_record('$h1','$r2',1,true,'Shared fixture update',false,NULL)->>'status'"
check pass_history 2 "$b" "SELECT family.change_history('$h1','$r2')->>'current_revision'"
check pass_create_selected t "$b" "SELECT family.create_record('$h1','appointment','child',ARRAY['$p2'::uuid],'Shared fixture create',NULL) IS NOT NULL"
check pass_create_mixed_denied "" "$b" "SELECT family.create_record('$h1','appointment','child',ARRAY['$p1'::uuid,'$p2'::uuid],'Denied',NULL)"
check pass_create_category_denied "" "$b" "SELECT family.create_record('$h1','note','child',ARRAY['$p2'::uuid],'Denied',NULL)"
check pass_revocation 3 "$b" "SELECT family.revoke_pass('$h1','$pass',2)"
check pass_revoked_read 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
check pass_preserves_base 1 "$b" "SELECT count(*) FROM family.records WHERE id='$r1'"
pass2="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p1'::uuid,'$p2'::uuid],ARRAY['schedule','schedule'],ARRAY[false,false],60,3600,true)")"
[[ "$pass2" =~ ^[0-9a-f-]{36}$ ]]
check pass_second_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass2',1,true)"
check pass_complete_shared_read 1 "$b" "SELECT count(*) FROM family.records WHERE id='$r3'"
check pass_view_no_edit "" "$b" "SELECT family.patch_record('$h1','$r2',2,true,'Denied',false,NULL)"
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE household_id='$h1' AND login='$a' AND scope_id='$p2' AND class='schedule' AND action='read'"
check pass_cascade_grant revoked "$b" "SELECT family.pass_status('$h1','$pass2')->>'state'"
check pass_cascade_access 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
sql "$admin" -c "UPDATE family.grants SET revoked=false WHERE household_id='$h1' AND login='$a' AND scope_id='$p2' AND class='schedule' AND action='read'"
check pass_no_reactivation revoked "$b" "SELECT family.pass_status('$h1','$pass2')->>'state'"
pass3="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)")"
[[ "$pass3" =~ ^[0-9a-f-]{36}$ ]]
check pass_third_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass3',1,true)"
sql "$admin" -c "DELETE FROM family.sharing_admins WHERE household_id='$h1' AND login='$a'"
check pass_cascade_admin revoked "$b" "SELECT family.pass_status('$h1','$pass3')->>'state'"
check pass_cascade_admin_access 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"

# Access Review, Privacy Preview and withdrawal/rejoining lifecycle.
sql "$admin" -c "INSERT INTO family.sharing_admins VALUES ('$h1','$a'); UPDATE family.sharing_step_up SET verified_at=clock_timestamp()"
pass4="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)")"
[[ "$pass4" =~ ^[0-9a-f-]{36}$ ]]
check review_owner_has_pass t "$a" "SELECT EXISTS(SELECT 1 FROM jsonb_array_elements(family.access_review('$h1')) e WHERE e->>'id'='$pass4')"
check review_recipient_has_pass t "$b" "SELECT EXISTS(SELECT 1 FROM jsonb_array_elements(family.access_review('$h1')) e WHERE e->>'id'='$pass4')"
check review_stranger_empty '[]' "$c" "SELECT family.access_review('$h1')"
check preview_recipient_denied "" "$b" "SELECT family.privacy_preview('$h1','$pass4')"
check preview_other_tenant_denied "" "$a" "SELECT family.privacy_preview('$h2','$pass4')"
check preview_selected_edit t "$a" "SELECT EXISTS(SELECT 1 FROM jsonb_array_elements(family.privacy_preview('$h1','$pass4')) e WHERE e->>'id'='$r2' AND e->>'can_edit'='true')"
check preview_shared_excluded f "$a" "SELECT EXISTS(SELECT 1 FROM jsonb_array_elements(family.privacy_preview('$h1','$pass4')) e WHERE e->>'id'='$r3')"
check preview_no_title f "$a" "SELECT EXISTS(SELECT 1 FROM jsonb_array_elements(family.privacy_preview('$h1','$pass4')) e WHERE e?'title')"
sql "$admin" -c "UPDATE family.sharing_step_up SET verified_at=clock_timestamp()-interval '301 seconds' WHERE login='$b'"
check review_stale_stepup "" "$b" "SELECT family.access_review('$h1')"
check accept_stale_stepup "" "$b" "SELECT family.accept_pass('$h1','$pass4',1,true)"
sql "$admin" -c "UPDATE family.sharing_step_up SET verified_at=clock_timestamp()+interval '60 seconds' WHERE login='$b'"
check accept_future_stepup "" "$b" "SELECT family.accept_pass('$h1','$pass4',1,true)"
sql "$admin" -c "UPDATE family.sharing_step_up SET verified_at=clock_timestamp() WHERE login='$b'"
check withdraw_pass_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass4',1,true)"
check preview_accepted_denied "" "$a" "SELECT family.privacy_preview('$h1','$pass4')"
# Restore an active pass and all its private authorization metadata into another empty fixture DB.
docker exec "$cid" createdb -U postgres family_pass_restore
docker exec "$cid" pg_dump -U postgres "$db" | docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -q -U postgres -d family_pass_restore >/dev/null
db=family_pass_restore
restored_locked pass_restored
check pass_restored_status_locked "" "$b" "SELECT family.pass_status('$h1','$pass4')"
check pass_restored_epoch 9 "$admin" "SELECT family.begin_epoch(8,'2026-01-01 UTC')"
check pass_restored_admins_cleared 0 "$admin" 'SELECT count(*) FROM family.sharing_admins'
check pass_restored_verification_cleared 0 "$admin" 'SELECT count(*) FROM family.sharing_step_up'
check pass_restored_none_live 0 "$admin" "SELECT count(*) FROM family.sharing_passes WHERE state IN ('pending','accepted')"
# A designated, verified administrator still cannot share on unconfirmed grants.
sql "$admin" -c "INSERT INTO family.sharing_admins VALUES ('$h1','$a'); INSERT INTO family.sharing_step_up VALUES ('$h1','$a',clock_timestamp())"
check pass_restored_unconfirmed_issuer_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
sql "$admin" -c "DELETE FROM family.sharing_admins; DELETE FROM family.sharing_step_up"
confirm_all
sql "$admin" -c "INSERT INTO family.sharing_step_up VALUES ('$h1','$a',clock_timestamp()),('$h1','$b',clock_timestamp())"
check pass_restored_former_admin_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
# An accepted pass from the backup may have been revoked since. It never returns.
check pass_restored_revoked revoked "$b" "SELECT family.pass_status('$h1','$pass4')->>'state'"
check pass_restored_no_access 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
check pass_restored_no_reaccept "" "$b" "SELECT family.accept_pass('$h1','$pass4',1,true)"
# A new pass in the new epoch works, and the withdrawal checks below use it.
sql "$admin" -c "INSERT INTO family.sharing_admins VALUES ('$h1','$a')"
pass4="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)")"
[[ "$pass4" =~ ^[0-9a-f-]{36}$ ]]
check pass_new_epoch_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass4',1,true)"
check pass_new_epoch_active accepted "$b" "SELECT family.pass_status('$h1','$pass4')->>'state'"
check pass_new_epoch_access 1 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
# Remove base grants before membership deletion because the original FK is restrictive.
sql "$admin" -c "DELETE FROM family.grants WHERE household_id='$h1' AND login='$b'; DELETE FROM family.memberships WHERE household_id='$h1' AND login='$b'"
check membership_withdraw_access 0 "$b" "SELECT count(*) FROM family.records"
check membership_withdraw_old_attestation "" "$b" "SELECT family.pass_status('$h1','$pass4')"
sql "$admin" -c "INSERT INTO family.memberships VALUES ('$h1','$b'); INSERT INTO family.sharing_step_up VALUES ('$h1','$b',clock_timestamp())"
check membership_rejoin_revoked revoked "$b" "SELECT family.pass_status('$h1','$pass4')->>'state'"
check membership_rejoin_no_access 0 "$b" "SELECT count(*) FROM family.records"
check membership_rejoin_no_reaccept "" "$b" "SELECT family.accept_pass('$h1','$pass4',1,true)"
pass5="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)")"
[[ "$pass5" =~ ^[0-9a-f-]{36}$ ]]
check account_pass_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass5',1,true)"
sql "$admin" -c "UPDATE family.sharing_accounts SET active=false WHERE login='$b'"
check inactive_account_no_access 0 "$b" "SELECT count(*) FROM family.records"
check inactive_account_no_review "" "$b" "SELECT family.access_review('$h1')"
check inactive_account_no_invite "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
sql "$admin" -c "UPDATE family.sharing_accounts SET active=true WHERE login='$b'; INSERT INTO family.sharing_step_up VALUES ('$h1','$b',clock_timestamp())"
check account_reactivation_pass_revoked revoked "$b" "SELECT family.pass_status('$h1','$pass5')->>'state'"
check account_reactivation_no_access 0 "$b" "SELECT count(*) FROM family.records"
pass6="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[false],1,3,true)")"
[[ "$pass6" =~ ^[0-9a-f-]{36}$ ]]
sleep 2
check offer_expired_state expired "$b" "SELECT family.pass_status('$h1','$pass6')->>'state'"
check offer_expired_accept_denied "" "$b" "SELECT family.accept_pass('$h1','$pass6',1,true)"
pass7="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[false],4,6,true)")"
[[ "$pass7" =~ ^[0-9a-f-]{36}$ ]]
check access_expiring_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass7',1,true)"
check access_expiring_visible 1 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
sleep 7
check access_expired_state expired "$b" "SELECT family.pass_status('$h1','$pass7')->>'state'"
check access_expired_denied 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"

# A live pass ends when its issuer's grants are no longer confirmed.
pass8="$(sql "$a" -c "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[false],60,3600,true)")"
[[ "$pass8" =~ ^[0-9a-f-]{36}$ ]]
check issuer_confirmed_accept 2 "$b" "SELECT family.accept_pass('$h1','$pass8',1,true)"
check issuer_confirmed_visible 1 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
sql "$admin" -c "UPDATE family.grants SET authority_epoch=1 WHERE household_id='$h1' AND login='$a' AND scope_id='$p2' AND class='schedule' AND action='read'"
check issuer_unconfirmed_pass_ends revoked "$b" "SELECT family.pass_status('$h1','$pass8')->>'state'"
check issuer_unconfirmed_no_access 0 "$b" "SELECT count(*) FROM family.records WHERE id='$r2'"
confirm_all
check issuer_reconfirmed_pass_stays_ended revoked "$b" "SELECT family.pass_status('$h1','$pass8')->>'state'"

# Parenting plan persistence: use the existing restored disposable DB.
# Re-enroll synthetic direct grants only after prior withdrawal checks finish.
plan=00000000-0000-0000-0000-000000000201
sql "$admin" -c "INSERT INTO family.grants(household_id,login,scope_id,class,action,starts_at,expires_at) SELECT '$h1','$b','$p1','schedule',x,'2000-01-01 UTC','2100-01-01 UTC' FROM unnest(ARRAY['read','write']) x; UPDATE family.sharing_step_up SET verified_at=clock_timestamp(); INSERT INTO family.parenting_plans(household_id,id,child,parent_a,parent_b,anchor,pattern) VALUES('$h1','$plan','$p1','$a','$b',(clock_timestamp() AT TIME ZONE 'UTC')::date,'A')"
day0="$(sql "$admin" -c "SELECT (clock_timestamp() AT TIME ZONE 'UTC')::date")"
f="('$day0'::date+5)"
l="('$day0'::date+6)"
v="family.parenting_view('$h1','$plan',$f,$l)"
check parent_read_a A "$a" "SELECT $v #>>'{days,0,slot}'"
check parent_read_b 1 "$b" "SELECT $v->>'revision'"
check parent_calendar_scope "$h1|$p1|$plan" "$a" "SELECT $v->>'household', $v->>'child', $v->>'plan'"
check parent_other_household_hidden "" "$c" "SELECT $v"
check parent_unknown_hidden "" "$a" "SELECT family.parenting_view('$h1','$r1',$f,$l)"
denied parent_private_table "$a" 'SELECT * FROM family.parenting_plans' 42501
denied parent_private_proposals "$b" 'SELECT * FROM family.parenting_proposals' 42501
denied parent_private_permission_helper "$a" "SELECT family.parenting_direct('$h1','$p1','$b',true,clock_timestamp())" 42501
check parent_propose 1 "$a" "SELECT family.parenting_propose('$h1','$plan',1,$f,$l,'B')"
check parent_pending_no_calendar_change A "$b" "SELECT $v #>>'{days,0,slot}'"
check parent_pending_visible pending "$b" "SELECT $v #>>'{requests,0,state}'"
check parent_pending_receipt_hidden "" "$b" "SELECT family.parenting_receipt('$h1','$plan',1)"
check parent_pending_boundary_unchanged false "$b" "SELECT $v #>>'{days,0,assignment_changed}'"
check parent_no_self_accept "" "$a" "SELECT family.parenting_resolve('$h1','$plan',1,1,'accepted')"
check parent_no_peer_withdraw "" "$b" "SELECT family.parenting_resolve('$h1','$plan',1,1,'withdrawn')"
check parent_no_second_pending "" "$a" "SELECT family.parenting_propose('$h1','$plan',1,$f,$l,'B')"
check parent_no_early_expiry "" "$b" "SELECT family.parenting_resolve('$h1','$plan',1,1,'expired')"
# Distinct DB sessions using same authorized identity race; only one decision succeeds.
sql "$b" -c "SELECT coalesce(family.parenting_resolve('$h1','$plan',1,1,'accepted'),0)" >"$work/a" &
pid_a=$!
sql "$b" -c "SELECT coalesce(family.parenting_resolve('$h1','$plan',1,1,'accepted'),0)" >"$work/b" &
pid_b=$!
wait "$pid_a"; wait "$pid_b"
[[ "$(cat "$work/a" "$work/b" | sort -n | tr '\n' ' ')" == '0 2 ' ]] || { echo 'FAIL parent concurrent acceptance'; exit 1; }
count=$((count+1)); echo 'PASS parent_concurrent_accept_once'
check parent_agreed_revision 2 "$a" "SELECT $v->>'revision'"
check parent_agreed_slot B "$b" "SELECT $v #>>'{days,0,slot}'"
check parent_exception_marker true "$a" "SELECT $v #>>'{days,1,exception}'"
check parent_accepted_receipt accepted "$b" "SELECT $v #>>'{requests,0,state}'"
check parent_boundary_change true "$a" "SELECT $v #>>'{days,0,assignment_changed}'"
check parent_inside_exception_unchanged false "$a" "SELECT $v #>>'{days,1,assignment_changed}'"
check parent_after_exception_change true "$b" "SELECT family.parenting_view('$h1','$plan','$day0'::date+7,'$day0'::date+7)#>>'{days,0,assignment_changed}'"
check parent_anchor_no_change false "$a" "SELECT family.parenting_view('$h1','$plan','$day0','$day0')#>>'{days,0,assignment_changed}'"
check parent_receipt_agreed_revision 2 "$b" "SELECT family.parenting_receipt('$h1','$plan',1)->>'agreed_revision'"
check parent_receipt_resolver B "$a" "SELECT family.parenting_receipt('$h1','$plan',1)->>'resolver'"
check parent_receipt_cross_scope_hidden "" "$c" "SELECT family.parenting_receipt('$h1','$plan',1)"
check parent_receipt_missing_hidden "" "$a" "SELECT family.parenting_receipt('$h1','$plan',256)"
check parent_receipt_bad_sequence "" "$a" "SELECT family.parenting_receipt('$h1','$plan',0)"
check parent_receipt_child_scope "$p1" "$a" "SELECT family.parenting_receipt('$h1','$plan',1)->>'child'"
check parent_projection_extreme_dates_denied "" "$a" "SELECT family.parenting_view('$h1','$plan',DATE '5874897-12-31',DATE '4713-01-01 BC')"
check parent_projection_infinite_denied "" "$a" "SELECT family.parenting_view('$h1','$plan',DATE '-infinity',DATE 'infinity')"
check parent_overlap_denied "" "$a" "SELECT family.parenting_propose('$h1','$plan',2,$f,$l,'A')"
check parent_stale_propose "" "$a" "SELECT family.parenting_propose('$h1','$plan',1,'$day0'::date+8,'$day0'::date+9,'B')"
check parent_past_denied "" "$a" "SELECT family.parenting_propose('$h1','$plan',2,'$day0'::date,'$day0'::date+1,'B')"
check parent_large_projection_denied "" "$a" "SELECT family.parenting_view('$h1','$plan','$day0','$day0'::date+366)"
check parent_second_proposal 2 "$b" "SELECT family.parenting_propose('$h1','$plan',2,'$day0'::date+8,'$day0'::date+9,'B')"
check parent_decline 2 "$a" "SELECT family.parenting_resolve('$h1','$plan',2,2,'declined')"
check parent_decline_receipt declined "$b" "SELECT $v #>>'{requests,0,state}'"
check parent_third_proposal 3 "$a" "SELECT family.parenting_propose('$h1','$plan',2,'$day0'::date+8,'$day0'::date+9,'B')"
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE household_id='$h1' AND login='$a' AND scope_id='$p1' AND class='schedule' AND action='write'"
check parent_revocation_cancelled cancelled "$b" "SELECT $v #>>'{requests,0,state}'"
check parent_cancelled_receipt cancelled "$b" "SELECT family.parenting_receipt('$h1','$plan',3)->>'state'"
check parent_cancelled_no_resolver t "$b" "SELECT family.parenting_receipt('$h1','$plan',3)->'resolver'='null'::jsonb"
check parent_cancelled_no_revision_increment 2 "$b" "SELECT family.parenting_receipt('$h1','$plan',3)->>'agreed_revision'"
check parent_peer_approval_frozen "" "$b" "SELECT family.parenting_resolve('$h1','$plan',2,3,'accepted')"
sql "$admin" -c "UPDATE family.grants SET revoked=false WHERE household_id='$h1' AND login='$a' AND scope_id='$p1' AND class='schedule' AND action='write'"
check parent_no_revival "" "$b" "SELECT family.parenting_resolve('$h1','$plan',2,3,'accepted')"
check parent_new_proposal 4 "$a" "SELECT family.parenting_propose('$h1','$plan',2,'$day0'::date+8,'$day0'::date+9,'B')"
check parent_withdraw 2 "$a" "SELECT family.parenting_resolve('$h1','$plan',2,4,'withdrawn')"
check parent_withdraw_receipt withdrawn "$b" "SELECT $v #>>'{requests,0,state}'"
sql "$admin" -c "UPDATE family.sharing_step_up SET verified_at=clock_timestamp()-interval '301 seconds' WHERE login='$a'"
check parent_stale_stepup "" "$a" "SELECT family.parenting_propose('$h1','$plan',2,'$day0'::date+8,'$day0'::date+9,'B')"
check parent_read_no_stepup 2 "$a" "SELECT $v->>'revision'"
sql "$admin" -c "UPDATE family.sharing_step_up SET verified_at=clock_timestamp() WHERE login='$a'"
check parent_repeatable_read_denied "" "$a" "BEGIN ISOLATION LEVEL REPEATABLE READ; SELECT $v; COMMIT"
# Each parent may have one open request. Another child, so that nothing above moves.
p9=00000000-0000-0000-0000-000000000019
pair=00000000-0000-0000-0000-000000000909
sql "$admin" -c "INSERT INTO family.profiles VALUES('$h1','$p9'); INSERT INTO family.grants(household_id,login,scope_id,class,action,starts_at,expires_at) SELECT '$h1',l,'$p9','schedule',x,'2000-01-01 UTC','2100-01-01 UTC' FROM unnest(ARRAY['$a','$b']) l,unnest(ARRAY['read','write']) x; INSERT INTO family.parenting_plans(household_id,id,child,parent_a,parent_b,anchor,pattern) VALUES('$h1','$pair','$p9','$a','$b','$day0','A')"
ask() { printf "SELECT family.parenting_propose('%s','%s',%s,'%s'::date+%s,'%s'::date+%s,'B')" "$h1" "$pair" "$1" "$day0" "$2" "$day0" "$3"; }
settle() { printf "SELECT family.parenting_resolve('%s','%s',%s,%s,'%s')" "$h1" "$pair" "$1" "$2" "$3"; }
both="SELECT string_agg(concat_ws(':',q->>'sequence',q->>'proposer',q->>'state',q->>'base_revision'),' ') FROM jsonb_array_elements(family.parenting_view('$h1','$pair','$day0','$day0')->'requests') q"
slots_of() { printf "SELECT string_agg(d->>'slot','' ORDER BY d->>'day') FROM jsonb_array_elements(family.parenting_view('%s','%s','%s'::date+%s,'%s'::date+%s)->'days') d" "$h1" "$pair" "$day0" "$1" "$day0" "$2"; }
check pair_no_requests "" "$a" "$both"
check pair_first 1 "$a" "$(ask 1 4 5)"
check pair_second_of_same_parent_denied "" "$a" "$(ask 1 8 9)"
check pair_second_of_other_parent 2 "$b" "$(ask 1 3 4)"
check pair_both_open '2:B:pending:1 1:A:pending:1' "$a" "$both"
check pair_both_change_nothing AAAA "$b" "$(slots_of 2 5)"
check pair_no_self_accept "" "$b" "$(settle 1 2 accepted)"
check pair_accept_same_day 2 "$a" "$(settle 1 2 accepted)"
check pair_other_ended '2:B:accepted:1 1:A:superseded:1' "$b" "$both"
check pair_only_accepted_days ABBA "$a" "$(slots_of 2 5)"
check pair_ended_not_acceptable "" "$b" "$(settle 2 1 accepted)"
check pair_ended_receipt 'superseded|1|t' "$a" "SELECT x->>'state',x->>'agreed_revision',x->'resolver'='null'::jsonb FROM family.parenting_receipt('$h1','$pair',1) x"
check pair_third 3 "$a" "$(ask 2 8 9)"
check pair_fourth 4 "$b" "$(ask 2 11 12)"
check pair_accept_other_days 3 "$b" "$(settle 2 3 accepted)"
check pair_other_moved '4:B:pending:3 3:A:accepted:2' "$a" "$both"
check pair_moved_receipt_hidden "" "$a" "SELECT family.parenting_receipt('$h1','$pair',4)"
check pair_answer_for_older_plan_denied "" "$a" "$(settle 2 4 accepted)"
check pair_accept_moved 4 "$a" "$(settle 3 4 accepted)"
check pair_all_agreed_days BBABBA "$b" "$(slots_of 8 13)"
check pair_fifth 5 "$a" "$(ask 4 15 16)"
check pair_sixth 6 "$b" "$(ask 4 16 17)"
check pair_decline 4 "$a" "$(settle 4 6 declined)"
check pair_no_keeps_other '6:B:declined:4 5:A:pending:4' "$b" "$both"
# The last possible revision ends what is still open instead of failing.
sql "$admin" -c "UPDATE family.parenting_plans SET revision=128 WHERE id='$pair'; UPDATE family.parenting_proposals SET base_revision=128 WHERE plan_id='$pair' AND state='pending'"
check pair_seventh 7 "$b" "$(ask 128 20 21)"
check pair_last_revision 129 "$a" "$(settle 128 7 accepted)"
check pair_full_plan_ends_other '7:B:accepted:128 5:A:superseded:128' "$a" "$both"
check pair_one_open_row 23505 "$admin" "DO \$\$ BEGIN INSERT INTO family.parenting_proposals(household_id,plan_id,sequence,base_revision,proposer,first_day,last_day,slot,opened_at) SELECT '$h1','$pair',n,1,'$a',CURRENT_DATE+40,CURRENT_DATE+40,'B',clock_timestamp() FROM generate_series(8,9) n; EXCEPTION WHEN unique_violation THEN PERFORM set_config('fixture.state',SQLSTATE,false); END \$\$; SELECT current_setting('fixture.state')"
# Epoch and version stamps, and the caller-held witness precondition.
ver() { sql "$admin" -c "SELECT authority_version FROM family.parenting_plans WHERE id='$plan'"; }
v0="$(ver)"
check stamp_calendar "9|$v0" "$a" "SELECT $v->>'epoch',$v->>'authority_version'"
check stamp_receipt "9|$v0" "$b" "SELECT x->>'epoch',x->>'authority_version' FROM (SELECT family.parenting_receipt('$h1','$plan',1) x) q"
pw="'$h1','$plan',2,'$day0'::date+8,'$day0'::date+9,'B'"
check witness_older_epoch_denied "" "$a" "SELECT family.parenting_propose($pw,8,$v0)"
check witness_newer_epoch_denied "" "$a" "SELECT family.parenting_propose($pw,10,1)"
check witness_ahead_of_database_denied "" "$a" "SELECT family.parenting_propose($pw,9,$v0+1)"
check witness_half_missing_denied "" "$a" "SELECT family.parenting_propose($pw,9,NULL)"
check witness_version_unchanged "$v0" "$admin" "SELECT authority_version FROM family.parenting_plans WHERE id='$plan'"
check witness_current_propose 5 "$a" "SELECT family.parenting_propose($pw,9,$v0)"
check witness_propose_raises_version "$((v0+1))" "$admin" "SELECT authority_version FROM family.parenting_plans WHERE id='$plan'"
check witness_resolve_ahead_denied "" "$b" "SELECT family.parenting_resolve('$h1','$plan',2,5,'declined',9,$v0+2)"
check witness_older_version_resolve 2 "$b" "SELECT family.parenting_resolve('$h1','$plan',2,5,'declined',9,$v0)"
check witness_resolve_raises_version "$((v0+2))" "$admin" "SELECT authority_version FROM family.parenting_plans WHERE id='$plan'"
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE household_id='$h1' AND login='$a' AND scope_id='$p2' AND class='schedule' AND action='write'; UPDATE family.grants SET revoked=false WHERE household_id='$h1' AND login='$a' AND scope_id='$p2' AND class='schedule' AND action='write'"
check stamp_ignores_other_child "$((v0+2))" "$b" "SELECT $v->>'authority_version'"

# Durable clock. Moving the watermark ahead is what a server clock that later
# moves back looks like. Every path must refuse, and none may lower it.
check clock_advanced_by_decision t "$admin" "SELECT observed_at BETWEEN clock_timestamp()-interval '5 minutes' AND clock_timestamp() FROM family.households WHERE id='$h1'"
check clock_heartbeat t "$admin" 'SELECT family.observe_clock()'
denied clock_heartbeat_runtime_denied "$a" 'SELECT family.observe_clock()' 42501
# The heartbeat compares itself with the witness outside the database.
now_epoch="$(sql "$admin" -c 'SELECT family.current_epoch()')"
micros() { sql "$admin" -c "SELECT (extract(epoch FROM $1)*1000000)::bigint FROM family.lineage"; }
verdict() { printf "SELECT verdict FROM family.heartbeat(%s,%s)" "$1" "$2"; }
check beat_sound "sound|$now_epoch" "$beat" "SELECT verdict,beat_epoch FROM family.heartbeat($now_epoch,0)"
last="$(micros beat_at)"
check beat_covers_every_household 0 "$admin" "SELECT count(*) FROM family.households x,family.lineage l WHERE x.observed_at<l.started_at OR x.observed_at>l.beat_at"
next="$(sql "$beat" -c "SELECT beat_micros FROM family.heartbeat($now_epoch,$last)")"
[[ "$next" -gt "$last" ]] || { echo 'FAIL beat_exact_witness' >&2; exit 1; }; count=$((count+1)); echo 'PASS beat_exact_witness'
check beat_answer_is_what_is_kept "$next" "$admin" "SELECT (extract(epoch FROM beat_at)*1000000)::bigint FROM family.lineage"
check beat_one_microsecond_lost rolled_back "$beat" "$(verdict "$now_epoch" $((next+1)))"
check beat_epoch_lost rolled_back "$beat" "$(verdict $((now_epoch+1)) 0)"
check beat_refusal_says_nothing_else t "$beat" "SELECT beat_epoch IS NULL AND beat_micros IS NULL FROM family.heartbeat($((now_epoch+1)),0)"
check beat_refusal_changes_nothing "$next" "$admin" "SELECT (extract(epoch FROM beat_at)*1000000)::bigint FROM family.lineage"
denied beat_witness_required "$beat" "$(verdict NULL 0)" 22023
denied beat_witness_time_required "$beat" "$(verdict 1 NULL)" 22023
denied beat_witness_epoch_range "$beat" "$(verdict 0 0)" 22023
denied beat_witness_time_range "$beat" "$(verdict 1 9007199254740992)" 22023
denied beat_isolation "$beat" "BEGIN ISOLATION LEVEL REPEATABLE READ; $(verdict 1 0)" 25000
denied beat_runtime_denied "$a" "$(verdict 1 0)" 42501
denied beat_login_no_records "$beat" 'SELECT count(*) FROM family.records' 42501
denied beat_login_no_lineage "$beat" 'SELECT * FROM family.lineage' 42501
denied beat_login_no_operator "$beat" "SELECT family.begin_epoch(1,'2026-01-01 UTC')" 42501
denied beat_login_no_confirmation "$beat" "SELECT family.confirm_grants('$h1','$a')" 42501
sql "$admin" -c "UPDATE family.lineage SET beat_at=clock_timestamp()+interval '1 hour'"
check beat_clock_behind_last_beat clock "$beat" "$(verdict "$now_epoch" 0)"
sql "$admin" -c "UPDATE family.lineage SET beat_at=clock_timestamp()"
denied clock_private_advance "$a" "SELECT family.advance_clock('$h1')" 42501
denied clock_private_lineage "$a" 'SELECT * FROM family.lineage' 42501
sql "$admin" -c "UPDATE family.households SET observed_at=clock_timestamp()+interval '1 hour' WHERE id='$h1'"
mark="$(sql "$admin" -c "SELECT observed_at FROM family.households WHERE id='$h1'")"
check clock_back_records_denied 0 "$a" 'SELECT count(*) FROM family.records'
check clock_back_patch_denied "" "$a" "SELECT family.patch_record('$h1','$r2',2,true,'Denied',false,NULL)"
check clock_back_create_denied "" "$a" "SELECT family.create_record('$h1','note','child',ARRAY['$p2'::uuid],'Denied',NULL)"
check clock_back_calendar_denied "" "$a" "SELECT $v"
check clock_back_receipt_denied "" "$b" "SELECT family.parenting_receipt('$h1','$plan',1)"
check clock_back_propose_denied "" "$a" "SELECT family.parenting_propose($pw)"
check clock_back_offer_denied "" "$a" "SELECT family.offer_pass('$h1','$b',ARRAY['$p2'::uuid],ARRAY['schedule'],ARRAY[true],60,3600,true)"
check clock_back_heartbeat_reports f "$admin" 'SELECT family.observe_clock()'
check clock_back_beat_reports clock "$beat" "$(verdict "$now_epoch" 0)"
denied clock_back_confirmation "$admin" "SELECT family.confirm_grants('$h1','$a')" 55000
check clock_back_other_household_unaffected t "$c" 'SELECT count(*)>0 FROM family.records'
check clock_watermark_kept "$mark" "$admin" "SELECT observed_at FROM family.households WHERE id='$h1'"
sql "$admin" -c "UPDATE family.households SET observed_at=clock_timestamp() WHERE id='$h1'"
check clock_recovered 2 "$a" "SELECT $v->>'revision'"
# A denied request still advances the watermark, so a late attempt is remembered.
before="$(sql "$admin" -c "SELECT observed_at FROM family.households WHERE id='$h1'")"
check clock_denied_request "" "$a" "SELECT family.parenting_propose('$h1','$plan',1,'$day0'::date+8,'$day0'::date+9,'B')"
check clock_denied_request_remembered t "$admin" "SELECT observed_at>'$before'::timestamptz FROM family.households WHERE id='$h1'"
check clock_stranger_request "" "$c" "SELECT family.parenting_propose('$h1','$plan',2,'$day0'::date+8,'$day0'::date+9,'B')"
# One client message, two statements: a decision and then a read. No false denial.
check clock_same_message 2 "$a" "DO \$\$ BEGIN PERFORM family.parenting_propose('$h1','$plan',1,CURRENT_DATE+8,CURRENT_DATE+9,'B'); END \$\$; SELECT $v->>'revision'"

# A pending request at backup time must not be acceptable after the restore.
check parent_pending_before_backup 6 "$a" "SELECT family.parenting_propose($pw)"
# A real logical dump/restore retains schedule and terminal receipts.
docker exec "$cid" createdb -U postgres family_parenting_restore
docker exec "$cid" pg_dump -U postgres "$db" | docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -q -U postgres -d family_parenting_restore >/dev/null
db=family_parenting_restore
restored_locked parent_restored
check parent_restored_calendar_locked "" "$a" "SELECT $v"
check parent_restored_receipt_locked "" "$b" "SELECT family.parenting_receipt('$h1','$plan',1)"
check parent_restored_accept_locked "" "$b" "SELECT family.parenting_resolve('$h1','$plan',2,6,'accepted')"
check parent_restored_heartbeat_reports f "$admin" 'SELECT family.observe_clock()'
check parent_restored_beat_reports lineage "$beat" "$(verdict 1 0)"
check parent_restored_epoch 10 "$admin" "SELECT family.begin_epoch(9,'2026-01-01 UTC')"
check parent_restored_pending_withdrawn_at_once cancelled "$admin" "SELECT state FROM family.parenting_proposals WHERE plan_id='$plan' AND sequence=6"
check parent_restored_beat_sound "sound|10" "$beat" "SELECT verdict,beat_epoch FROM family.heartbeat(9,$next)"
check parent_restored_unconfirmed_hidden "" "$b" "SELECT $v"
confirm_all
check parent_restored_pending_cancelled cancelled "$b" "SELECT $v #>>'{requests,0,state}'"
sql "$admin" -c "INSERT INTO family.sharing_step_up VALUES ('$h1','$a',clock_timestamp()),('$h1','$b',clock_timestamp())"
check parent_restored_pending_not_acceptable "" "$b" "SELECT family.parenting_resolve('$h1','$plan',2,6,'accepted')"
check parent_restored_old_witness_denied "" "$a" "SELECT family.parenting_propose($pw,9,1)"
check parent_restored_revision 2 "$b" "SELECT $v->>'revision'"
check parent_restored_slot B "$a" "SELECT $v #>>'{days,0,slot}'"
check parent_restored_receipt withdrawn "$b" "SELECT family.parenting_receipt('$h1','$plan',4)->>'state'"
check parent_restored_replay_denied "" "$b" "SELECT family.parenting_resolve('$h1','$plan',2,3,'accepted')"
check parent_restored_older_receipt accepted "$a" "SELECT family.parenting_receipt('$h1','$plan',1)->>'state'"
check parent_restored_cancelled_receipt cancelled "$b" "SELECT family.parenting_receipt('$h1','$plan',3)->>'state'"
check parent_restored_declined_receipt declined "$b" "SELECT family.parenting_receipt('$h1','$plan',2)->>'state'"
check parent_restored_boundary_change true "$b" "SELECT $v #>>'{days,0,assignment_changed}'"
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE household_id='$h1' AND login='$b' AND scope_id='$p1' AND class='schedule' AND action='read'"
check parent_revoked_receipt_hidden "" "$b" "SELECT family.parenting_receipt('$h1','$plan',1)"
check parent_revoked_peer_receipt_preserved accepted "$a" "SELECT family.parenting_receipt('$h1','$plan',1)->>'state'"

# Copy of a live database inside the same cluster: another database identity.
sql "$admin" -c 'SELECT 1' >/dev/null
docker exec "$cid" createdb -U postgres -T family_parenting_restore family_template_copy
db=family_template_copy
restored_locked template_copy
check template_copy_calendar_locked "" "$a" "SELECT $v"
db=family_parenting_restore

# Physical copies of the whole cluster, started beside the original. The storage
# is small, so drop finished databases and keep one copy at a time.
for finished in family_fixture family_restore family_pass_restore family_template_copy; do docker exec "$cid" dropdb -U postgres "$finished"; done
physical() { docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -Atq -p 5433 -U "$1" -d "$db" -c "$2"; }
physical_check() { local actual; actual="$(physical "$3" "$4")"; [[ "$actual" == "$2" ]] || { printf 'FAIL %s: expected %s got %s\n' "$1" "$2" "$actual" >&2; exit 1; }; count=$((count+1)); printf 'PASS %s\n' "$1"; }
start_copy() { docker exec -u postgres "$cid" sh -c 'pg_ctl -D "$1" -w -t 60 -l "$1.log" -o "-p 5433 -c listen_addresses= -c shared_buffers=16MB -c log_statement=none" start >/dev/null' sh "$1" || { docker exec "$cid" tail -n 20 "$1.log" >&2; exit 1; }; }
stop_copy() { docker exec -u postgres "$cid" sh -c 'pg_ctl -D "$1" -w -m immediate stop >/dev/null; rm -rf "$1" "$1.log"' sh "$1"; }
copy=/var/lib/postgresql/family-physical-copy
base_copy() { docker exec -u postgres "$cid" pg_basebackup -U postgres -D "$1" -c fast -X stream; }
# Point-in-time recovery ends on a new timeline, which the database notices.
base_copy "$copy-pitr"
docker exec -u postgres "$cid" sh -c 'touch "$1/recovery.signal"; printf "restore_command = '"'"'false'"'"'\n" >> "$1/postgresql.auto.conf"' sh "$copy-pitr"
start_copy "$copy-pitr"
for i in $(seq 1 60); do [[ "$(physical "$admin" 'SELECT pg_is_in_recovery()')" == f ]] && break; sleep 0.5; done
physical_check recovery_lineage_not_current f "$admin" 'SELECT family.lineage_current()'
physical_check recovery_records_locked 0 "$a" 'SELECT count(*) FROM family.records'
physical_check recovery_calendar_locked "" "$a" "SELECT $v"
physical_check recovery_new_epoch 11 "$admin" "SELECT family.begin_epoch(10,'2026-01-01 UTC')"
stop_copy "$copy-pitr"
base_copy "$copy"
stale="$(sql "$admin" -c "SELECT authority_version FROM family.parenting_plans WHERE id='$plan'")"
# Access is withdrawn after the copy was made. The copy cannot know that, and a
# plain start keeps the same timeline. Only the outside witness can tell.
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE household_id='$h1' AND login='$a' AND scope_id='$p1' AND class='schedule' AND action='write'"
now_version="$(sql "$admin" -c "SELECT authority_version FROM family.parenting_plans WHERE id='$plan'")"
[[ "$now_version" -gt "$stale" ]] || { echo 'FAIL withdrawal version'; exit 1; }
last="$(sql "$beat" -c "SELECT beat_micros FROM family.heartbeat(10,0)")"
start_copy "$copy"
physical_check snapshot_rollback_not_visible_inside t "$admin" 'SELECT family.lineage_current()'
physical_check snapshot_rollback_shown_by_version "$stale" "$a" "SELECT $v->>'authority_version'"
physical_check snapshot_rollback_denied_by_witness "" "$a" "SELECT family.parenting_propose($pw,10,$now_version)"
physical_check snapshot_rollback_reported_by_beat rolled_back "$beat" "$(verdict 10 "$last")"
stop_copy "$copy"
# A dump restored on a new server: even with the same database number and the
# same timeline, the cluster itself is another one.
oid="$(sql "$admin" -c 'SELECT oid FROM pg_database WHERE datname=current_database()')"
docker exec -u postgres "$cid" sh -c 'initdb -D "$1" -A trust >/dev/null' sh "$copy-new"
start_copy "$copy-new"
docker exec "$cid" sh -c 'pg_dumpall -U postgres --roles-only | grep -v "ROLE postgres" | psql -X -v ON_ERROR_STOP=1 -q -p 5433 -U postgres -d postgres' >/dev/null
docker exec "$cid" psql -X -v ON_ERROR_STOP=1 -q -p 5433 -U postgres -d postgres -c "CREATE DATABASE $db OID = $oid"
docker exec "$cid" sh -c 'pg_dump -U postgres "$1" | psql -X -v ON_ERROR_STOP=1 -q -p 5433 -U postgres -d "$1"' sh "$db" >/dev/null
physical_check new_server_same_database_number "$oid|00000001" "$admin" 'SELECT database_oid,timeline FROM family.server_lineage()'
physical_check new_server_lineage_not_current f "$admin" 'SELECT family.lineage_current()'
physical_check new_server_records_locked 0 "$c" 'SELECT count(*) FROM family.records'
stop_copy "$copy-new"

printf 'Verified %s PostgreSQL contract checks\n' "$count"
