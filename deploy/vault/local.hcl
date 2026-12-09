# Local simulation only. File storage on the dev machine. TLS is off.
# Production runs this binary on infrastructure inside Vietnam, with TLS,
# a real unseal quorum, and this file replaced. Do not reuse it there.

storage "file" {
  path = "/vault/file/server/data"
}

listener "tcp" {
  address     = "0.0.0.0:8200"
  tls_disable = true
}

api_addr      = "http://vault:8200"
cluster_addr  = "http://vault:8201"
ui            = false
disable_mlock = true
log_level     = "info"
