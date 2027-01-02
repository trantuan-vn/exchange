#!/bin/sh
# Local Vault for the dev simulation. Not the production HA deployment.
# Unseal material stays under /vault/file/server and is not mounted into workloads.
set -eu
umask 077

export VAULT_ADDR="${VAULT_ADDR:-http://127.0.0.1:8200}"

mkdir -p /vault/file/server/data /vault/file/tokens
chmod 755 /vault/file /vault/file/tokens
chmod 700 /vault/file/server

# The server process must not inherit the operator seed.
env -u PII_KEY -u PII_HMAC_KEY -u PG_URL -u DATABASE_URL \
  vault server -config=/vault/config/local.hcl &
pid=$!

i=0
while [ "$i" -lt 50 ]; do
  if vault status -format=json > /tmp/vault-status.json 2>/dev/null; then
    break
  fi
  if [ -s /tmp/vault-status.json ]; then
    break
  fi
  i=$((i + 1))
  sleep 0.2
done

if [ ! -s /tmp/vault-status.json ]; then
  echo "vault did not start" >&2
  exit 1
fi

if grep -Eq '"initialized":[[:space:]]*false' /tmp/vault-status.json; then
  vault operator init -key-shares=1 -key-threshold=1 -format=json > /vault/file/server/init.json
  chmod 600 /vault/file/server/init.json
fi

flat=$(tr -d '\n ' < /vault/file/server/init.json)
key=$(printf '%s' "$flat" | sed -n 's/.*"unseal_keys_b64":\["\([^"]*\)".*/\1/p')
root=$(printf '%s' "$flat" | sed -n 's/.*"root_token":"\([^"]*\)".*/\1/p')
if [ -z "$key" ] || [ -z "$root" ]; then
  echo "vault init material is unreadable" >&2
  exit 1
fi

vault status -format=json > /tmp/vault-status.json 2>/dev/null || true
if grep -Eq '"sealed":[[:space:]]*true' /tmp/vault-status.json; then
  vault operator unseal "$key" >/dev/null
fi
unset key

export VAULT_TOKEN="$root"
unset root

if ! vault audit list -format=json 2>/dev/null | grep -q '"file/"'; then
  vault audit enable file file_path=/vault/file/server/audit.log >/dev/null
fi

enable_mount() {
  mount_path=$1
  shift
  if vault secrets list -format=json | grep -q "\"${mount_path}/\""; then
    return 0
  fi
  vault secrets enable -path="$mount_path" "$@" >/dev/null
}

enable_mount kv -version=2 kv
enable_mount database database
enable_mount pki pki
enable_mount transit transit

ensure_transit_key() {
  name=$1
  if vault read "transit/keys/${name}" >/dev/null 2>&1; then
    return 0
  fi
  vault write -f "transit/keys/${name}" \
    type=aes256-gcm96 \
    exportable=false \
    allow_plaintext_backup=false >/dev/null
}

ensure_transit_key pii-field-encryption
ensure_transit_key totp-seed-encryption

if ! vault auth list -format=json | grep -q '"approle/"'; then
  vault auth enable approle >/dev/null
fi

for name in backend signer coordinator custodyd fiatd staff init migrate; do
  vault policy write "$name" "/vault/config/policies/${name}.hcl" >/dev/null
  vault write "auth/approle/role/${name}" \
    token_policies="$name" \
    token_period=1h \
    secret_id_ttl=0 >/dev/null
  if [ ! -s "/vault/file/tokens/${name}.role_id" ]; then
    role=$(vault read -field=role_id "auth/approle/role/${name}/role-id")
    printf '%s' "$role" > "/vault/file/tokens/${name}.role_id"
    unset role
  fi
  if [ ! -s "/vault/file/tokens/${name}.secret_id" ]; then
    secret=$(vault write -f -field=secret_id "auth/approle/role/${name}/secret-id")
    printf '%s' "$secret" > "/vault/file/tokens/${name}.secret_id"
    unset secret
  fi
  chmod 644 "/vault/file/tokens/${name}.role_id" "/vault/file/tokens/${name}.secret_id"
done

write_db_password() {
  logical=$1
  file=$2
  user_name=$3
  if ! vault kv get "$logical" >/dev/null 2>&1; then
    generated=$(od -An -N24 -tx1 /dev/urandom | tr -d ' \n')
    vault kv put "$logical" username="$user_name" password="$generated" database=exchange >/dev/null
    unset generated
  fi
  generated=$(vault kv get -field=password "$logical")
  printf '%s' "$generated" > "$file"
  chmod 644 "$file"
  unset generated
}

write_db_password kv/cex/infrastructure/postgres /vault/file/pg_password postgres
write_db_password kv/cex/infrastructure/clickhouse /vault/file/ch_password default

ch_pw=$(cat /vault/file/ch_password)
# Official image reads CLICKHOUSE_PASSWORD on first init; keep XML for the health script.
cat > /vault/file/clickhouse-user.xml <<EOF
<clickhouse>
  <users>
    <default>
      <password>${ch_pw}</password>
    </default>
  </users>
</clickhouse>
EOF
chmod 644 /vault/file/clickhouse-user.xml
printf 'CLICKHOUSE_PASSWORD=%s\n' "$ch_pw" > /vault/file/clickhouse.env
chmod 644 /vault/file/clickhouse.env
unset ch_pw

if [ -n "${PII_KEY:-}" ] && [ -n "${PII_HMAC_KEY:-}" ]; then
  vault kv put kv/cex/iam/pii seal_key="$PII_KEY" hmac_key="$PII_HMAC_KEY" >/dev/null
fi
unset PII_KEY PII_HMAC_KEY

for logical in \
  cex/iam/oauth \
  cex/iam/smtp \
  cex/iam/notification \
  cex/trading/market-data-provider \
  cex/trading/external-connectors \
  cex/wallet/rpc-provider \
  cex/wallet/node-access \
  cex/infrastructure/observability \
  cex/infrastructure/messaging
do
  if ! vault kv get "kv/${logical}" >/dev/null 2>&1; then
    vault kv put "kv/${logical}" present=true >/dev/null
  fi
done

touch /vault/file/ready
unset VAULT_TOKEN
wait "$pid"
