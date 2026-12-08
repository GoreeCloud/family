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
  rm -f "$work/a" "$work/b"; rmdir "$work"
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
docker exec "$cid" psql -X -v ON_ERROR_STOP=1 -U postgres -q -c "CREATE ROLE $a LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $b LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS; CREATE ROLE $c LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;"
docker exec "$cid" createdb -U postgres "$db"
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
check empty_child_scope_denied 0 "$a" "SELECT count(*) FROM family.records WHERE id='$r5'"
check child_association_filtered 1 "$b" 'SELECT count(*) FROM family.record_children'
check related_hidden 0 "$b" 'SELECT count(*) FROM family.links'
check owner_link_visible 1 "$a" 'SELECT count(*) FROM family.links'
denied direct_update_forbidden "$a" "UPDATE family.records SET title='Blocked'" 42501
denied grant_table_private "$b" 'SELECT * FROM family.grants' 42501
denied cross_household_child_fk "$admin" "INSERT INTO family.record_children(household_id,record_id,profile_id) VALUES ('$h1','$r1','$p3')" 23503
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
# Revoke and expire grants as fixture administrator; current reads must change.
sql "$admin" -c "UPDATE family.grants SET revoked=true WHERE login='$b'"
check revoked_visibility 0 "$b" 'SELECT count(*) FROM family.records'
sql "$admin" -c "UPDATE family.grants SET revoked=false,expires_at='2001-01-01 UTC' WHERE login='$b'"
check expired_visibility 0 "$b" 'SELECT count(*) FROM family.records'
# Independent logical restore to a second empty database, same isolated cluster/roles.
docker exec "$cid" createdb -U postgres family_restore
docker exec "$cid" pg_dump -U postgres "$db" | docker exec -i "$cid" psql -X -v ON_ERROR_STOP=1 -q -U postgres -d family_restore >/dev/null
before="$(sql "$a" -c 'SELECT household_id,id,title,revision FROM family.records ORDER BY id')"
db=family_restore
check restored_records "$before" "$a" 'SELECT household_id,id,title,revision FROM family.records ORDER BY id'
check restored_permissions 0 "$b" 'SELECT count(*) FROM family.records'
check restored_links 1 "$a" 'SELECT count(*) FROM family.links'
printf 'Verified %s PostgreSQL contract checks\n' "$count"
