#!/usr/bin/env bash
# Create the cheapest OKE demo for deploy/k8s/vn/overlays/prod and apply the
# scaled overlay prod-oci-demo.
#
# Cost guard (home region Singapore):
# - OKE Basic only. Enhanced control plane is not created.
# - Prefer one Always Free VM.Standard.A1.Flex node, 2 OCPU / 12 GB, then 1/6.
# - If Singapore has no A1 host, fall back to the cheapest paid shape that can
#   run the demo overlay: VM.Standard.E4.Flex 1 OCPU / 12 GB.
# - Fault domain is left unset so OCI places the node where a host is free.
# - Public Kubernetes API on port 6443. This machine cannot open outbound SSH.
#   OKE Basic public API does not create a customer load balancer.
# - Worker subnet uses the existing internet gateway. No NAT gateway.
# - 50 GB boot volume. PVCs use local-path on that disk, not OCI block volumes.
# - Ingress is NodePort plus hostPort 80/443, not a second load balancer.
#
# Tear down with deploy/oci/oke-demo-down.sh when the demo is finished.
#
# Run this in a terminal. Missing OCI access opens the browser for a temporary
# login. After setup finishes, that temporary session is revoked.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck disable=SC1091
source "$ROOT/deploy/oci/oci-session.sh"
STATE_DIR="$ROOT/deploy/oci/state"
STATE_FILE="$STATE_DIR/oke-demo.env"
mkdir -p "$STATE_DIR"

TENANCY="${OCI_TENANCY_OCID:-ocid1.tenancy.oc1..aaaaaaaa32upeth552wbqm3aachdy2utr4zcki4qzfalvsijvphrlfvhpjia}"
AD="${OCI_DEMO_AD:-Rbsm:AP-SINGAPORE-1-AD-1}"
VCN_NAME="${OCI_DEMO_VCN_NAME:-oke-vcn-quick-TestCluster-6cc9d2fee}"
K8S_VERSION="${OCI_DEMO_K8S_VERSION:-v1.34.10}"
OCPUS=2
MEMORY_GB=12
NODE_SHAPE="VM.Standard.A1.Flex"
NODE_ARCH="aarch64"
BOOT_GB=50
TAG='{"project":"exchange-vn-oke-demo"}'
SSH_PUB="${OCI_DEMO_SSH_PUB:-$HOME/.ssh/id_ed25519.pub}"
SSH_KEY="${OCI_DEMO_SSH_KEY:-$HOME/.ssh/id_ed25519}"
KEEP_ON_ERROR=0
CLEANING=0

say() { printf '%s\n' "$*"; }

kv() {
  local k=$1 v=$2
  touch "$STATE_FILE"
  python3 - "$STATE_FILE" "$k" "$v" <<'PY'
import sys
path, key, val = sys.argv[1:]
lines = open(path).read().splitlines() if open(path).read() else []
# re-read properly
text = open(path).read().splitlines()
out, found = [], False
for line in text:
    if line.startswith(key + "="):
        out.append(f"{key}={val}")
        found = True
    else:
        out.append(line)
if not found:
    out.append(f"{key}={val}")
open(path, "w").write("\n".join(out) + "\n")
PY
}

on_exit() {
  local rc=$?
  if [[ "$rc" -ne 0 && "$KEEP_ON_ERROR" -eq 0 && "$CLEANING" -eq 0 ]]; then
    CLEANING=1
    say "Deploy lỗi. Đang xoá tài nguyên vừa tạo để không phát sinh phí..."
    OCI_SESSION_INHERITED=1 "$ROOT/deploy/oci/oke-demo-down.sh" || true
  fi
  oci_session_revoke
  exit "$rc"
}
trap on_exit EXIT

need_oci
command -v kubectl >/dev/null
[[ -f "$SSH_PUB" && -f "$SSH_KEY" ]]

say "Kiểm tra hạn Always Free trước khi tạo gì."
python3 - "$TENANCY" "$AD" "$OCPUS" "$MEMORY_GB" "$BOOT_GB" <<'PY'
import json, subprocess, sys
tenancy, ad, ocpus, mem, boot = sys.argv[1:]
ocpus, mem, boot = int(ocpus), int(mem), int(boot)

