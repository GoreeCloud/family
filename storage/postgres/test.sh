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
cid="$(docker run -d --rm --name "$name" --pull never --network none --memory 512m --cpus 1 --pids-limit 128 --tmpfs /var/lib/postgresql:rw,nosuid,nodev,size=256m -e POSTGRES_HOST_AUTH_METHOD=trust "$image" -c listen_addresses='' -c log_statement=none)"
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
sql() { docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -Atq -U "$1" -d "$db" "${@:2}"; }
docker exec "$cid" psql -X -v ON_ERROR_STOP=1 -U postgres -q -c "CREATE ROLE family_fixture_schema_owner NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $a LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $b LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $c LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;"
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

printf 'Verified %s PostgreSQL contract checks\n' "$count"
