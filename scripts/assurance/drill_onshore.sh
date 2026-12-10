#!/usr/bin/env bash
# Restore Vault and MPC configuration onto a local directory labeled vn.
# Does not copy data/vault, data/mpc, shares, or unseal material.
# Fails if the restored tree or the customer frontend needs Turnkey.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
dest="$(mktemp -d "${TMPDIR:-/tmp}/assurance-drill.XXXXXX")"
cleanup() { rm -rf "$dest"; }
trap cleanup EXIT

mkdir -p "$dest/deploy/vault/policies" "$dest/deploy/mpc"
cp "$root/deploy/vault/local.hcl" "$dest/deploy/vault/local.hcl"
cp "$root/deploy/vault/policies/"*.hcl "$dest/deploy/vault/policies/"
cp "$root/deploy/mpc/policy.toml" "$root/deploy/mpc/whitelist" "$dest/deploy/mpc/"
printf 'vn\n' > "$dest/region"

if grep -R -i -E 'turnkey|fireblocks|dfns|bitgo|cobo|copper' "$dest"; then
  echo "offshore vendor in restored config" >&2
  exit 1
fi
if grep -q '@turnkey' "$root/apps/frontend/package.json"; then
  echo "frontend still depends on turnkey" >&2
  exit 1
fi
if ! grep -q 'paused = true' "$dest/deploy/mpc/policy.toml"; then
  echo "restored mpc policy is not paused" >&2
  exit 1
fi
echo "onshore config drill passed region=vn"
