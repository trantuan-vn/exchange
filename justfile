default:
  just --list

backend:
  cd apps/backend && cargo run --features test-tools

frontend:
  just types
  bun run dev

bots:
  cd apps/bots && cargo run

compose:
  docker compose up --build

# ================================

db:
  #!/usr/bin/env bash
  set -euo pipefail
  echo "Starting Vault, PostgreSQL, and ClickHouse..."
  mkdir -p data/vault data/kyc
  docker compose up -d --wait vault
  docker compose up -d --wait postgres clickhouse
  echo "Running migrations..."
  just db-migrate
  echo "Initializing exchange..."
  just db-init
  echo "Database is ready."

db-run:
  #!/usr/bin/env bash
  set -euo pipefail
  mkdir -p data/vault data/kyc
  docker compose up -d --wait vault
  docker compose up -d --wait postgres clickhouse

db-stop:
  @docker compose down
  @echo "✅ Databases stopped (data preserved)"

db-init:
  #!/usr/bin/env bash
  set -euo pipefail
  # Prefer Rust 1.90 when installed; fall back to the default toolchain.
  cargo_bin=(cargo)
  if cargo +1.90.0 -V >/dev/null 2>&1; then
    cargo_bin=(cargo +1.90.0)
  fi
  cd apps/backend
  # Host init reads CARGO_MANIFEST_DIR/config.toml; venue vn needs config.vn.toml.
  if [ "${VENUE_ID:-}" = "vn" ] || grep -Eq '^VENUE_ID=vn[[:space:]]*$' ../../.env 2>/dev/null; then
    cp config.toml /tmp/exchange-config.toml.bak
    cp config.vn.toml config.toml
    set +e
    "${cargo_bin[@]}" run --bin init_exchange
    init_rc=$?
    set -e
    mv /tmp/exchange-config.toml.bak config.toml
    exit "$init_rc"
  fi
  "${cargo_bin[@]}" run --bin init_exchange

db-migrate:
  #!/usr/bin/env bash
  set -euo pipefail
  eval "$(python3 scripts/vault_env.py)"
  (
    cd apps/backend/src/db/pg
    cargo sqlx migrate run --database-url "$PG_URL"
  )
  # Prefer the ClickHouse container so hosts without clickhouse-client still migrate.
  if docker compose ps --status running --services 2>/dev/null | grep -qx clickhouse; then
    docker exec -i exchange-clickhouse clickhouse-client --user "$CH_USER" --password "$CH_PASSWORD" --multiquery < apps/backend/src/db/ch/schema.sql
  else
    clickhouse-client --user "$CH_USER" --password "$CH_PASSWORD" --multiquery < apps/backend/src/db/ch/schema.sql
  fi

db-reset:
  #!/usr/bin/env bash
  set -euo pipefail
  echo "Resetting databases. Vault data under data/vault is kept so the new volumes use the same generated passwords."
  echo "A volume created before secret bootstrapping will not accept the new password; this reset recreates it."
  docker compose down -v
  # Vault must write pg_password / clickhouse.env before those bind mounts exist as files.
  mkdir -p data/vault data/kyc
  docker compose up -d --wait vault
  docker compose up -d --wait postgres clickhouse
  just db-migrate
  just db-init

db-prepare:
  #!/usr/bin/env bash
  set -euo pipefail
  eval "$(python3 scripts/vault_env.py)"
  cd apps/backend && cargo sqlx prepare --database-url "$PG_URL"

# ================================

install:
  bun install
  cd packages/sdk-python && uv sync

build:
  bun run build:sdk
  cargo build --workspace

test:
  cargo test --workspace

bench:
  cd apps/backend && cargo bench
  open target/criterion/report/index.html

# ================================

procedures-check:
  cd apps/backend && cargo run --bin procedures_check

types:
  cd apps/backend && cargo run --bin generate_openapi
  cd apps/backend && cargo run --bin generate_websocket_schema
  bun --filter @exchange/sdk generate
  just types-python
  just fmt

types-python:
  #!/usr/bin/env bash
  cd packages/sdk-python && \
  mkdir -p exchange_sdk/generated && \
  uv run --with datamodel-code-generator[http] datamodel-codegen \
    --input ../../packages/shared/websocket.json \
    --input-file-type jsonschema \
    --output exchange_sdk/generated/websocket.py \
    --output-model-type pydantic_v2.BaseModel \
    --use-union-operator \
    --field-constraints \
    --use-standard-collections \
    --target-python-version 3.10 \
    --disable-timestamp && \
  echo "# Generated WebSocket types" > exchange_sdk/generated/__init__.py && \
  echo "from .websocket import *" >> exchange_sdk/generated/__init__.py

fmt:
  bun run format
  cargo fmt --all

# Dump a quiet server, restore into an empty database, and fail if the ledger drifted.
drill-restore dump_path:
  ./scripts/postgres/backup.sh {{dump_path}}
  ./scripts/postgres/restore_drill.sh {{dump_path}}

# Restore Vault and MPC config only. No shares, no unseal, no Turnkey.
drill-onshore:
  ./scripts/assurance/drill_onshore.sh

lint:
  bun run lint
  cargo clippy --workspace --all-targets

typecheck:
  bun run typecheck

clean:
  bun run clean
  cargo clean

ci:
  just install
  just types
  just fmt
  just lint
  just db-prepare

sort:
  cargo sort -g -w

