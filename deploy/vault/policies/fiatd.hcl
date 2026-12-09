# VND settlement. Database and PII. No ClickHouse and no chain-signing paths.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "kv/data/cex/iam/pii" {
  capabilities = ["read"]
}

path "database/creds/fiatd" {
  capabilities = ["read"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
