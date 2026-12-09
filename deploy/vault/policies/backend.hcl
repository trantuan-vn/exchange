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

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
