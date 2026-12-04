#!/usr/bin/env bash
# Custom-format dump of the exchange database. The path is the first argument.
set -euo pipefail

dest="${1:?dump path required}"
url="${PG_URL:-${DATABASE_URL:?PG_URL or DATABASE_URL is required}}"
pg_dump --format=custom --file="$dest" --no-owner --no-acl "$url"
echo "wrote $dest"
