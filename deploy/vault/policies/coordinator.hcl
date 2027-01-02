# MPC coordinator. Reads the staff book. Does not sign ledger rows and does not read PII.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "database/creds/coordinator" {
  capabilities = ["read"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
