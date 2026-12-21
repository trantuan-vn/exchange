#!/usr/bin/env bash
# Launch one Always Free A1 instance from the leftover OKE boot volume.
# No new block volume, no OKE Enhanced, no NAT, no load balancer.
#
# Run this in a terminal. Missing OCI access opens the browser for a temporary
# login. After launch finishes, that temporary session is revoked.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck disable=SC1091
source "$ROOT/deploy/oci/oci-session.sh"

TENANCY="${OCI_TENANCY_OCID:-ocid1.tenancy.oc1..aaaaaaaa32upeth552wbqm3aachdy2utr4zcki4qzfalvsijvphrlfvhpjia}"
BOOT="${OCI_DEMO_BOOT_VOLUME_OCID:-ocid1.bootvolume.oc1.ap-singapore-1.abzwsljrwt5atfmkylyxgd5cejkh4lba4zn3koab22bezek5ouqqj63nekaq}"
SUBNET="${OCI_DEMO_SUBNET_OCID:-ocid1.subnet.oc1.ap-singapore-1.aaaaaaaa6y73ydpbkeerwjhptph2crzgy7rvrcohguzfm4veefhrdb6u65nq}"
SSH_PUB="${OCI_DEMO_SSH_PUB:-ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFnw101lzvyG1Z8zu+b0efP2XArefbAZw/x1aW88rjyZ tuanta2021@gmail.com}"

SHAPE_CONFIG_FILE="$(mktemp)"
on_exit() {
  local rc=$?
  rm -f "$SHAPE_CONFIG_FILE"
  oci_session_revoke
  exit "$rc"
}
trap on_exit EXIT
need_oci
if [[ -n "${OCI_DEMO_SHAPE_CONFIG:-}" ]]; then
  printf '%s\n' "$OCI_DEMO_SHAPE_CONFIG" >"$SHAPE_CONFIG_FILE"
else
  cat >"$SHAPE_CONFIG_FILE" <<'EOF'
{"ocpus":2,"memoryInGBs":12}
EOF
fi

rm -f /tmp/exchange-vn-demo-instance.json /tmp/demo-instance-id /tmp/demo-public-ip

try_once() {
  local fd="${1:-}"
  echo "try shape=$(cat "$SHAPE_CONFIG_FILE") fd=${fd:-any}" >&2
  local args=(
    --availability-domain 'Rbsm:AP-SINGAPORE-1-AD-1'
    --compartment-id "$TENANCY"
    --display-name exchange-vn-demo
    --shape VM.Standard.A1.Flex
    --shape-config "file://${SHAPE_CONFIG_FILE}"
    --source-boot-volume-id "$BOOT"
    --subnet-id "$SUBNET"
    --assign-public-ip true
    --metadata "{\"ssh_authorized_keys\":\"$SSH_PUB\"}"
    --wait-for-state RUNNING
    --max-wait-seconds 120
    --output json
  )
  if [[ -n "$fd" ]]; then
    args+=(--fault-domain "$fd")
  fi
  oci compute instance launch "${args[@]}" > /tmp/exchange-vn-demo-instance.json
}

ok=0
if try_once; then
  ok=1
else
  for fd in FAULT-DOMAIN-1 FAULT-DOMAIN-2 FAULT-DOMAIN-3; do
    if try_once "$fd"; then
      ok=1
      break
    fi
  done
fi

if [[ "$ok" -ne 1 ]]; then
  echo "launch failed: out of capacity or OCI error" >&2
  exit 1
fi

python3 - <<'PY'
import json
d=json.load(open('/tmp/exchange-vn-demo-instance.json'))['data']
print(d['id'])
print(d['lifecycle-state'], d['shape-config'])
open('/tmp/demo-instance-id','w').write(d['id'])
PY
INST="$(cat /tmp/demo-instance-id)"
oci compute instance list-vnics --instance-id "$INST" --output json | python3 -c "
import json,sys
d=json.load(sys.stdin)['data'][0]
print('public', d.get('public-ip'))
print('private', d.get('private-ip'))
open('/tmp/demo-public-ip','w').write(d.get('public-ip') or '')
"
