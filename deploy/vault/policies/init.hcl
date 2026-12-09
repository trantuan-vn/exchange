# init_exchange. Both databases. No PII.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "kv/data/cex/infrastructure/clickhouse" {
  capabilities = ["read"]
}

path "database/creds/init" {
  capabilities = ["read"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
