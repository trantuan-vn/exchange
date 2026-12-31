default:
  just --list

backend:
  cd apps/backend && cargo run --features test-tools

# Publish an existing Cloudflare hostname to the OCI demo or prod cluster through Tunnel.
bind-domain cluster domain="":
  ./deploy/bind-domain.sh {{cluster}} {{domain}}

frontend:
  just types
  bun run dev

bots:
  cd apps/bots && cargo run

compose:
  just compose-vn

compose-internal:
  just stack-stop-others internal
  docker compose -p exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml up --build

compose-vn:
  just stack-stop-others vn
  docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc up --build

compose-internal-up:
  just stack-stop-others internal
  just db-internal
  docker compose -p exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml up -d --build
  # Backend can exit and come back during boot (new netns). Recreate the proxy
  # only after it is healthy, or host :8002 points at a dead namespace.
  docker compose -p exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml up -d --wait --no-deps backend
  docker compose -p exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml up -d --force-recreate --no-deps ops-proxy

compose-vn-up:
  just stack-stop-others vn
  just db-vn
  docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc up -d --build
  docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc up -d --wait --no-deps backend
  docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc up -d --force-recreate --no-deps ops-proxy

# Optional local test chains for custody: bitcoin-regtest and eip155:31337.
compose-vn-chains:
  docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile chains up -d chain-bitcoin chain-evm

# Stop the other local stacks so host ports 3000/8888/5433 stay free. Volumes stay.
stack-stop-others stack:
  #!/usr/bin/env bash
  set -euo pipefail
  keep="{{stack}}"
  stop_project() {
    local project="$1"
    shift
    docker compose -p "$project" "$@" down --remove-orphans >/dev/null 2>&1 || true
  }
  if [ "$keep" != "internal" ]; then
    stop_project exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml
  fi
  if [ "$keep" != "vn" ]; then
    stop_project exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc --profile chains
  fi
  # Previous single-project layout. Data on the old volume is left on disk.
  stop_project exchange -f docker-compose.yaml -f docker-compose.internal.yaml -f docker-compose.vn.yaml --profile mpc --profile chains

# ================================

db:
  just db-internal

db-internal:
  just _db internal

db-vn:
  just _db vn

_db stack:
  #!/usr/bin/env bash
  set -euo pipefail
  stack="{{stack}}"
  echo "Starting $stack Vault, PostgreSQL, and ClickHouse..."
  just "_db-run" "$stack"
  echo "Running migrations..."
  just "_db-migrate" "$stack"
  echo "Initializing exchange..."
  just "_db-init" "$stack"
  echo "Database is ready."

db-run:
  just _db-run internal

_db-run stack:
  #!/usr/bin/env bash
  set -euo pipefail
  stack="{{stack}}"
  case "$stack" in
    internal)
      data_root="data/internal"
      compose=(docker compose -p exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml)
      ;;
    vn)
      data_root="data/vn"
      compose=(docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml)
      ;;
    *)
      echo "stack must be internal or vn" >&2
      exit 1
      ;;
  esac
  mkdir -p "$data_root/vault" "$data_root/kyc" "$data_root/fiat/inbox" "$data_root/fiat/outbox" "$data_root/fiat/done" "$data_root/mock-bank"
  "${compose[@]}" up -d --wait vault
  "${compose[@]}" up -d --wait postgres clickhouse

db-stop:
  @just stack-stop-others none
  @echo "✅ Stacks stopped (data preserved)"

db-init:
  just _db-init internal

