#!/usr/bin/env bash
# Delete resources created by deploy/oci/oke-prod-up.sh.
# Matches the tag project=exchange-vn-oke-prod only.
# Does not delete the Always Free demo, its VCN, or its volumes.
#
# Block volumes recorded in deploy/oci/state/prod-volume-ids.txt stay unless
# OCI_PROD_DELETE_VOLUMES=yes. Those volumes hold Postgres, object storage,
# and ClickHouse.
#
# Required: OCI_PROD_CONFIRM=yes
set -euo pipefail

export OCI_CLI_PROFILE="${OCI_CLI_PROFILE:-tuanta2021}"
export OCI_CLI_AUTH=security_token

oci() { command oci "$@" </dev/null; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/oci/state"
STATE_FILE="$STATE_DIR/oke-prod.env"
TENANCY="${OCI_TENANCY_OCID:-ocid1.tenancy.oc1..aaaaaaaa32upeth552wbqm3aachdy2utr4zcki4qzfalvsijvphrlfvhpjia}"
COMPARTMENT="${OCI_PROD_COMPARTMENT:-$TENANCY}"
SSH_SOCK="$STATE_DIR/oke-prod-ssh.sock"

if [[ "${OCI_PROD_CONFIRM:-}" != "yes" ]]; then
  echo "Đặt OCI_PROD_CONFIRM=yes để xoá cụm production." >&2
  exit 1
fi

if ! oci iam region list --query 'data[0].name' --raw-output >/dev/null 2>&1; then
  echo "Phiên OCI hết hạn. Chạy lại:" >&2
  echo "  oci session authenticate --region ap-singapore-1 --tenancy-name tuanta2021 --profile-name tuanta2021" >&2
  exit 1
fi

if [[ -f "$STATE_FILE" ]]; then
  # shellcheck disable=SC1090
  source "$STATE_FILE"
  if [[ -n "${REGION:-}" ]]; then
    export OCI_CLI_REGION="$REGION"
  fi
fi
COMPARTMENT="${OCI_PROD_COMPARTMENT:-${COMPARTMENT:-$TENANCY}}"

say() { printf '%s\n' "$*"; }

del() {
  local desc=$1
  shift
  say "xoá $desc"
  if ! "$@"; then
    say "  bỏ qua (đã xoá hoặc chưa tạo): $desc"
  fi
}

close_tunnel() {
  if [[ -S "$SSH_SOCK" ]]; then
    ssh -S "$SSH_SOCK" -O exit opc@127.0.0.1 >/dev/null 2>&1 || true
    rm -f "$SSH_SOCK"
  fi
}

matching_ids() {
  python3 -c '
import json, sys
raw = sys.stdin.read().strip()
if not raw:
    raise SystemExit(0)
data = json.loads(raw)
rows = data.get("data") if isinstance(data, dict) else data
if isinstance(rows, dict):
    rows = rows.get("items") or []
names = set(sys.argv[1:])
for row in rows or []:
    if not isinstance(row, dict):
        continue
    name = row.get("display-name") or row.get("name") or ""
    tags = row.get("freeform-tags") or {}
    if tags.get("project") == "exchange-vn-oke-demo" or name.startswith("exchange-vn-oke-demo"):
        continue
    if tags.get("project") == "exchange-vn-oke-prod" or name in names or name.startswith("exchange-vn-oke-prod"):
        if row.get("id"):
            print(row["id"])
' "$@"
}

uniq_ids() {
  python3 -c 'import sys
seen=set()
for line in sys.stdin:
    i=line.strip()
    if i and i not in seen:
        seen.add(i); print(i)'
}

say "Đóng tunnel kubectl cục bộ nếu còn."
close_tunnel

say "Xoá node pool production."
{
  oci ce node-pool list --compartment-id "$COMPARTMENT" --all --output json | matching_ids \
    exchange-vn-oke-prod-edge exchange-vn-oke-prod-trade exchange-vn-oke-prod-data exchange-vn-oke-prod-custody
  for key in POOL_EDGE POOL_TRADE POOL_DATA POOL_CUSTODY; do
    id="${!key:-}"
    if [[ -n "$id" ]]; then printf '%s\n' "$id"; fi
  done
} | uniq_ids | while read -r id; do
  del "node pool $id" oci ce node-pool delete --node-pool-id "$id" --force --wait-for-state SUCCEEDED --max-wait-seconds 1800
done

say "Xoá bastion."
{
  oci compute instance list --compartment-id "$COMPARTMENT" --all --output json | matching_ids exchange-vn-oke-prod-bastion
  if [[ -n "${BASTION_ID:-}" ]]; then printf '%s\n' "$BASTION_ID"; fi
} | uniq_ids | while read -r id; do
  state="$(oci compute instance get --instance-id "$id" --query 'data."lifecycle-state"' --raw-output 2>/dev/null || true)"
  if [[ -z "$state" || "$state" == "TERMINATED" || "$state" == "TERMINATING" ]]; then
    say "  instance $id đã tắt (${state:-gone})"
    continue
  fi
  del "instance $id" oci compute instance terminate --instance-id "$id" --force --preserve-boot-volume false --wait-for-state TERMINATED --max-wait-seconds 900
done

{
  oci ce cluster list --compartment-id "$COMPARTMENT" --all --output json | matching_ids exchange-vn-oke-prod
  if [[ -n "${CLUSTER_ID:-}" ]]; then printf '%s\n' "$CLUSTER_ID"; fi
} | uniq_ids | while read -r id; do
  del "cluster $id" oci ce cluster delete --cluster-id "$id" --force --wait-for-state SUCCEEDED --max-wait-seconds 2400
done

say "Xoá load balancer gắn tag production, nếu cluster chưa xoá hết."
{
  oci lb load-balancer list --compartment-id "$COMPARTMENT" --all --output json | matching_ids || true
} | uniq_ids | while read -r id; do
  del "load balancer $id" oci lb load-balancer delete --load-balancer-id "$id" --force --wait-for-state SUCCEEDED --max-wait-seconds 900
done

say "Xoá subnet, route table, security list, gateway, VCN của production."
{
  oci network subnet list --compartment-id "$COMPARTMENT" --all --output json | matching_ids \
    exchange-vn-oke-prod-bastion exchange-vn-oke-prod-api exchange-vn-oke-prod-lb exchange-vn-oke-prod-workers
  for key in BASTION_SUBNET_ID API_SUBNET_ID LB_SUBNET_ID WORKER_SUBNET_ID; do
    id="${!key:-}"
    if [[ -n "$id" ]]; then printf '%s\n' "$id"; fi
  done
} | uniq_ids | while read -r id; do
  del "subnet $id" oci network subnet delete --subnet-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 900
done

{
  oci network route-table list --compartment-id "$COMPARTMENT" --all --output json | matching_ids \
    exchange-vn-oke-prod-rt-public exchange-vn-oke-prod-rt-private
  for key in RT_PUBLIC_ID RT_PRIVATE_ID; do
    id="${!key:-}"
    if [[ -n "$id" ]]; then printf '%s\n' "$id"; fi
  done
} | uniq_ids | while read -r id; do
  del "route table $id" oci network route-table delete --rt-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

{
  oci network security-list list --compartment-id "$COMPARTMENT" --all --output json | matching_ids \
    exchange-vn-oke-prod-sl-bastion exchange-vn-oke-prod-sl-api exchange-vn-oke-prod-sl-lb exchange-vn-oke-prod-sl-workers
  for key in SL_BASTION_ID SL_API_ID SL_LB_ID SL_WORKERS_ID; do
    id="${!key:-}"
    if [[ -n "$id" ]]; then printf '%s\n' "$id"; fi
  done
} | uniq_ids | while read -r id; do
  del "security list $id" oci network security-list delete --security-list-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

{
  oci network nat-gateway list --compartment-id "$COMPARTMENT" --all --output json | matching_ids exchange-vn-oke-prod-nat
  if [[ -n "${NAT_ID:-}" ]]; then printf '%s\n' "$NAT_ID"; fi
} | uniq_ids | while read -r id; do
  del "nat gateway $id" oci network nat-gateway delete --nat-gateway-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

{
  oci network service-gateway list --compartment-id "$COMPARTMENT" --all --output json | matching_ids exchange-vn-oke-prod-sgw
  if [[ -n "${SGW_ID:-}" ]]; then printf '%s\n' "$SGW_ID"; fi
} | uniq_ids | while read -r id; do
  del "service gateway $id" oci network service-gateway delete --service-gateway-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

{
  oci network internet-gateway list --compartment-id "$COMPARTMENT" --all --output json | matching_ids exchange-vn-oke-prod-igw
  if [[ -n "${IGW_ID:-}" ]]; then printf '%s\n' "$IGW_ID"; fi
} | uniq_ids | while read -r id; do
  del "internet gateway $id" oci network internet-gateway delete --ig-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

{
  oci network vcn list --compartment-id "$COMPARTMENT" --all --output json | matching_ids exchange-vn-oke-prod-vcn
  if [[ -n "${VCN_ID:-}" ]]; then printf '%s\n' "$VCN_ID"; fi
} | uniq_ids | while read -r id; do
  del "vcn $id" oci network vcn delete --vcn-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 600
done

VOL_FILE="$STATE_DIR/prod-volume-ids.txt"
if [[ "${OCI_PROD_DELETE_VOLUMES:-}" == "yes" && -f "$VOL_FILE" ]]; then
  say "Xoá block volume đã ghi trong prod-volume-ids.txt."
  while read -r id; do
    [[ -n "$id" ]] || continue
    del "volume $id" oci bv volume delete --volume-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 900
  done <"$VOL_FILE"
else
  say "Giữ block volume. Xoá chúng sau khi đã backup: OCI_PROD_DELETE_VOLUMES=yes OCI_PROD_CONFIRM=yes $0"
  if [[ -f "$VOL_FILE" ]]; then
    sed 's/^/  /' "$VOL_FILE"
  fi
fi

rm -f "$STATE_DIR/oke-prod.kubeconfig" "$STATE_FILE" "$STATE_DIR/prod-volume-baseline.txt"

say "Xong. Demo Always Free không nằm trong lệnh này."