def oci(*args):
    raw = subprocess.check_output(["oci", *args], text=True, stdin=subprocess.DEVNULL).strip()
    if not raw:
        return {"data": []}
    return json.loads(raw)

inst = oci("compute", "instance", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
live = [i for i in inst if i.get("lifecycle-state") not in ("TERMINATED", "TERMINATING")]
used_cpu = 0.0
used_mem = 0.0
for i in live:
    name = i.get("display-name") or ""
    shape = i.get("shape") or ""
    cfg = i.get("shape-config") or {}
    cpu = float(cfg.get("ocpus") or 0)
    ram = float(cfg.get("memory-in-gbs") or 0)
    allowed = (
        name.startswith("oke-")
        and (
            (shape == "VM.Standard.A1.Flex" and cpu <= 2 and ram <= 12)
            or (shape == "VM.Standard.E4.Flex" and cpu <= 1 and ram <= 12)
        )
    )
    if not allowed:
        raise SystemExit(f"Đang có máy ngoài demo ({name} {shape}). Dừng để khỏi tính phí.")
    used_cpu += cpu
    used_mem += ram
if len(live) > 1:
    raise SystemExit(f"Đang có {len(live)} máy demo. Chỉ giữ một node.")
boots = oci("bv", "boot-volume", "list", "--availability-domain", ad, "--compartment-id", tenancy, "--all", "--output", "json")["data"]
vols = oci("bv", "volume", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
gb = sum(int(x.get("size-in-gbs") or 0) for x in boots + vols if x.get("lifecycle-state") != "TERMINATED")
extra = 0 if used_cpu else boot
if gb + extra > 200:
    raise SystemExit(f"Block storage {gb} GB + boot {extra} GB vượt 200 GB Always Free.")
nats = oci("network", "nat-gateway", "list", "--compartment-id", tenancy, "--all", "--output", "json")["data"]
if nats:
    raise SystemExit("Tenancy đang có NAT Gateway. Dừng. NAT tính tiền theo giờ.")
print(f"baseline block={gb}GB a1_cpu={used_cpu} a1_mem={used_mem}")
open("/tmp/oke-demo-baseline.txt","w").write(
    "BOOTS=" + ",".join(x["id"] for x in boots) + "\n" +
    "VOLS=" + ",".join(x["id"] for x in vols) + "\n"
)
PY
# shellcheck disable=SC1091
source /tmp/oke-demo-baseline.txt
kv PREEXISTING_BOOT_IDS "$BOOTS"
kv PREEXISTING_VOLUME_IDS "$VOLS"

say "Dùng VCN và internet gateway có sẵn. Không tạo NAT."
VCN="$(oci network vcn list --compartment-id "$TENANCY" --all --query "data[?\"display-name\"=='${VCN_NAME}'].id | [0]" --raw-output)"
[[ -n "$VCN" && "$VCN" != "null" ]]
IGW="$(oci network internet-gateway list --compartment-id "$TENANCY" --vcn-id "$VCN" --all --query 'data[0].id' --raw-output)"
[[ -n "$IGW" && "$IGW" != "null" ]]
SVCLB="$(oci network subnet list --compartment-id "$TENANCY" --vcn-id "$VCN" --all --query "data[?contains(\"display-name\", 'svclbsubnet')].id | [0]" --raw-output)"

say "Subnet public cho worker (route chỉ tới internet gateway)."
SUBNET_ID="$(oci network subnet list --compartment-id "$TENANCY" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='exchange-vn-oke-demo-workers'].id | [0]" --raw-output || true)"
if [[ -z "$SUBNET_ID" || "$SUBNET_ID" == "null" ]]; then
  python3 - "$STATE_DIR" <<'PY'
import json, sys
from pathlib import Path
d = Path(sys.argv[1])
ingress = [
  {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 22, "max": 22}}},
  {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 80, "max": 80}}},
  {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 443, "max": 443}}},
  {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 6443, "max": 6443}}},
  {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 30000, "max": 32767}}},
  {"protocol": "all", "source": "10.0.0.0/16", "isStateless": False},
  {"protocol": "1", "source": "0.0.0.0/0", "isStateless": False, "icmpOptions": {"type": 3, "code": 4}},
]
egress = [{"protocol": "all", "destination": "0.0.0.0/0", "isStateless": False}]
(d / "sl-ingress.json").write_text(json.dumps(ingress))
(d / "sl-egress.json").write_text(json.dumps(egress))
PY
  SECURITY_LIST_ID="$(oci network security-list create \
    --compartment-id "$TENANCY" \
    --vcn-id "$VCN" \
    --display-name exchange-vn-oke-demo-sl \
    --ingress-security-rules "file://${STATE_DIR}/sl-ingress.json" \
    --egress-security-rules "file://${STATE_DIR}/sl-egress.json" \
    --freeform-tags "$TAG" \
    --wait-for-state AVAILABLE --max-wait-seconds 180 \
    --query 'data.id' --raw-output)"
  kv SECURITY_LIST_ID "$SECURITY_LIST_ID"
  ROUTE_TABLE_ID="$(oci network route-table create \
    --compartment-id "$TENANCY" \
    --vcn-id "$VCN" \
    --display-name exchange-vn-oke-demo-rt \
    --route-rules "[{\"destination\":\"0.0.0.0/0\",\"destinationType\":\"CIDR_BLOCK\",\"networkEntityId\":\"${IGW}\"}]" \
    --freeform-tags "$TAG" \
    --wait-for-state AVAILABLE --max-wait-seconds 180 \
    --query 'data.id' --raw-output)"
  kv ROUTE_TABLE_ID "$ROUTE_TABLE_ID"
  SUBNET_ID="$(oci network subnet create \
    --compartment-id "$TENANCY" \
    --vcn-id "$VCN" \
    --display-name exchange-vn-oke-demo-workers \
    --cidr-block 10.0.40.0/24 \
    --dns-label exchdemo \
    --prohibit-public-ip-on-vnic false \
    --route-table-id "$ROUTE_TABLE_ID" \
    --security-list-ids "[\"${SECURITY_LIST_ID}\"]" \
    --freeform-tags "$TAG" \
    --wait-for-state AVAILABLE --max-wait-seconds 180 \
    --query 'data.id' --raw-output)"
fi
kv SUBNET_ID "$SUBNET_ID"
if [[ -z "$SVCLB" || "$SVCLB" == "null" ]]; then
  SVCLB="$SUBNET_ID"
fi
if [[ -z "${SECURITY_LIST_ID:-}" || "$SECURITY_LIST_ID" == "null" ]]; then
  SECURITY_LIST_ID="$(oci network subnet get --subnet-id "$SUBNET_ID" --query 'data."security-list-ids"[0]' --raw-output)"
  kv SECURITY_LIST_ID "$SECURITY_LIST_ID"
fi
say "Mở cổng 80/443 trên security list demo để tên miền vào HTTPS."
python3 - "$SECURITY_LIST_ID" "$STATE_DIR" <<'PY'
import json, subprocess, sys
sl, state = sys.argv[1:]
raw = subprocess.check_output(["oci", "network", "security-list", "get", "--security-list-id", sl, "--output", "json"], text=True, stdin=subprocess.DEVNULL)
ingress = json.loads(raw)["data"].get("ingress-security-rules") or []

def has_port(port):
    for rule in ingress:
        if rule.get("protocol") != "6":
            continue
        rng = ((rule.get("tcp-options") or {}).get("destination-port-range") or {})
        if rng.get("min") == port and rng.get("max") == port:
            return True
    return False

changed = False
for port in (80, 443):
    if not has_port(port):
        ingress.append({
            "protocol": "6",
            "source": "0.0.0.0/0",
            "isStateless": False,
            "tcpOptions": {"destinationPortRange": {"min": port, "max": port}},
        })
        changed = True
if changed:
    path = f"{state}/sl-ingress-web.json"
    open(path, "w").write(json.dumps(ingress))
    subprocess.check_call([
        "oci", "network", "security-list", "update",
        "--security-list-id", sl,
        "--ingress-security-rules", f"file://{path}",
    ], stdin=subprocess.DEVNULL)
PY

LB_BEFORE="$(oci lb load-balancer list --compartment-id "$TENANCY" --all --query 'data[].id' --raw-output | tr '\n' ' ')"
NAT_BEFORE="$(oci network nat-gateway list --compartment-id "$TENANCY" --all --query 'length(data)' --raw-output)"

CLUSTER_ID="$(oci ce cluster list --compartment-id "$TENANCY" --all --query "data[?name=='exchange-vn-oke-demo' && \"lifecycle-state\"!='DELETED'].id | [0]" --raw-output || true)"
if [[ -z "$CLUSTER_ID" || "$CLUSTER_ID" == "null" ]]; then
  say "Tạo OKE Basic, API public cổng 6443, Flannel. Không tạo load balancer."
  oci ce cluster create \
    --compartment-id "$TENANCY" \
    --name exchange-vn-oke-demo \
    --vcn-id "$VCN" \
    --kubernetes-version "$K8S_VERSION" \
    --type BASIC_CLUSTER \
    --endpoint-subnet-id "$SUBNET_ID" \
    --endpoint-public-ip-enabled true \
    --service-lb-subnet-ids "[\"${SVCLB}\"]" \
    --cluster-pod-network-options '[{"cniType":"FLANNEL_OVERLAY"}]' \
    --freeform-tags "$TAG" \
    --wait-for-state SUCCEEDED --max-wait-seconds 1800 \
    --output json >"$STATE_DIR/cluster-create.json"
  CLUSTER_ID="$(python3 -c '
import json,sys
d=json.load(open(sys.argv[1]))
data=d.get("data") or {}
for res in data.get("resources") or []:
    if res.get("entity-type") == "cluster" and res.get("identifier"):
        print(res["identifier"]); raise SystemExit
ident = data.get("id") or ""
if ident.startswith("ocid1.cluster."):
    print(ident); raise SystemExit
print("")
' "$STATE_DIR/cluster-create.json")"
fi
kv CLUSTER_ID "$CLUSTER_ID"
say "Cluster: $CLUSTER_ID"
[[ "$CLUSTER_ID" == ocid1.cluster.* ]]

LB_AFTER="$(oci lb load-balancer list --compartment-id "$TENANCY" --all --query 'data[].id' --raw-output | tr '\n' ' ')"
NAT_AFTER="$(oci network nat-gateway list --compartment-id "$TENANCY" --all --query 'length(data)' --raw-output)"
if [[ "$LB_AFTER" != "$LB_BEFORE" || "$NAT_AFTER" != "$NAT_BEFORE" ]]; then
  say "Cluster vừa tạo load balancer hoặc NAT. Dừng và xoá." >&2
  exit 1
fi

pick_node_image() {
  local arch=$1
  IMAGE_ID="$(oci ce node-pool-options get --node-pool-option-id all --compartment-id "$TENANCY" --output json | python3 -c '
import json,sys
arch, ver = sys.argv[1], sys.argv[2]
xs=[]
for src in json.load(sys.stdin)["data"]["sources"]:
    name=src.get("source-name") or ""
    if "Oracle-Linux-9" not in name or ver not in name or "GPU" in name:
        continue
    is_arm="aarch64" in name
    if arch=="aarch64" and is_arm:
        xs.append(name)
    if arch=="x86_64" and not is_arm:
        xs.append(name)
xs=sorted(xs)
print(xs[-1] if xs else "")
' "$arch" "${K8S_VERSION#v}")"
  [[ -n "$IMAGE_ID" ]]
  IMAGE_OCID="$(oci ce node-pool-options get --node-pool-option-id all --compartment-id "$TENANCY" \
    --query "data.sources[?\"source-name\"=='${IMAGE_ID}'].\"image-id\" | [0]" --raw-output)"
  say "Image node: $IMAGE_ID"
}

write_node_files() {
  python3 - "$STATE_DIR" "$SSH_PUB" "$IMAGE_OCID" "$AD" "$SUBNET_ID" "$OCPUS" "$MEMORY_GB" <<'PY'
import json, sys
from pathlib import Path
state, pub, image, ad, subnet, ocpus, mem = sys.argv[1:]
d = Path(state)
key = Path(pub).read_text().strip()
(d / "node-metadata.json").write_text(json.dumps({"ssh_authorized_keys": key}))
(d / "node-source.json").write_text(json.dumps({
    "sourceType": "IMAGE",
    "imageId": image,
    "bootVolumeSizeInGBs": 50,
}))
(d / "node-shape.json").write_text(json.dumps({"ocpus": float(ocpus), "memoryInGBs": float(mem)}))
(d / "node-labels.json").write_text(json.dumps([
    {"key": "pool", "value": "demo"},
    {"key": "topology.kubernetes.io/region", "value": "vn"},
]))
# Omit faultDomains so OCI places the node in whichever fault domain has capacity.
(d / "placement.json").write_text(json.dumps([{
    "availabilityDomain": ad,
    "subnetId": subnet,
}]))
PY
}

pick_node_image "$NODE_ARCH"
write_node_files

node_ready() {
  local id=$1
  python3 - "$id" <<'PY'
import json, subprocess, sys
pool = json.loads(subprocess.check_output([
    "oci", "ce", "node-pool", "get", "--node-pool-id", sys.argv[1], "--output", "json"], text=True, stdin=subprocess.DEVNULL))["data"]
nodes = pool.get("nodes") or []
for n in nodes:
    if n.get("lifecycle-state") == "ACTIVE" and (n.get("public-ip") or n.get("id")):
        print(n.get("id") or "")
        print(n.get("public-ip") or "")
        print(n.get("private-ip") or "")
        raise SystemExit(0)
err = " ".join(json.dumps(n.get("node-error") or "") for n in nodes)
state = pool.get("lifecycle-state") or ""
if state in ("FAILED",) or any((n.get("lifecycle-state") == "ERROR") for n in nodes):
    print("ERROR", err)
    raise SystemExit(2)
print("WAIT", state, len(nodes))
raise SystemExit(1)
PY
}

create_pool() {
  say "Tạo node pool ${NODE_SHAPE} ${OCPUS} OCPU / ${MEMORY_GB} GB, OCI tự chọn fault domain"
  local out="$STATE_DIR/nodepool-create.json"
  if ! oci ce node-pool create \
    --compartment-id "$TENANCY" \
    --cluster-id "$CLUSTER_ID" \
    --name exchange-vn-oke-demo \
    --node-shape "$NODE_SHAPE" \
    --node-shape-config "file://${STATE_DIR}/node-shape.json" \
    --node-source-details "file://${STATE_DIR}/node-source.json" \
    --placement-configs "file://${STATE_DIR}/placement.json" \
    --node-metadata "file://${STATE_DIR}/node-metadata.json" \
    --initial-node-labels "file://${STATE_DIR}/node-labels.json" \
    --ssh-public-key "$(cat "$SSH_PUB")" \
    --kubernetes-version "$K8S_VERSION" \
    --size 1 \
    --freeform-tags "$TAG" \
    --output json >"$out"; then
    return 2
  fi
  NODE_POOL_ID="$(python3 -c '
import json,sys
d=json.load(open(sys.argv[1]))
data=d.get("data") or {}
for res in data.get("resources") or []:
    if res.get("entity-type") in ("nodepool", "nodePool") and res.get("identifier"):
        print(res["identifier"]); raise SystemExit
ident = data.get("id") or ""
if ident.startswith("ocid1.nodepool."):
    print(ident); raise SystemExit
print("")
' "$out")"
  local wr=""
  if [[ "$NODE_POOL_ID" != ocid1.nodepool.* ]]; then
    wr="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("opc-work-request-id") or "")' "$out")"
    if [[ -n "$wr" ]]; then
      local j
      for j in $(seq 1 12); do
        NODE_POOL_ID="$(oci ce work-request get --work-request-id "$wr" --query "data.resources[?\"entity-type\"=='nodepool'].identifier | [0]" --raw-output || true)"
        local st
        st="$(oci ce work-request get --work-request-id "$wr" --query 'data.status' --raw-output || true)"
        say "  work request $st pool=${NODE_POOL_ID:-none}"
        if [[ "$st" == "FAILED" ]]; then
          local logs
          logs="$(oci ce work-request-log-entry list --compartment-id "$TENANCY" --work-request-id "$wr" --all --output json || true)"
          if [[ "$NODE_POOL_ID" == ocid1.nodepool.* ]]; then
            oci ce node-pool delete --node-pool-id "$NODE_POOL_ID" --force --wait-for-state SUCCEEDED --max-wait-seconds 1200 || true
          fi
          NODE_POOL_ID=""
          if printf '%s' "$logs" | grep -qi 'capacity'; then
            return 1
          fi
          say "$logs" >&2
          return 2
        fi
        if [[ "$st" == "SUCCEEDED" && "$NODE_POOL_ID" == ocid1.nodepool.* ]]; then
          break
        fi
        sleep 5
      done
    fi
  fi
  if [[ "$NODE_POOL_ID" != ocid1.nodepool.* ]]; then
    return 2
  fi
  kv NODE_POOL_ID "$NODE_POOL_ID"
  local i rc line
  for i in $(seq 1 40); do
    set +e
    line="$(node_ready "$NODE_POOL_ID" 2>&1)"
    rc=$?
    set -e
    say "  node attempt $i: $line"
    if [[ "$rc" -eq 0 ]]; then
      INSTANCE_ID="$(printf '%s\n' "$line" | sed -n '1p')"
      PUBLIC_IP="$(printf '%s\n' "$line" | sed -n '2p')"
      kv INSTANCE_ID "$INSTANCE_ID"
      kv PUBLIC_IP "$PUBLIC_IP"
      return 0
    fi
    if [[ "$rc" -eq 2 ]]; then
      if printf '%s' "$line" | grep -qi 'capacity'; then
        oci ce node-pool delete --node-pool-id "$NODE_POOL_ID" --force --wait-for-state SUCCEEDED --max-wait-seconds 1200 || true
        NODE_POOL_ID=""
        return 1
      fi
      return 2
    fi
    sleep 20
  done
  return 1
}

NODE_POOL_ID="$(oci ce node-pool list --compartment-id "$TENANCY" --cluster-id "$CLUSTER_ID" --all --query "data[?name=='exchange-vn-oke-demo'].id | [0]" --raw-output || true)"
if [[ -n "$NODE_POOL_ID" && "$NODE_POOL_ID" != "null" ]]; then
  kv NODE_POOL_ID "$NODE_POOL_ID"
  set +e
  line="$(node_ready "$NODE_POOL_ID" 2>&1)"
  rc=$?
  set -e
  if [[ "$rc" -eq 0 ]]; then
    INSTANCE_ID="$(printf '%s\n' "$line" | sed -n '1p')"
    PUBLIC_IP="$(printf '%s\n' "$line" | sed -n '2p')"
    kv INSTANCE_ID "$INSTANCE_ID"
    kv PUBLIC_IP "$PUBLIC_IP"
  else
    say "Node pool cũ chưa có node chạy. Xoá rồi tạo lại."
    oci ce node-pool delete --node-pool-id "$NODE_POOL_ID" --force --wait-for-state SUCCEEDED --max-wait-seconds 1200 || true
    NODE_POOL_ID=""
  fi
fi

if [[ -z "${PUBLIC_IP:-}" && -z "${INSTANCE_ID:-}" ]]; then
  ok=0
  shapes=("VM.Standard.A1.Flex aarch64 2 12" "VM.Standard.A1.Flex aarch64 1 6" "VM.Standard.E4.Flex x86_64 1 12")
  for shape in "${shapes[@]}"; do
    NODE_SHAPE="${shape%% *}"
    rest="${shape#* }"
    NODE_ARCH="${rest%% *}"
    rest="${rest#* }"
    OCPUS="${rest%% *}"
    MEMORY_GB="${rest##* }"
    pick_node_image "$NODE_ARCH"
    write_node_files
    say "Thử ${NODE_SHAPE} ${OCPUS} OCPU / ${MEMORY_GB} GB, không chỉ định fault domain"
    set +e
    create_pool
    rc=$?
    set -e
    if [[ "$rc" -eq 0 ]]; then
      ok=1
      break
    fi
    if [[ "$rc" -eq 2 ]]; then
      say "Tạo node pool lỗi không phải hết chỗ." >&2
      exit 1
    fi
    if [[ -n "${NODE_POOL_ID:-}" ]]; then
      oci ce node-pool delete --node-pool-id "$NODE_POOL_ID" --force --wait-for-state SUCCEEDED --max-wait-seconds 1200 || true
      NODE_POOL_ID=""
    fi
  done
  if [[ "$ok" -ne 1 ]]; then
    say "Singapore hết chỗ A1 và cả E4.Flex 1 OCPU / 12 GB." >&2
    exit 1
  fi
fi

if [[ -z "${PUBLIC_IP:-}" ]]; then
  PUBLIC_IP="$(oci compute instance list-vnics --instance-id "$INSTANCE_ID" --query 'data[0]."public-ip"' --raw-output)"
  kv PUBLIC_IP "$PUBLIC_IP"
fi
[[ -n "$PUBLIC_IP" && "$PUBLIC_IP" != "null" ]]
say "Node public IP: $PUBLIC_IP"

# Confirm the running shape is the free A1 node or the cheap E4 fallback.
python3 - "$INSTANCE_ID" <<'PY'
import json, subprocess, sys
inst = json.loads(subprocess.check_output(["oci","compute","instance","get","--instance-id",sys.argv[1],"--output","json"], text=True, stdin=subprocess.DEVNULL))["data"]
cfg = inst.get("shape-config") or {}
shape = inst.get("shape")
cpu = float(cfg.get("ocpus") or 0)
ram = float(cfg.get("memory-in-gbs") or 0)
ok = (
    (shape == "VM.Standard.A1.Flex" and cpu <= 2 and ram <= 12)
    or (shape == "VM.Standard.E4.Flex" and cpu <= 1 and ram <= 12)
)
if not ok:
    raise SystemExit(f"Shape lệch demo: {shape} {cfg}")
print("shape ok", shape, cpu, ram)
if shape == "VM.Standard.E4.Flex":
    print("paid fallback E4.Flex 1 OCPU / 12 GB, about USD 0.043/hour")
PY

# Node is running. Keep it if later apply fails so the paid VM is not torn down mid-debug.
KEEP_ON_ERROR=1

say "Dùng API Kubernetes public cổng 6443. Máy này không mở được SSH ra ngoài."
ENDPOINT="$(oci ce cluster get --cluster-id "$CLUSTER_ID" --query 'data.endpoints."public-endpoint"' --raw-output)"
[[ -n "$ENDPOINT" && "$ENDPOINT" != "null" ]]
kv PUBLIC_ENDPOINT "$ENDPOINT"
rm -f "$STATE_DIR/kubeconfig"
oci ce cluster create-kubeconfig --cluster-id "$CLUSTER_ID" --file "$STATE_DIR/kubeconfig" --token-version 2.0.0 --kube-endpoint PUBLIC_ENDPOINT
pin_kubeconfig_default "$STATE_DIR/kubeconfig"

export KUBECONFIG="$STATE_DIR/kubeconfig"
kubectl get nodes
kubectl wait --for=condition=Ready node --all --timeout=300s
kubectl label node --all pool=demo topology.kubernetes.io/region=vn --overwrite

say "PVC trên đĩa boot (local-path), không tạo block volume OCI."
# CRI-O on OKE rejects short image names such as rancher/local-path-provisioner.
curl -fsSL https://raw.githubusercontent.com/rancher/local-path-provisioner/v0.0.30/deploy/local-path-storage.yaml \
  | sed 's|image: rancher/local-path-provisioner:|image: docker.io/rancher/local-path-provisioner:|' \
  | kubectl apply -f -
kubectl -n local-path-storage rollout status deploy/local-path-provisioner --timeout=180s
if kubectl get sc oci-bv >/dev/null 2>&1; then
  kubectl annotate sc oci-bv storageclass.kubernetes.io/is-default-class=false --overwrite
fi
kubectl annotate sc local-path storageclass.kubernetes.io/is-default-class=true --overwrite

say "Ingress NodePort, không tạo LoadBalancer. Gắn hostPort 80/443 trên node."
kubectl apply -f https://raw.githubusercontent.com/kubernetes/ingress-nginx/controller-v1.12.1/deploy/static/provider/baremetal/deploy.yaml
kubectl -n ingress-nginx rollout status deploy/ingress-nginx-controller --timeout=240s
kubectl -n ingress-nginx patch deploy ingress-nginx-controller --type=json -p='[
  {"op":"add","path":"/spec/template/spec/containers/0/ports/0/hostPort","value":80},
  {"op":"add","path":"/spec/template/spec/containers/0/ports/1/hostPort","value":443}
]' || kubectl -n ingress-nginx patch deploy ingress-nginx-controller --type=json -p='[
  {"op":"replace","path":"/spec/template/spec/containers/0/ports/0/hostPort","value":80},
  {"op":"replace","path":"/spec/template/spec/containers/0/ports/1/hostPort","value":443}
]'
kubectl -n ingress-nginx rollout status deploy/ingress-nginx-controller --timeout=180s
kubectl label ns ingress-nginx exchange.vn/ingress=allow --overwrite