_db-init stack:
  #!/usr/bin/env bash
  set -euo pipefail
  stack="{{stack}}"
  case "$stack" in
    internal) export VAULT_TOKEN_DIR="$PWD/data/internal/vault/tokens" ;;
    vn) export VAULT_TOKEN_DIR="$PWD/data/vn/vault/tokens" ;;
    *)
      echo "stack must be internal or vn" >&2
      exit 1
      ;;
  esac
  export VAULT_ADDR="${VAULT_ADDR:-http://127.0.0.1:8200}"
  export PG_HOST="${PG_HOST:-127.0.0.1}"
  export PG_PORT="${PG_PORT:-5433}"
  export CH_HOST="${CH_HOST:-127.0.0.1}"
  export CH_PORT="${CH_PORT:-8123}"
  # Prefer Rust 1.90 when installed; fall back to the default toolchain.
  cargo_bin=(cargo)
  if cargo +1.90.0 -V >/dev/null 2>&1; then
    cargo_bin=(cargo +1.90.0)
  fi
  cd apps/backend
  # Host init reads CARGO_MANIFEST_DIR/config.toml; venue vn needs config.vn.toml.
  if [ "$stack" = "vn" ]; then
    cp config.toml /tmp/exchange-config.toml.bak
    cp config.vn.toml config.toml
    set +e
    VENUE_ID=vn "${cargo_bin[@]}" run --bin init_exchange
    init_rc=$?
    set -e
    mv /tmp/exchange-config.toml.bak config.toml
    exit "$init_rc"
  fi
  VENUE_ID=internal "${cargo_bin[@]}" run --bin init_exchange

db-migrate:
  just _db-migrate internal

_db-migrate stack:
  #!/usr/bin/env bash
  set -euo pipefail
  stack="{{stack}}"
  case "$stack" in
    internal)
      export VAULT_TOKEN_DIR="$PWD/data/internal/vault/tokens"
      clickhouse_container="exchange-internal-clickhouse"
      ;;
    vn)
      export VAULT_TOKEN_DIR="$PWD/data/vn/vault/tokens"
      clickhouse_container="exchange-vn-clickhouse"
      ;;
    *)
      echo "stack must be internal or vn" >&2
      exit 1
      ;;
  esac
  eval "$(python3 scripts/vault_env.py)"
  (
    cd apps/backend/src/db/pg
    cargo sqlx migrate run --database-url "$PG_URL"
  )
  # Prefer the ClickHouse container so hosts without clickhouse-client still migrate.
  if docker inspect "$clickhouse_container" >/dev/null 2>&1; then
    docker exec -i "$clickhouse_container" clickhouse-client --user "$CH_USER" --password "$CH_PASSWORD" --multiquery < apps/backend/src/db/ch/schema.sql
  else
    clickhouse-client --user "$CH_USER" --password "$CH_PASSWORD" --multiquery < apps/backend/src/db/ch/schema.sql
  fi

db-reset:
  just db-reset-internal

db-reset-internal:
  just _db-reset internal

db-reset-vn:
  just _db-reset vn

_db-reset stack:
  #!/usr/bin/env bash
  set -euo pipefail
  stack="{{stack}}"
  echo "Resetting $stack databases. Vault files for that stack are kept so the new volumes use the same generated passwords."
  case "$stack" in
    internal)
      docker compose -p exchange-internal --env-file .env --env-file deploy/local/internal.env -f docker-compose.yaml -f docker-compose.internal.yaml down -v
      ;;
    vn)
      docker compose -p exchange-vn --env-file .env --env-file deploy/local/vn.env -f docker-compose.yaml -f docker-compose.vn.yaml --profile mpc --profile chains down -v
      ;;
    *)
      echo "stack must be internal or vn" >&2
      exit 1
      ;;
  esac
  just "_db-run" "$stack"
  just "_db-migrate" "$stack"
  just "_db-init" "$stack"

db-prepare:
  #!/usr/bin/env bash
  set -euo pipefail
  if [ -z "${VAULT_TOKEN_DIR:-}" ]; then
    if [ -f data/vn/vault/tokens/migrate.role_id ] && docker inspect exchange-vn-postgres >/dev/null 2>&1; then
      export VAULT_TOKEN_DIR="$PWD/data/vn/vault/tokens"
    else
      export VAULT_TOKEN_DIR="$PWD/data/internal/vault/tokens"
    fi
  fi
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

