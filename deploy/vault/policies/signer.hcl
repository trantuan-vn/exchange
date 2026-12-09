# Hot signer. Database only. No PII, no ClickHouse, no other workload's creds.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "database/creds/signer" {
  capabilities = ["read"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
