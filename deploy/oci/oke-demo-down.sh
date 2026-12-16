#!/usr/bin/env bash
# Delete resources created by deploy/oci/oke-demo-up.sh.
# Does not delete the existing VCN, internet gateway, old subnets, or
# block volumes recorded before that script ran.
# The up script leaves fault domain unset. Workers are removed by node
# pool, demo tag, and the instance id in state, in whichever fault domain
# OCI chose.
set -euo pipefail

export OCI_CLI_PROFILE="${OCI_CLI_PROFILE:-tuanta2021}"
export OCI_CLI_AUTH=security_token

# OCI CLI reads stdin when it is not a TTY and then prints nothing.
oci() { command oci "$@" </dev/null; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/oci/state"
STATE_FILE="$STATE_DIR/oke-demo.env"
TENANCY="${OCI_TENANCY_OCID:-ocid1.tenancy.oc1..aaaaaaaa32upeth552wbqm3aachdy2utr4zcki4qzfalvsijvphrlfvhpjia}"
AD="${OCI_DEMO_AD:-Rbsm:AP-SINGAPORE-1-AD-1}"
KEEP_BOOT="${OCI_DEMO_KEEP_BOOT_VOLUME:-ocid1.bootvolume.oc1.ap-singapore-1.abzwsljrwt5atfmkylyxgd5cejkh4lba4zn3koab22bezek5ouqqj63nekaq}"

if ! oci iam region list --query 'data[0].name' --raw-output >/dev/null 2>&1; then
  echo "Phiên OCI hết hạn. Chạy lại:" >&2
  echo "  oci session authenticate --region ap-singapore-1 --tenancy-name tuanta2021 --profile-name tuanta2021" >&2
  exit 1
fi

HAS_BOOT_BASELINE=0
HAS_VOLUME_BASELINE=0
if [[ -f "$STATE_FILE" ]]; then
  # shellcheck disable=SC1090
  source "$STATE_FILE"
  if grep -q '^PREEXISTING_BOOT_IDS=' "$STATE_FILE"; then HAS_BOOT_BASELINE=1; fi
  if grep -q '^PREEXISTING_VOLUME_IDS=' "$STATE_FILE"; then HAS_VOLUME_BASELINE=1; fi
fi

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
  local sock="$STATE_DIR/ssh-tunnel.sock"
  if [[ -S "$sock" ]]; then
    ssh -S "$sock" -O exit opc@127.0.0.1 >/dev/null 2>&1 || true
    rm -f "$sock"
  fi
}

# Read OCI JSON on stdin. Print OCIDs whose name or freeform tag belongs to this demo.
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
    if tags.get("project") == "exchange-vn-oke-demo" or name in names or name.startswith("exchange-vn-oke-demo"):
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

say "Tìm node pool và cluster demo."
{
  oci ce node-pool list --compartment-id "$TENANCY" --all --output json | matching_ids exchange-vn-oke-demo
  if [[ -n "${NODE_POOL_ID:-}" ]]; then printf '%s\n' "$NODE_POOL_ID"; fi
} | uniq_ids | while read -r id; do
  del "node pool $id" oci ce node-pool delete --node-pool-id "$id" --force --wait-for-state SUCCEEDED --max-wait-seconds 1500
done

say "Xoá worker còn lại ở fault domain OCI đã chọn."
{
  oci compute instance list --compartment-id "$TENANCY" --all --output json | matching_ids exchange-vn-oke-demo
  if [[ -n "${INSTANCE_ID:-}" ]]; then printf '%s\n' "$INSTANCE_ID"; fi
} | uniq_ids | while read -r id; do
  state="$(oci compute instance get --instance-id "$id" --query 'data."lifecycle-state"' --raw-output 2>/dev/null || true)"
  if [[ -z "$state" || "$state" == "TERMINATED" || "$state" == "TERMINATING" ]]; then
    say "  worker $id đã tắt (${state:-gone})"
    continue
  fi
  del "worker $id" oci compute instance terminate --instance-id "$id" --force --preserve-boot-volume false --wait-for-state TERMINATED --max-wait-seconds 600
done

{
  oci ce cluster list --compartment-id "$TENANCY" --all --output json | matching_ids exchange-vn-oke-demo
  if [[ -n "${CLUSTER_ID:-}" ]]; then printf '%s\n' "$CLUSTER_ID"; fi
} | uniq_ids | while read -r id; do
  del "cluster $id" oci ce cluster delete --cluster-id "$id" --force --wait-for-state SUCCEEDED --max-wait-seconds 1800
done

say "Xoá boot volume và block volume phát sinh sau lúc chạy deploy."
export PREEXISTING_BOOT_IDS="${PREEXISTING_BOOT_IDS:-}"
export PREEXISTING_VOLUME_IDS="${PREEXISTING_VOLUME_IDS:-}"
python3 - "$AD" "$TENANCY" "$KEEP_BOOT" "$HAS_BOOT_BASELINE" "$HAS_VOLUME_BASELINE" <<'PY'
import json, os, subprocess, sys
ad, tenancy, keep, has_boot, has_vol = sys.argv[1:]
pre_boot = {x for x in os.environ.get("PREEXISTING_BOOT_IDS", "").split(",") if x}
pre_boot.add(keep)
pre_vol = {x for x in os.environ.get("PREEXISTING_VOLUME_IDS", "").split(",") if x}

