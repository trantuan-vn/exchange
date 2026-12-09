# Chain watcher and broadcaster. Database only. Does not sign and does not read PII.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "database/creds/custodyd" {
  capabilities = ["read"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
