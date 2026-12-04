#!/usr/bin/env bash
# Restore a custom dump into an empty database and fail if ledger invariants return rows.
set -euo pipefail

dump="${1:?dump path required}"
url="${PG_URL:-${DATABASE_URL:?PG_URL or DATABASE_URL is required}}"
root="${url%/*}"
name="exchange_drill_$$"
drill_url="${root}/${name}"

cleanup() {
  psql "$root/postgres" -v ON_ERROR_STOP=1 -c "DROP DATABASE IF EXISTS ${name}" >/dev/null || true
}
trap cleanup EXIT

psql "$root/postgres" -v ON_ERROR_STOP=1 -c "CREATE DATABASE ${name}"
pg_restore --dbname="$drill_url" --no-owner --no-acl "$dump"

rows="$(psql "$drill_url" -v ON_ERROR_STOP=1 -At -f "$(dirname "$0")/ledger_invariants.sql")"
if [[ -n "${rows//[[:space:]]/}" ]]; then
  echo "ledger invariant violations:" >&2
  echo "$rows" >&2
  exit 1
fi
echo "restore drill passed for ${name}"