def oci_json(*args):
    raw = subprocess.check_output(["oci", *args], text=True, stdin=subprocess.DEVNULL).strip()
    if not raw:
        return {"data": []}
    return json.loads(raw)

def run(cmd):
    print(" ".join(cmd[:6]), "...")
    subprocess.run(cmd, check=False, stdin=subprocess.DEVNULL)

if has_boot == "1":
    boots = oci_json("bv", "boot-volume", "list", "--availability-domain", ad, "--compartment-id", tenancy, "--all", "--output", "json")["data"]
    for row in boots:
        ocid = row["id"]
        if ocid in pre_boot or row.get("lifecycle-state") not in ("AVAILABLE", "FAULTY"):
            continue
        run(["oci", "bv", "boot-volume", "delete", "--boot-volume-id", ocid, "--force", "--wait-for-state", "TERMINATED", "--max-wait-seconds", "600"])
else:
    print("Không có baseline boot volume trong state. Chỉ xoá volume gắn tag demo.")
    boots = oci_json("bv", "boot-volume", "list", "--availability-domain", ad, "--compartment-id", tenancy, "--all", "--output", "json")["data"]
    for row in boots:
        tags = row.get("freeform-tags") or {}
        if tags.get("project") == "exchange-vn-oke-demo" and row.get("lifecycle-state") in ("AVAILABLE", "FAULTY"):
            run(["oci", "bv", "boot-volume", "delete", "--boot-volume-id", row["id"], "--force", "--wait-for-state", "TERMINATED", "--max-wait-seconds", "600"])

if has_vol == "1":
    vols = oci_json("bv", "volume", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
    for row in vols:
        ocid = row["id"]
        if ocid in pre_vol or row.get("lifecycle-state") not in ("AVAILABLE", "FAULTY"):
            continue
        run(["oci", "bv", "volume", "delete", "--volume-id", ocid, "--force", "--wait-for-state", "TERMINATED", "--max-wait-seconds", "600"])
PY

say "Xoá subnet, route table, security list của demo."
{
  oci network subnet list --compartment-id "$TENANCY" --all --output json | matching_ids exchange-vn-oke-demo-workers
  if [[ -n "${SUBNET_ID:-}" ]]; then printf '%s\n' "$SUBNET_ID"; fi
} | uniq_ids | while read -r id; do
  del "subnet $id" oci network subnet delete --subnet-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 600
done

{
  oci network route-table list --compartment-id "$TENANCY" --all --output json | matching_ids exchange-vn-oke-demo-rt
  if [[ -n "${ROUTE_TABLE_ID:-}" ]]; then printf '%s\n' "$ROUTE_TABLE_ID"; fi
} | uniq_ids | while read -r id; do
  del "route table $id" oci network route-table delete --rt-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

{
  oci network security-list list --compartment-id "$TENANCY" --all --output json | matching_ids exchange-vn-oke-demo-sl
  if [[ -n "${SECURITY_LIST_ID:-}" ]]; then printf '%s\n' "$SECURITY_LIST_ID"; fi
} | uniq_ids | while read -r id; do
  del "security list $id" oci network security-list delete --security-list-id "$id" --force --wait-for-state TERMINATED --max-wait-seconds 300
done

rm -f "$STATE_DIR/kubeconfig" "$STATE_FILE"

say "Kiểm tra tài nguyên còn tính phí."
python3 - "$TENANCY" "$AD" <<'PY'
import json, subprocess, sys
tenancy, ad = sys.argv[1:]

def oci_json(*args):
    raw = subprocess.check_output(["oci", *args], text=True, stdin=subprocess.DEVNULL).strip()
    if not raw:
        return {"data": []}
    return json.loads(raw)

inst = oci_json("compute", "instance", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
live = [i for i in inst if i.get("lifecycle-state") not in ("TERMINATED", "TERMINATING")]
nats = oci_json("network", "nat-gateway", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
lbs = oci_json("lb", "load-balancer", "list", "--compartment-id", tenancy, "--all", "--output", "json").get("data") or []
clusters = oci_json("ce", "cluster", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
boots = oci_json("bv", "boot-volume", "list", "--availability-domain", ad, "--compartment-id", tenancy, "--all", "--output", "json")["data"]
vols = oci_json("bv", "volume", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
gb = sum(int(x.get("size-in-gbs") or 0) for x in list(boots) + list(vols) if x.get("lifecycle-state") != "TERMINATED")
open_clusters = [c for c in clusters if c.get("lifecycle-state") not in ("DELETED", "DELETING")]
print(f"compute đang chạy: {len(live)}")
for i in live:
    cfg = i.get("shape-config") or {}
    print(f"  {i.get('display-name')} {i.get('shape')} {cfg.get('ocpus')} OCPU {cfg.get('memory-in-gbs')} GB")
print(f"NAT gateway: {len(nats)}")
print(f"load balancer: {len(lbs)}")
print(f"OKE cluster: {len(open_clusters)}")
print(f"block storage còn: {gb} GB (Always Free 200 GB)")
if live or nats or lbs or open_clusters or gb > 200:
    print("CÒN TÀI NGUYÊN CÓ THỂ TÍNH PHÍ. Kiểm tra console trước khi rời demo.")
    sys.exit(1)
print("Không còn compute, NAT, load balancer, hay cluster. Block storage nằm trong 200 GB.")
PY
