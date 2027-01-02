#!/bin/sh
# Lab Vault: file storage on the PVC so Transit keys survive a restart.
# Not an onshore HA Vault. The unseal key and root token stay on that volume.
set -eu

export VAULT_ADDR="${VAULT_ADDR:-http://127.0.0.1:8200}"

mkdir -p /vault/file
chmod 700 /vault/file || true

vault server -config=/vault/config/vault.hcl &
pid=$!

i=0
while [ "$i" -lt 60 ]; do
  if vault status -format=json > /tmp/vault-status.json 2>/dev/null; then
    break
  fi
  if [ -s /tmp/vault-status.json ]; then
    break
  fi
  i=$((i + 1))
  sleep 0.5
done

if [ ! -s /tmp/vault-status.json ]; then
  echo "vault did not open a status socket" >&2
  exit 1
fi

if ! grep -Eq '"initialized":[[:space:]]*true' /tmp/vault-status.json; then
  vault operator init -key-shares=1 -key-threshold=1 -format=json > /vault/file/init.json
  chmod 600 /vault/file/init.json
fi

if [ ! -s /vault/file/init.json ]; then
  echo "vault init file missing" >&2
  exit 1
fi

flat=$(tr -d '\n ' < /vault/file/init.json)
key=$(printf '%s' "$flat" | sed -n 's/.*"unseal_keys_b64":\["\([^"]*\)".*/\1/p')
root=$(printf '%s' "$flat" | sed -n 's/.*"root_token":"\([^"]*\)".*/\1/p')
if [ -z "$key" ] || [ -z "$root" ]; then
  echo "vault init file has no unseal key" >&2
  exit 1
fi

vault status -format=json > /tmp/vault-status.json 2>/dev/null || true
if grep -Eq '"sealed":[[:space:]]*true' /tmp/vault-status.json; then
  vault operator unseal "$key" >/dev/null
fi
unset key

export VAULT_TOKEN="$root"
unset root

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
for name in backend signer coordinator custodyd fiatd staff init migrate; do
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
