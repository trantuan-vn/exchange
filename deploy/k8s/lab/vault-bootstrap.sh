#!/bin/sh
# Lab Vault: dev server plus the AppRole files and KV paths the API reads.
# Not an onshore HA Vault. The root token stays the dev token.
set -eu

export VAULT_ADDR="${VAULT_ADDR:-http://127.0.0.1:8200}"
export VAULT_DEV_ROOT_TOKEN_ID="${VAULT_DEV_ROOT_TOKEN_ID:-CHANGE_ME_DEV_ONLY}"

vault server -dev \
  -dev-listen-address=0.0.0.0:8200 \
  -dev-root-token-id="$VAULT_DEV_ROOT_TOKEN_ID" &
pid=$!

i=0
while [ "$i" -lt 50 ]; do
  if vault status >/dev/null 2>&1; then
    break
  fi
  i=$((i + 1))
  sleep 0.2
done

export VAULT_TOKEN="$VAULT_DEV_ROOT_TOKEN_ID"

if ! vault secrets list -format=json | grep -q '"kv/"'; then
  vault secrets enable -path=kv -version=2 kv >/dev/null
fi
if ! vault secrets list -format=json | grep -q '"transit/"'; then
  vault secrets enable transit >/dev/null
fi
if ! vault auth list -format=json | grep -q '"approle/"'; then
  vault auth enable approle >/dev/null
fi

ensure_transit_key() {
  name=$1
  if vault read "transit/keys/${name}" >/dev/null 2>&1; then
    return 0
  fi
  vault write -f "transit/keys/${name}" type=aes256-gcm96 exportable=false >/dev/null
}

ensure_transit_key pii-field-encryption
ensure_transit_key totp-seed-encryption

vault kv put kv/cex/infrastructure/postgres \
  username=postgres \
  password="$POSTGRES_PASSWORD" \
  database=exchange >/dev/null
vault kv put kv/cex/infrastructure/clickhouse \
  username="${CLICKHOUSE_USER:-default}" \
  password="$CLICKHOUSE_PASSWORD" \
  database=exchange >/dev/null
if [ -n "${PII_KEY:-}" ] && [ -n "${PII_HMAC_KEY:-}" ]; then
  vault kv put kv/cex/iam/pii seal_key="$PII_KEY" hmac_key="$PII_HMAC_KEY" >/dev/null
fi

mkdir -p /vault/tokens
for name in backend signer custodyd fiatd staff init migrate; do
  policy="/vault/config/policies/${name}.hcl"
  if [ ! -f "$policy" ]; then
    continue
  fi
  vault policy write "$name" "$policy" >/dev/null
  vault write "auth/approle/role/${name}" \
    token_policies="$name" \
    token_period=1h \
    secret_id_ttl=0 >/dev/null
  vault read -field=role_id "auth/approle/role/${name}/role-id" > "/vault/tokens/${name}.role_id"
  vault write -f -field=secret_id "auth/approle/role/${name}/secret-id" > "/vault/tokens/${name}.secret_id"
  chmod 644 "/vault/tokens/${name}.role_id" "/vault/tokens/${name}.secret_id"
done

wait "$pid"
