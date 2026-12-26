#!/usr/bin/env bash
# Synthetic only. Starts a throwaway PostgreSQL 18 without a network, reachable
# through a local socket with password proof, and runs the given command, by
# default the live adapter tests. Everything is removed afterwards.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
storage="$here/../../storage/postgres"
image="${FAMILY_POSTGRES_IMAGE:?Set FAMILY_POSTGRES_IMAGE to a locally inspected immutable image ID}"
[[ "$image" =~ ^sha256:[0-9a-f]{64}$ ]] || { echo 'Use a local immutable image ID' >&2; exit 2; }
docker image inspect "$image" >/dev/null
(( $# )) || set -- cargo test --locked --offline --test live -- --ignored --test-threads=1
umask 077
work="$(mktemp -d)"
cid=""
cleanup() {
  # A normal stop lets the server remove its own socket files.
  if [[ -n "$cid" ]]; then docker stop -t 15 "$cid" >/dev/null || true; docker rm -f "$cid" >/dev/null 2>&1 || true; fi
  rm -f "$work/env"; rmdir "$work/sockets" "$work" || echo "Left over: $work" >&2
}
trap cleanup EXIT
mkdir "$work/sockets"
# Random for each run. They protect nothing real, and never appear in output.
admin_password="$(openssl rand -hex 24)"; password="$(openssl rand -hex 24)"
printf 'POSTGRES_PASSWORD=%s\nPOSTGRES_INITDB_ARGS=--auth-local=scram-sha-256 --auth-host=scram-sha-256\n' "$admin_password" > "$work/env"
cid="$(docker run -d --name "family-pg-adapter-$(date +%s)-$$" --pull never --network none --memory 1g --cpus 2 --pids-limit 128 \
  --tmpfs /var/lib/postgresql:rw,nosuid,nodev,size=512m --mount "type=bind,source=$work/sockets,target=/var/run/postgresql" \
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
  for role in family_fixture_owner_a family_fixture_child_a family_fixture_owner_b; do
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
cd "$here"
FAMILY_PG_SOCKETS="$work/sockets" FAMILY_PG_PASSWORD="$password" FAMILY_PG_ADMIN_PASSWORD="$admin_password" "$@"
