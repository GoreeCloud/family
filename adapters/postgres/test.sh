#!/usr/bin/env bash
# Synthetic only. Starts a throwaway PostgreSQL 18 without a network, reachable
# through a local socket with password proof, and runs the given command, by
# default the live adapter tests. Tests can ask for a second server, a physical
# copy of the first, and have it stopped, set back or restored. Everything is
# removed afterwards.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
storage="$here/../../storage/postgres"
image="${FAMILY_POSTGRES_IMAGE:?Set FAMILY_POSTGRES_IMAGE to a locally inspected immutable image ID}"
[[ "$image" =~ ^sha256:[0-9a-f]{64}$ ]] || { echo 'Use a local immutable image ID' >&2; exit 2; }
docker image inspect "$image" >/dev/null
(( $# )) || set -- cargo test --locked --offline --test live --test recovery -- --ignored --test-threads=1
umask 077
work="$(mktemp -d)"
cid=""
helper=""
cleanup() {
  if [[ -n "$helper" ]]; then kill "$helper" 2>/dev/null || true; wait "$helper" 2>/dev/null || true; fi
  # A normal stop lets both servers remove their own socket files.
  if [[ -n "$helper" ]]; then second_server stop >/dev/null 2>&1 </dev/null || true; fi
  if [[ -n "$cid" ]]; then docker stop -t 15 "$cid" >/dev/null || true; docker rm -f "$cid" >/dev/null 2>&1 || true; fi
  rm -f "$work/env" "$work/control/"{draft,request,answer,answer.next,log}; rmdir "$work/sockets" "$work/control" "$work" || echo "Left over: $work" >&2
}
trap cleanup EXIT
mkdir "$work/sockets" "$work/control"
# Random for each run. They protect nothing real, and never appear in output.
admin_password="$(openssl rand -hex 24)"; password="$(openssl rand -hex 24)"
printf 'POSTGRES_PASSWORD=%s\nPOSTGRES_INITDB_ARGS=--auth-local=scram-sha-256 --auth-host=scram-sha-256\n' "$admin_password" > "$work/env"
cid="$(docker run -d --name "family-pg-adapter-$(date +%s)-$$" --pull never --network none --memory 1500m --cpus 2 --pids-limit 128 \
  --tmpfs /var/lib/postgresql:rw,nosuid,nodev,size=900m --mount "type=bind,source=$work/sockets,target=/var/run/postgresql" \
  --env-file "$work/env" "$image" -c listen_addresses='' -c log_statement=none)"
sql() { docker exec -i -e PGPASSWORD="$admin_password" "$cid" psql -X -v ON_ERROR_STOP=1 -Atq -U postgres "$@"; }
ready=0
for _ in $(seq 1 60); do
  # The image first starts a temporary server; only the final one is process 1.
  if [[ "$(docker exec "$cid" cat /proc/1/comm)" == postgres ]] && sql -c 'SELECT 1' >/dev/null 2>&1; then ready=1; break; fi
  sleep 1
done
[[ "$ready" == 1 ]] || { echo 'FAIL server start' >&2; docker logs --tail 20 "$cid" >&2; exit 1; }
sql -c 'SELECT version()'
{
  echo 'CREATE ROLE family_fixture_schema_owner NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;'
  for role in family_fixture_owner_a family_fixture_child_a family_fixture_owner_b family_fixture_clock; do
    printf "CREATE ROLE %s LOGIN PASSWORD '%s' NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOBYPASSRLS;\n" "$role" "$password"
  done
  echo 'CREATE DATABASE family_fixture OWNER family_fixture_schema_owner;'
  echo 'CREATE DATABASE family_trusting;'
} | sql
sql -d family_fixture < "$storage/schema.sql"
sql -d family_fixture < "$storage/seed.sql"
# One database that wrongly trusts everybody, to prove that Family refuses it.
docker exec "$cid" sh -c 'f="$(ls /var/lib/postgresql/*/docker/pg_hba.conf /var/lib/postgresql/data/pg_hba.conf 2>/dev/null | head -n 1)"; printf "local family_trusting all trust\n" | cat - "$f" > /tmp/hba && cat /tmp/hba > "$f"'
sql -c 'SELECT pg_reload_conf()' >/dev/null
# The second server. It has the same identity as the first, like a machine that
# was set back to an older snapshot of its disk.
second=/var/lib/postgresql/family-second
inside() { docker exec -i -u postgres -e PGPASSWORD="$admin_password" "$cid" bash -euo pipefail -c "$1" bash "$second"; }
up='pg_ctl -D "$1" -w -t 60 -l "$1.log" -o "-p 5433 -c listen_addresses= -c shared_buffers=16MB -c log_statement=none" start >/dev/null'
down='if [ -d "$1" ] && pg_ctl -D "$1" status >/dev/null; then pg_ctl -D "$1" -w -m fast stop >/dev/null; fi'
second_server() {
  case "$1" in
    start) inside "$down; rm -rf \"\$1\" \"\$1.kept\" \"\$1.dump\"; pg_basebackup -U postgres -D \"\$1\" -c fast -X stream; $up" ;;
    keep) inside "$down; rm -rf \"\$1.kept\"; cp -a \"\$1\" \"\$1.kept\"; $up" ;;
    revert) inside "$down; rm -rf \"\$1\"; cp -a \"\$1.kept\" \"\$1\"; $up" ;;
    stop) inside "$down" ;;
    continue) inside "$up" ;;
    dump) inside 'pg_dump -p 5433 -U postgres -f "$1.dump" family_fixture' ;;
    restore) inside 'dropdb --force -p 5433 -U postgres family_fixture; createdb -p 5433 -U postgres -O family_fixture_schema_owner family_fixture; psql -X -v ON_ERROR_STOP=1 -q -p 5433 -U postgres -d family_fixture -f "$1.dump" >/dev/null' ;;
    *) return 2 ;;
  esac
}
serve() {
  local action said
  while sleep 0.1; do
    [[ -e "$work/control/request" ]] || continue
    action="$(<"$work/control/request")"; rm -f "$work/control/request"
    if second_server "$action" >"$work/control/log" 2>&1 </dev/null; then said=ok; else said=failed; echo "Second server, $action:" >&2; tail -n 20 "$work/control/log" >&2; fi
    echo "$said" > "$work/control/answer.next"; mv "$work/control/answer.next" "$work/control/answer"
  done
}
serve & helper=$!
cd "$here"
FAMILY_PG_CONTROL="$work/control" FAMILY_PG_SOCKETS="$work/sockets" FAMILY_PG_PASSWORD="$password" FAMILY_PG_ADMIN_PASSWORD="$admin_password" "$@"