say "Cài CloudNativePG rồi apply overlay prod đã thu nhỏ."
kubectl apply --server-side --force-conflicts -f https://raw.githubusercontent.com/cloudnative-pg/cloudnative-pg/release-1.25/releases/cnpg-1.25.1.yaml
kubectl wait --for=condition=Established crd/clusters.postgresql.cnpg.io --timeout=180s
kubectl -n cnpg-system rollout status deploy/cnpg-controller-manager --timeout=240s || true
kubectl label ns cnpg-system exchange.vn/cnpg=allow --overwrite || true

kubectl kustomize --load-restrictor LoadRestrictionsNone "$ROOT/deploy/k8s/vn/overlays/prod-oci-demo" | kubectl apply -f -
kubectl label node --all pool=demo topology.kubernetes.io/region=vn --overwrite

if kubectl get svc -A -o json | python3 -c 'import json,sys; d=json.load(sys.stdin); bad=[i["metadata"]["name"] for i in d["items"] if i["spec"].get("type")=="LoadBalancer"]; print("\n".join(bad)); raise SystemExit(1 if bad else 0)'; then
  :
else
  say "Có Service LoadBalancer. Xoá để khỏi tạo LB tính phí." >&2
  kubectl get svc -A -o json | python3 -c '
import json,sys,subprocess
d=json.load(sys.stdin)
for i in d["items"]:
    if i["spec"].get("type")=="LoadBalancer":
        ns=i["metadata"]["namespace"]; name=i["metadata"]["name"]
        subprocess.check_call(["kubectl","-n",ns,"delete","svc",name])
