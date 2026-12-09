# API process. Reads its own database credentials and PII keys. No other workload.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "kv/data/cex/infrastructure/clickhouse" {
  capabilities = ["read"]
}

path "kv/data/cex/iam/pii" {
  capabilities = ["read"]
}

path "database/creds/backend" {
  capabilities = ["read"]
}

# Wrap and unwrap data keys. The KEK is not exportable and this policy cannot rotate it.
path "transit/encrypt/pii-field-encryption" {
  capabilities = ["update"]
}

path "transit/decrypt/pii-field-encryption" {
  capabilities = ["update"]
}

path "transit/encrypt/totp-seed-encryption" {
  capabilities = ["update"]
}

path "transit/decrypt/totp-seed-encryption" {
  capabilities = ["update"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
