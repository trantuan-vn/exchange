# One-shot staff CLIs that share connect_as_staff. Database and PII.

path "kv/data/cex/infrastructure/postgres" {
  capabilities = ["read"]
}

path "kv/data/cex/iam/pii" {
  capabilities = ["read"]
}

path "database/creds/staff" {
  capabilities = ["read"]
}

path "auth/token/renew-self" {
  capabilities = ["update"]
}

path "auth/token/lookup-self" {
  capabilities = ["read"]
}