'
  exit 1
fi

python3 - "$TENANCY" "$BOOTS" "$VOLS" <<'PY'
import json, subprocess, sys
tenancy, boots, vols = sys.argv[1:]
pre_b=set(x for x in boots.split(",") if x)
pre_v=set(x for x in vols.split(",") if x)
def oci(*a):
    raw = subprocess.check_output(["oci", *a], text=True, stdin=subprocess.DEVNULL).strip()
    if not raw:
        return {"data": []}
    return json.loads(raw)
now_v=oci("bv","volume","list","--compartment-id",tenancy,"--all","--output","json")["data"]
extra=[v for v in now_v if v["id"] not in pre_v and v.get("lifecycle-state")!="TERMINATED"]
if extra:
    print("Có block volume mới, sẽ tính phí nếu vượt 200 GB:")
    for v in extra:
        print(v.get("display-name"), v.get("size-in-gbs"), v["id"])
    raise SystemExit(1)
print("Không tạo block volume mới.")
PY

NODEPORT="$(kubectl -n ingress-nginx get svc ingress-nginx-controller -o jsonpath='{.spec.ports[?(@.port==80)].nodePort}')"
say "Deploy xong."
say "  Node:  http://${PUBLIC_IP}:${NODEPORT}"
say "  HTTPS tạm: https://${PUBLIC_IP}.sslip.io  (sau khi gắn chứng thư)"
say "  Tên miền Cloudflare qua Tunnel: $ROOT/deploy/bind-domain.sh demo <tên-miền>"
say "  Kubeconfig: $STATE_FILE và $STATE_DIR/kubeconfig"
say "  Xoá toàn bộ để ngừng phí: $ROOT/deploy/oci/oke-demo-down.sh"
kubectl get nodes
kubectl -n exchange-vn get pods
