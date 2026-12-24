#!/usr/bin/env bash
# Paid OKE cluster for deploy/k8s/vn/overlays/prod-oci.
#
# Four node pools (edge, trade, data, custody), private API, NAT for the
# workers, and a public load balancer in front of ingress-nginx.
# Sized for the 10-million-account budget in docs/spec/12-scale-k8s.md:
# one Postgres primary, sequencer fixed at 2, edge scales out.
#
# This path does not use the Always Free A1 quota and does not call
# oke-demo-down.sh. A failed run leaves what it created. Tear it down with
# deploy/oci/oke-prod-down.sh.
#
# Required: OCI_PROD_CONFIRM=yes
# Secrets, outside git: deploy/oci/state/secrets/*.yaml
#
# Run this in a terminal. Missing OCI access opens the browser for a temporary
# login. After setup finishes, that temporary session is revoked.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck disable=SC1091
source "$ROOT/deploy/oci/oci-session.sh"
STATE_DIR="$ROOT/deploy/oci/state"
STATE_FILE="$STATE_DIR/oke-prod.env"
SECRETS_DIR="${OCI_PROD_SECRETS_DIR:-$STATE_DIR/secrets}"
KUBECONFIG_PATH="$STATE_DIR/oke-prod.kubeconfig"
SSH_SOCK="$STATE_DIR/oke-prod-ssh.sock"
LOCAL_API_PORT="${OCI_PROD_API_PORT:-6444}"
mkdir -p "$STATE_DIR"

TENANCY="${OCI_TENANCY_OCID:-ocid1.tenancy.oc1..aaaaaaaa32upeth552wbqm3aachdy2utr4zcki4qzfalvsijvphrlfvhpjia}"
COMPARTMENT="${OCI_PROD_COMPARTMENT:-$TENANCY}"
SHAPE="${OCI_PROD_SHAPE:-VM.Standard.E4.Flex}"
CLUSTER_TYPE="${OCI_PROD_CLUSTER_TYPE:-ENHANCED_CLUSTER}"
K8S_VERSION="${OCI_PROD_K8S_VERSION:-v1.34.10}"
EDGE_SIZE="${OCI_PROD_EDGE_SIZE:-6}"
TRADE_SIZE="${OCI_PROD_TRADE_SIZE:-2}"
DATA_SIZE="${OCI_PROD_DATA_SIZE:-3}"
CUSTODY_SIZE="${OCI_PROD_CUSTODY_SIZE:-3}"
SSH_PUB="${OCI_PROD_SSH_PUB:-$HOME/.ssh/id_ed25519.pub}"
SSH_KEY="${OCI_PROD_SSH_KEY:-$HOME/.ssh/id_ed25519}"
TAG='{"project":"exchange-vn-oke-prod","ledger":"vn"}'
NAME="exchange-vn-oke-prod"

VCN_CIDR="10.20.0.0/16"
BASTION_CIDR="10.20.0.0/24"
API_CIDR="10.20.1.0/28"
LB_CIDR="10.20.2.0/24"
WORKER_CIDR="10.20.16.0/20"

say() { printf '%s\n' "$*" >&2; }

kv() {
  local k=$1 v=$2
  touch "$STATE_FILE"
  python3 - "$STATE_FILE" "$k" "$v" <<'PY'
import sys
path, key, val = sys.argv[1:]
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

qid() {
  local result
  result="$(oci "$@" 2>/dev/null || true)"
  if [[ -z "$result" || "$result" == "null" ]]; then
    printf ''
  else
    printf '%s' "$result"
  fi
}

require_confirm() {
  if [[ "${OCI_PROD_CONFIRM:-}" != "yes" ]]; then
    say "Cụm này tính phí: control plane Enhanced, NAT, load balancer, và 14 node E4." >&2
    say "Đặt OCI_PROD_CONFIRM=yes để tạo. Gỡ bằng deploy/oci/oke-prod-down.sh." >&2
    exit 1
  fi
}

require_tools() {
  need_oci
  command -v kubectl >/dev/null
  command -v python3 >/dev/null
  [[ -f "$SSH_PUB" && -f "$SSH_KEY" ]]
}

require_secrets() {
  python3 - "$SECRETS_DIR" <<'PY'
import sys
from pathlib import Path
root = Path(sys.argv[1])
need = {
    "exchange-vn.yaml": "exchange-vn",
    "postgres-roles.yaml": "postgres-roles",
    "exchange-vn-object.yaml": "exchange-vn-object",
    "mpc-material.yaml": "mpc-material",
    "sequencer-tls.yaml": "sequencer-tls",
    "edge-api-tls.yaml": "edge-api-tls",
}
banned = (
    "CHANGE_ME",
    "CHANGE_ME_DEV_ONLY",
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
)
if not root.is_dir():
    sys.exit(f"Thiếu thư mục secret {root}. Xem deploy/k8s/vn/overlays/prod-oci/README.md")
missing = [name for name in need if not (root / name).is_file()]
if missing:
    sys.exit("Thiếu file secret: " + ", ".join(missing))
for name, expected in need.items():
    text = (root / name).read_text()
    for token in banned:
        if token in text:
            sys.exit(f"{name} còn giá trị mẫu ({token[:12]}…). Điền secret thật.")
    if f"name: {expected}" not in text:
        sys.exit(f"{name} phải có metadata.name {expected}")
    if "namespace: exchange-vn" not in text:
        sys.exit(f"{name} phải đặt namespace: exchange-vn")
print(f"secrets ok ({len(need)} file)")
PY
}

discover_place() {
  AD="$(oci iam availability-domain list --compartment-id "$TENANCY" --query 'data[0].name' --raw-output)"
  [[ -n "$AD" && "$AD" != "null" ]]
  REGION="$(python3 -c 'import sys; ad=sys.argv[1]; print(ad.split(":",1)[1].rsplit("-AD-",1)[0].lower())' "$AD")"
  export OCI_CLI_REGION="$REGION"
  kv AD "$AD"
  kv REGION "$REGION"
  say "Region $REGION, AD $AD"
}

record_volume_baseline() {
  python3 - "$COMPARTMENT" "$AD" "$STATE_DIR/prod-volume-baseline.txt" <<'PY'
import json, subprocess, sys
compartment, ad, path = sys.argv[1:]

def oci(*args):
    raw = subprocess.check_output(["oci", *args], text=True, stdin=subprocess.DEVNULL).strip()
    return json.loads(raw) if raw else {"data": []}

boots = oci("bv", "boot-volume", "list", "--availability-domain", ad, "--compartment-id", compartment, "--all", "--output", "json")["data"]
vols = oci("bv", "volume", "list", "--compartment-id", compartment, "--all", "--output", "json")["data"]
ids = [row["id"] for row in list(boots) + list(vols) if row.get("id")]
open(path, "w").write("\n".join(ids) + "\n")
print(f"baseline volumes {len(ids)}")
PY
}

ensure_network() {
  say "Tạo VCN riêng cho production. Không đụng VCN của demo."
  VCN="$(qid network vcn list --compartment-id "$COMPARTMENT" --all --query "data[?\"display-name\"=='${NAME}-vcn'].id | [0]" --raw-output)"
  if [[ -z "$VCN" ]]; then
    VCN="$(oci network vcn create \
      --compartment-id "$COMPARTMENT" \
      --display-name "${NAME}-vcn" \
      --cidr-blocks "[\"${VCN_CIDR}\"]" \
      --dns-label exchprod \
      --freeform-tags "$TAG" \
      --wait-for-state AVAILABLE --max-wait-seconds 180 \
      --query 'data.id' --raw-output)"
  fi
  kv VCN_ID "$VCN"

  IGW="$(qid network internet-gateway list --compartment-id "$COMPARTMENT" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='${NAME}-igw'].id | [0]" --raw-output)"
  if [[ -z "$IGW" ]]; then
    IGW="$(oci network internet-gateway create \
      --compartment-id "$COMPARTMENT" \
      --vcn-id "$VCN" \
      --display-name "${NAME}-igw" \
      --is-enabled true \
      --freeform-tags "$TAG" \
      --wait-for-state AVAILABLE --max-wait-seconds 180 \
      --query 'data.id' --raw-output)"
  fi
  kv IGW_ID "$IGW"

  NAT="$(qid network nat-gateway list --compartment-id "$COMPARTMENT" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='${NAME}-nat'].id | [0]" --raw-output)"
  if [[ -z "$NAT" ]]; then
    NAT="$(oci network nat-gateway create \
      --compartment-id "$COMPARTMENT" \
      --vcn-id "$VCN" \
      --display-name "${NAME}-nat" \
      --freeform-tags "$TAG" \
      --wait-for-state AVAILABLE --max-wait-seconds 180 \
      --query 'data.id' --raw-output)"
  fi
  kv NAT_ID "$NAT"

  python3 - "$STATE_DIR" "$REGION" <<'PY'
import json, subprocess, sys
state, region = sys.argv[1:]
raw = subprocess.check_output(["oci", "network", "service", "list", "--output", "json"], text=True, stdin=subprocess.DEVNULL)
rows = json.loads(raw)["data"]
want = None
for row in rows:
    if "oracle services network" in (row.get("name") or "").lower():
        want = row
        break
if want is None:
    raise SystemExit("Không tìm thấy service gateway OCI trong region " + region)
open(f"{state}/sgw-service.json", "w").write(json.dumps([{"serviceId": want["id"]}]))
open(f"{state}/sgw-cidr.txt", "w").write(want["cidr-block"])
PY
  SGW="$(qid network service-gateway list --compartment-id "$COMPARTMENT" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='${NAME}-sgw'].id | [0]" --raw-output)"
  if [[ -z "$SGW" ]]; then
    SGW="$(oci network service-gateway create \
      --compartment-id "$COMPARTMENT" \
      --vcn-id "$VCN" \
      --display-name "${NAME}-sgw" \
      --services "file://${STATE_DIR}/sgw-service.json" \
      --freeform-tags "$TAG" \
      --wait-for-state AVAILABLE --max-wait-seconds 180 \
      --query 'data.id' --raw-output)"
  fi
  kv SGW_ID "$SGW"
  SGW_CIDR="$(cat "$STATE_DIR/sgw-cidr.txt")"

  python3 - "$STATE_DIR" "$VCN_CIDR" "$BASTION_CIDR" "$WORKER_CIDR" "$API_CIDR" "$LB_CIDR" "$IGW" "$NAT" "$SGW" "$SGW_CIDR" <<'PY'
import json, sys
from pathlib import Path
state, vcn, bastion, workers, api, lb, igw, nat, sgw, sgw_cidr = sys.argv[1:]
d = Path(state)

def sl(name, ingress, egress):
    (d / f"sl-{name}-in.json").write_text(json.dumps(ingress))
    (d / f"sl-{name}-out.json").write_text(json.dumps(egress))

all_in = [{"protocol": "all", "source": vcn, "isStateless": False}]
icmp = [{"protocol": "1", "source": "0.0.0.0/0", "isStateless": False, "icmpOptions": {"type": 3, "code": 4}}]
all_out = [{"protocol": "all", "destination": "0.0.0.0/0", "isStateless": False}]
sl("bastion", [
    {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 22, "max": 22}}},
    # This workstation cannot open outbound TCP 22. Bastion sshd also listens on 443.
    {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 443, "max": 443}}},
    *icmp,
], all_out)
sl("api", [
    {"protocol": "6", "source": workers, "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 6443, "max": 6443}}},
    {"protocol": "6", "source": bastion, "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 6443, "max": 6443}}},
    {"protocol": "6", "source": workers, "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 12250, "max": 12250}}},
    *icmp,
], all_out)
sl("lb", [
    {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 80, "max": 80}}},
    {"protocol": "6", "source": "0.0.0.0/0", "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 443, "max": 443}}},
    *icmp,
], all_out)
sl("workers", [
    *all_in,
    {"protocol": "6", "source": bastion, "isStateless": False, "tcpOptions": {"destinationPortRange": {"min": 22, "max": 22}}},
    *icmp,
], all_out)
(d / "rt-public.json").write_text(json.dumps([
    {"destination": "0.0.0.0/0", "destinationType": "CIDR_BLOCK", "networkEntityId": igw},
]))
(d / "rt-private.json").write_text(json.dumps([
    {"destination": "0.0.0.0/0", "destinationType": "CIDR_BLOCK", "networkEntityId": nat},
    {"destination": sgw_cidr, "destinationType": "SERVICE_CIDR_BLOCK", "networkEntityId": sgw},
]))
PY

  ensure_sl() {
    local name=$1
    local id
    id="$(qid network security-list list --compartment-id "$COMPARTMENT" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='${NAME}-sl-${name}'].id | [0]" --raw-output)"
    if [[ -z "$id" ]]; then
      id="$(oci network security-list create \
        --compartment-id "$COMPARTMENT" \
        --vcn-id "$VCN" \
        --display-name "${NAME}-sl-${name}" \
        --ingress-security-rules "file://${STATE_DIR}/sl-${name}-in.json" \
        --egress-security-rules "file://${STATE_DIR}/sl-${name}-out.json" \
        --freeform-tags "$TAG" \
        --wait-for-state AVAILABLE --max-wait-seconds 180 \
        --query 'data.id' --raw-output)"
    fi
    printf '%s' "$id"
  }
  SL_BASTION="$(ensure_sl bastion)"
  SL_API="$(ensure_sl api)"
  SL_LB="$(ensure_sl lb)"
  SL_WORKERS="$(ensure_sl workers)"
  kv SL_BASTION_ID "$SL_BASTION"
  kv SL_API_ID "$SL_API"
  kv SL_LB_ID "$SL_LB"
  kv SL_WORKERS_ID "$SL_WORKERS"

  ensure_rt() {
    local name=$1 file=$2
    local id
    id="$(qid network route-table list --compartment-id "$COMPARTMENT" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='${NAME}-rt-${name}'].id | [0]" --raw-output)"
    if [[ -z "$id" ]]; then
      id="$(oci network route-table create \
        --compartment-id "$COMPARTMENT" \
        --vcn-id "$VCN" \
        --display-name "${NAME}-rt-${name}" \
        --route-rules "file://${STATE_DIR}/${file}" \
        --freeform-tags "$TAG" \
        --wait-for-state AVAILABLE --max-wait-seconds 180 \
        --query 'data.id' --raw-output)"
    fi
    printf '%s' "$id"
  }
  RT_PUBLIC="$(ensure_rt public rt-public.json)"
  RT_PRIVATE="$(ensure_rt private rt-private.json)"
  kv RT_PUBLIC_ID "$RT_PUBLIC"
  kv RT_PRIVATE_ID "$RT_PRIVATE"

  ensure_subnet() {
    local name=$1 cidr=$2 dns=$3 public=$4 rt=$5 sl=$6
    local id
    id="$(qid network subnet list --compartment-id "$COMPARTMENT" --vcn-id "$VCN" --all --query "data[?\"display-name\"=='${NAME}-${name}'].id | [0]" --raw-output)"
    if [[ -z "$id" ]]; then
      id="$(oci network subnet create \
        --compartment-id "$COMPARTMENT" \
        --vcn-id "$VCN" \
        --display-name "${NAME}-${name}" \
        --cidr-block "$cidr" \
        --dns-label "$dns" \
        --prohibit-public-ip-on-vnic "$public" \
        --route-table-id "$rt" \
        --security-list-ids "[\"${sl}\"]" \
        --freeform-tags "$TAG" \
        --wait-for-state AVAILABLE --max-wait-seconds 180 \
        --query 'data.id' --raw-output)"
    fi
    printf '%s' "$id"
  }
  # prohibit-public-ip true means private.
  BASTION_SUBNET="$(ensure_subnet bastion "$BASTION_CIDR" exchprbas false "$RT_PUBLIC" "$SL_BASTION")"
  API_SUBNET="$(ensure_subnet api "$API_CIDR" exchprapi true "$RT_PRIVATE" "$SL_API")"
  LB_SUBNET="$(ensure_subnet lb "$LB_CIDR" exchprlb false "$RT_PUBLIC" "$SL_LB")"
  WORKER_SUBNET="$(ensure_subnet workers "$WORKER_CIDR" exchprwrk true "$RT_PRIVATE" "$SL_WORKERS")"
  kv BASTION_SUBNET_ID "$BASTION_SUBNET"
  kv API_SUBNET_ID "$API_SUBNET"
  kv LB_SUBNET_ID "$LB_SUBNET"
  kv WORKER_SUBNET_ID "$WORKER_SUBNET"
}

ensure_cluster() {
  CLUSTER_ID="$(qid ce cluster list --compartment-id "$COMPARTMENT" --all --query "data[?name=='${NAME}' && \"lifecycle-state\"!='DELETED'].id | [0]" --raw-output)"
  if [[ -z "$CLUSTER_ID" ]]; then
    say "Tạo OKE ${CLUSTER_TYPE}, API private, Kubernetes ${K8S_VERSION}."
    oci ce cluster create \
      --compartment-id "$COMPARTMENT" \
      --name "$NAME" \
      --vcn-id "$VCN" \
      --kubernetes-version "$K8S_VERSION" \
      --type "$CLUSTER_TYPE" \
      --endpoint-subnet-id "$API_SUBNET" \
      --endpoint-public-ip-enabled false \
      --service-lb-subnet-ids "[\"${LB_SUBNET}\"]" \
      --cluster-pod-network-options '[{"cniType":"FLANNEL_OVERLAY"}]' \
      --freeform-tags "$TAG" \
      --wait-for-state SUCCEEDED --max-wait-seconds 2400 \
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
  [[ "$CLUSTER_ID" == ocid1.cluster.* ]]
  say "Cluster: $CLUSTER_ID"
}

pick_image() {
  # OKE x86 image names omit the string x86_64; aarch64 and GPU images include those tokens.
  IMAGE_ID="$(oci ce node-pool-options get --node-pool-option-id all --compartment-id "$COMPARTMENT" --output json | python3 -c '
import json,sys
ver=sys.argv[1]
xs=[]
for src in json.load(sys.stdin)["data"]["sources"]:
    name=src.get("source-name") or ""
    if "Oracle-Linux-9" not in name or ver not in name or "GPU" in name or "aarch64" in name:
        continue
    xs.append(name)
xs=sorted(xs)
print(xs[-1] if xs else "")
' "${K8S_VERSION#v}")"
  if [[ -z "$IMAGE_ID" ]]; then
    say "Không có image x86_64 cho Kubernetes ${K8S_VERSION}." >&2
    oci ce node-pool-options get --node-pool-option-id all --compartment-id "$COMPARTMENT" \
      --query 'data."kubernetes-versions"' --output json >&2 || true
    exit 1
  fi
  IMAGE_OCID="$(oci ce node-pool-options get --node-pool-option-id all --compartment-id "$COMPARTMENT" \
    --query "data.sources[?\"source-name\"=='${IMAGE_ID}'].\"image-id\" | [0]" --raw-output)"
  say "Image node: $IMAGE_ID"
  kv IMAGE_OCID "$IMAGE_OCID"
}

pool_ready() {
  local id=$1 need=$2
  python3 - "$id" "$need" <<'PY'
import json, subprocess, sys
pool_id, need = sys.argv[1], int(sys.argv[2])
pool = json.loads(subprocess.check_output([
    "oci", "ce", "node-pool", "get", "--node-pool-id", pool_id, "--output", "json"], text=True, stdin=subprocess.DEVNULL))["data"]
nodes = pool.get("nodes") or []
active = [n for n in nodes if n.get("lifecycle-state") == "ACTIVE" and n.get("id")]
state = pool.get("lifecycle-state") or ""
if state == "FAILED" or any(n.get("lifecycle-state") == "ERROR" for n in nodes):
    print("ERROR", state)
    raise SystemExit(2)
if len(active) >= need:
    for n in active:
        print(n["id"])
    raise SystemExit(0)
print("WAIT", state, f"{len(active)}/{need}")
raise SystemExit(1)
PY
}

create_pool() {
  local pool_name=$1 size=$2 ocpus=$3 memory=$4 pool_label=$5
  local existing out
  existing="$(qid ce node-pool list --compartment-id "$COMPARTMENT" --cluster-id "$CLUSTER_ID" --all --query "data[?name=='${pool_name}'].id | [0]" --raw-output)"
  if [[ -n "$existing" ]]; then
    kv "POOL_$(echo "$pool_label" | tr '[:lower:]' '[:upper:]')" "$existing"
    printf '%s' "$existing"
    return 0
  fi
  python3 - "$STATE_DIR" "$SSH_PUB" "$IMAGE_OCID" "$AD" "$WORKER_SUBNET" "$ocpus" "$memory" "$pool_label" <<'PY'
import json, sys
from pathlib import Path
state, pub, image, ad, subnet, ocpus, mem, label = sys.argv[1:]
d = Path(state)
key = Path(pub).read_text().strip()
(d / f"meta-{label}.json").write_text(json.dumps({"ssh_authorized_keys": key}))
(d / f"source-{label}.json").write_text(json.dumps({
    "sourceType": "IMAGE",
    "imageId": image,
    "bootVolumeSizeInGBs": 200 if label == "data" else 100,
}))
(d / f"shape-{label}.json").write_text(json.dumps({"ocpus": float(ocpus), "memoryInGBs": float(mem)}))
(d / f"labels-{label}.json").write_text(json.dumps([
    {"key": "pool", "value": label},
]))
PY
  python3 - "$STATE_DIR" "$AD" "$WORKER_SUBNET" "$COMPARTMENT" "$pool_label" <<'PY'
import json, subprocess, sys
from pathlib import Path
state, ad, subnet, compartment, label = sys.argv[1:]
raw = subprocess.check_output([
    "oci", "iam", "fault-domain", "list",
    "--compartment-id", compartment,
    "--availability-domain", ad,
    "--output", "json",
], text=True, stdin=subprocess.DEVNULL)
names = [row["name"] for row in json.loads(raw)["data"]]
Path(state, f"placement-{label}.json").write_text(json.dumps([{
    "availabilityDomain": ad,
    "subnetId": subnet,
    "faultDomains": names,
}]))
PY
  say "Tạo node pool ${pool_name}: ${size} x ${SHAPE} ${ocpus} OCPU / ${memory} GB, nhãn pool=${pool_label}"
  out="$STATE_DIR/nodepool-${pool_label}.json"
  oci ce node-pool create \
    --compartment-id "$COMPARTMENT" \
    --cluster-id "$CLUSTER_ID" \
    --name "$pool_name" \
    --node-shape "$SHAPE" \
    --node-shape-config "file://${STATE_DIR}/shape-${pool_label}.json" \
    --node-source-details "file://${STATE_DIR}/source-${pool_label}.json" \
    --placement-configs "file://${STATE_DIR}/placement-${pool_label}.json" \
    --node-metadata "file://${STATE_DIR}/meta-${pool_label}.json" \
    --initial-node-labels "file://${STATE_DIR}/labels-${pool_label}.json" \
    --ssh-public-key "$(cat "$SSH_PUB")" \
    --kubernetes-version "$K8S_VERSION" \
    --size "$size" \
    --freeform-tags "$TAG" \
    --output json >"$out"
  local pool_id
  pool_id="$(python3 -c '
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
  if [[ "$pool_id" != ocid1.nodepool.* ]]; then
    local wr
    wr="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("opc-work-request-id") or "")' "$out")"
    [[ -n "$wr" ]]
    local attempt
    for attempt in $(seq 1 60); do
      pool_id="$(oci ce work-request get --work-request-id "$wr" --query "data.resources[?\"entity-type\"=='nodepool'].identifier | [0]" --raw-output || true)"
      local st
      st="$(oci ce work-request get --work-request-id "$wr" --query 'data.status' --raw-output || true)"
      say "  ${pool_label} work request $st"
      if [[ "$st" == "FAILED" ]]; then
        oci ce work-request-log-entry list --compartment-id "$COMPARTMENT" --work-request-id "$wr" --all --output json >&2 || true
        exit 1
      fi
      if [[ "$st" == "SUCCEEDED" && "$pool_id" == ocid1.nodepool.* ]]; then
        break
      fi
      sleep 10
    done
  fi
  [[ "$pool_id" == ocid1.nodepool.* ]]
  kv "POOL_$(echo "$pool_label" | tr '[:lower:]' '[:upper:]')" "$pool_id"
  printf '%s' "$pool_id"
}

wait_pool() {
  local id=$1 need=$2 label=$3
  local attempt line
  for attempt in $(seq 1 60); do
    set +e
    line="$(pool_ready "$id" "$need" 2>&1)"
    local rc=$?
    set -e
    say "  ${label} attempt ${attempt}: $(printf '%s' "$line" | head -n 1)"
    if [[ "$rc" -eq 0 ]]; then
      printf '%s\n' "$line" >"$STATE_DIR/instances-${label}.txt"
      return 0
    fi
    if [[ "$rc" -eq 2 ]]; then
      say "Node pool ${label} lỗi." >&2
      printf '%s\n' "$line" >&2
      exit 1
    fi
    sleep 20
  done
  say "Node pool ${label} chưa đủ ${need} node." >&2
  exit 1
}

open_nsgs() {
  say "Mở NSG do OKE gắn thêm, để worker và bastion tới được nhau."
  python3 - "$COMPARTMENT" "$API_SUBNET" "$VCN_CIDR" "$BASTION_CIDR" "$STATE_DIR" <<'PY'
import json, subprocess, sys
compartment, api_subnet, vcn, bastion, state = sys.argv[1:]

def oci(*args):
    raw = subprocess.check_output(["oci", *args], text=True, stdin=subprocess.DEVNULL).strip()
    return json.loads(raw) if raw else {"data": []}

def run(*args):
    subprocess.check_call(["oci", *args], stdin=subprocess.DEVNULL)

nsgs = set()
priv = oci("network", "private-ip", "list", "--subnet-id", api_subnet, "--all", "--output", "json").get("data") or []
for row in priv:
    vnic = row.get("vnic-id")
    if not vnic:
        continue
    detail = oci("network", "vnic", "get", "--vnic-id", vnic, "--output", "json")["data"]
    for nsg in detail.get("nsg-ids") or []:
        nsgs.add(nsg)
for label in ("edge", "trade", "data", "custody"):
    path = f"{state}/instances-{label}.txt"
    try:
        ids = [line.strip() for line in open(path) if line.strip().startswith("ocid1.")]
    except FileNotFoundError:
        continue
    for instance_id in ids:
        vnics = oci("compute", "instance", "list-vnics", "--instance-id", instance_id, "--output", "json").get("data") or []
        for vnic in vnics:
            for nsg in vnic.get("nsg-ids") or []:
                nsgs.add(nsg)

rule = [
    {"direction": "INGRESS", "protocol": "all", "source": vcn, "sourceType": "CIDR_BLOCK", "isStateless": False},
    {"direction": "INGRESS", "protocol": "6", "source": bastion, "sourceType": "CIDR_BLOCK", "isStateless": False,
     "tcpOptions": {"destinationPortRange": {"min": 6443, "max": 6443}}},
    {"direction": "EGRESS", "protocol": "all", "destination": "0.0.0.0/0", "destinationType": "CIDR_BLOCK", "isStateless": False},
]
for nsg in nsgs:
    existing = oci("network", "nsg", "rules", "list", "--nsg-id", nsg, "--all", "--output", "json").get("data") or []
    if any((row.get("source") == vcn and row.get("direction") == "INGRESS") for row in existing):
        continue
    run("network", "nsg", "rules", "add", "--nsg-id", nsg, "--security-rules", json.dumps(rule))
    print("opened", nsg)
print(f"nsg checked {len(nsgs)}")
PY
}

ensure_bastion() {
  BASTION_ID="$(qid compute instance list --compartment-id "$COMPARTMENT" --all --query "data[?\"display-name\"=='${NAME}-bastion' && \"lifecycle-state\"!='TERMINATED'].id | [0]" --raw-output)"
  if [[ -z "$BASTION_ID" ]]; then
    say "Tạo bastion 1 OCPU để tunnel vào API private."
    python3 - "$STATE_DIR/bastion-cloud-init.sh" <<'PY'
from pathlib import Path
Path(__import__("sys").argv[1]).write_text("""#!/bin/bash
set -eux
cfg=/etc/ssh/sshd_config
grep -q '^Port 22$' "$cfg" || echo 'Port 22' >> "$cfg"
grep -q '^Port 443$' "$cfg" || echo 'Port 443' >> "$cfg"
if command -v semanage >/dev/null 2>&1; then
  semanage port -a -t ssh_port_t -p tcp 443 || semanage port -m -t ssh_port_t -p tcp 443 || true
fi
if command -v firewall-cmd >/dev/null 2>&1; then
  firewall-cmd --permanent --add-port=443/tcp || true
  firewall-cmd --reload || true
fi
systemctl restart sshd
""")
PY
    oci compute instance launch \
      --compartment-id "$COMPARTMENT" \
      --availability-domain "$AD" \
      --display-name "${NAME}-bastion" \
      --shape "$SHAPE" \
      --shape-config '{"ocpus":1,"memoryInGBs":8}' \
      --image-id "$IMAGE_OCID" \
      --subnet-id "$BASTION_SUBNET" \
      --assign-public-ip true \
      --ssh-authorized-keys-file "$SSH_PUB" \
      --user-data-file "$STATE_DIR/bastion-cloud-init.sh" \
      --freeform-tags "$TAG" \
      --wait-for-state RUNNING --max-wait-seconds 600 \
      --output json >"$STATE_DIR/bastion-create.json"
    BASTION_ID="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["data"]["id"])' "$STATE_DIR/bastion-create.json")"
  fi
  kv BASTION_ID "$BASTION_ID"
  BASTION_IP="$(oci compute instance list-vnics --instance-id "$BASTION_ID" --query 'data[0]."public-ip"' --raw-output)"
  [[ -n "$BASTION_IP" && "$BASTION_IP" != "null" ]]
  kv BASTION_IP "$BASTION_IP"
  say "Bastion: $BASTION_IP"
}

ssh_bastion() {
  local port
  for port in 443 22; do
    if ssh -p "$port" -i "$SSH_KEY" -o UserKnownHostsFile="$STATE_DIR/oke-prod-known_hosts" -o StrictHostKeyChecking=accept-new -o ConnectTimeout=8 -o BatchMode=yes opc@"$BASTION_IP" true; then
      BASTION_SSH_PORT="$port"
      kv BASTION_SSH_PORT "$port"
      return 0
    fi
  done
  return 1
}

open_tunnel() {
  local endpoint endpoint_ip
  endpoint="$(oci ce cluster get --cluster-id "$CLUSTER_ID" --query 'data.endpoints."private-endpoint"' --raw-output)"
  endpoint_ip="${endpoint%%:*}"
  kv PRIVATE_ENDPOINT "$endpoint"
  rm -f "$KUBECONFIG_PATH"
  oci ce cluster create-kubeconfig --cluster-id "$CLUSTER_ID" --file "$KUBECONFIG_PATH" --token-version 2.0.0 --kube-endpoint PRIVATE_ENDPOINT
  pin_kubeconfig_default "$KUBECONFIG_PATH"
  python3 - "$KUBECONFIG_PATH" "$endpoint_ip" "$LOCAL_API_PORT" <<'PY'
import sys
path, ip, port = sys.argv[1:]
text = open(path).read()
needle = f"server: https://{ip}:6443"
repl = f"server: https://127.0.0.1:{port}\n    tls-server-name: {ip}"
if needle not in text:
    raise SystemExit("kubeconfig không chứa private endpoint " + ip)
open(path, "w").write(text.replace(needle, repl, 1))
PY
  local ok=0
  local _
  for _ in $(seq 1 30); do
    if ssh_bastion; then
      ok=1
      break
    fi
    sleep 10
  done
  [[ "$ok" -eq 1 ]]
  if [[ -S "$SSH_SOCK" ]]; then
    ssh -S "$SSH_SOCK" -O exit opc@127.0.0.1 >/dev/null 2>&1 || true
    rm -f "$SSH_SOCK"
  fi
  # Lần chạy trước có thể còn ssh -L dù control socket đã mất.
  if command -v lsof >/dev/null 2>&1; then
    local leftover
    leftover="$(lsof -nP -t -iTCP:"$LOCAL_API_PORT" -sTCP:LISTEN 2>/dev/null || true)"
    if [[ -n "$leftover" ]]; then
      # shellcheck disable=SC2086
      kill $leftover >/dev/null 2>&1 || true
      sleep 1
    fi
  fi
  ssh -p "${BASTION_SSH_PORT:-22}" -i "$SSH_KEY" \
    -o UserKnownHostsFile="$STATE_DIR/oke-prod-known_hosts" \
    -o StrictHostKeyChecking=accept-new \
    -o ExitOnForwardFailure=yes \
    -o ServerAliveInterval=30 \
    -S "$SSH_SOCK" \
    -f -N \
    -L "127.0.0.1:${LOCAL_API_PORT}:${endpoint_ip}:6443" \
    opc@"$BASTION_IP"
  export KUBECONFIG="$KUBECONFIG_PATH"
  kubectl get nodes
  kubectl wait --for=condition=Ready node --all --timeout=600s
}

label_nodes() {
  say "Gắn nhãn pool và region sổ vn, taint trade và custody."
  python3 - "$KUBECONFIG_PATH" "$STATE_DIR" <<'PY'
import json, subprocess, sys
from pathlib import Path
kubeconfig, state = sys.argv[1:]
nodes = json.loads(subprocess.check_output([
    "kubectl", "--kubeconfig", kubeconfig, "get", "nodes", "-o", "json"], text=True))
by_ip = {}
for node in nodes["items"]:
    for addr in node["status"].get("addresses") or []:
        if addr.get("type") == "InternalIP":
            by_ip[addr["address"]] = node["metadata"]["name"]

def kubectl(*args):
    subprocess.check_call(["kubectl", "--kubeconfig", kubeconfig, *args])

for label in ("edge", "trade", "data", "custody"):
    path = Path(state) / f"instances-{label}.txt"
    if not path.exists():
        continue
    for instance_id in [line.strip() for line in path.read_text().splitlines() if line.strip().startswith("ocid1.")]:
        raw = subprocess.check_output([
            "oci", "compute", "instance", "list-vnics", "--instance-id", instance_id, "--output", "json"], text=True, stdin=subprocess.DEVNULL)
        vnics = json.loads(raw).get("data") or []
        if not vnics:
            continue
        ip = vnics[0].get("private-ip")
        name = by_ip.get(ip)
        if not name:
            print("no node for", label, ip)
            continue
        # OKE ghi đè topology.kubernetes.io/region bằng region cloud.
        kubectl("label", "node", name, f"pool={label}", "exchange.vn/region=vn", "--overwrite")
        if label in ("trade", "custody"):
            subprocess.call([
                "kubectl", "--kubeconfig", kubeconfig, "taint", "node", name,
                f"pool={label}:NoSchedule", "--overwrite"], stdout=subprocess.DEVNULL)
print("nodes labeled")
PY
  kubectl label ns kube-system exchange.vn/ingress=allow --overwrite || true
}

install_controllers() {
  say "Ingress qua LoadBalancer công cộng. Ba replica controller."
  kubectl apply -f https://raw.githubusercontent.com/kubernetes/ingress-nginx/controller-v1.12.1/deploy/static/provider/cloud/deploy.yaml
  kubectl -n ingress-nginx rollout status deploy/ingress-nginx-controller --timeout=300s
  kubectl -n ingress-nginx scale deploy/ingress-nginx-controller --replicas=3
  kubectl -n ingress-nginx annotate svc ingress-nginx-controller \
    service.beta.kubernetes.io/oci-load-balancer-shape=flexible \
    service.beta.kubernetes.io/oci-load-balancer-shape-flex-min=400 \
    service.beta.kubernetes.io/oci-load-balancer-shape-flex-max=8000 \
    --overwrite
  kubectl label ns ingress-nginx exchange.vn/ingress=allow --overwrite

  say "Cài CloudNativePG."
  kubectl apply --server-side --force-conflicts -f https://raw.githubusercontent.com/cloudnative-pg/cloudnative-pg/release-1.25/releases/cnpg-1.25.1.yaml
  kubectl wait --for=condition=Established crd/clusters.postgresql.cnpg.io --timeout=180s
  kubectl -n cnpg-system rollout status deploy/cnpg-controller-manager --timeout=240s || true
  kubectl label ns cnpg-system exchange.vn/cnpg=allow --overwrite || true

  say "Cài CRD PrometheusRule và metrics-server."
  kubectl apply --server-side --force-conflicts -f https://github.com/prometheus-operator/prometheus-operator/releases/download/v0.81.0/stripped-down-crds.yaml
  kubectl apply -f https://github.com/kubernetes-sigs/metrics-server/releases/latest/download/components.yaml
  kubectl -n kube-system rollout status deploy/metrics-server --timeout=180s || true
}

apply_workload() {
  say "Áp secret ngoài git, rồi overlay prod-oci."
  kubectl create namespace exchange-vn --dry-run=client -o yaml | kubectl apply -f -
  kubectl apply -f "$SECRETS_DIR"
  python3 - "$SECRETS_DIR" <<'PY'
import subprocess, sys
from pathlib import Path
root = Path(sys.argv[1])
text = (root / "postgres-roles.yaml").read_text().splitlines()
vals = {}
in_data = False
for line in text:
    if line.startswith("stringData:") or line.startswith("data:"):
        in_data = True
        continue
    if in_data:
        if not line.startswith(" ") and line.strip():
            break
        if ":" in line:
            k, v = line.split(":", 1)
            vals[k.strip()] = v.strip().strip('"').strip("'")
need = {
    "edge": "postgres-role-edge",
    "sequencer": "postgres-role-sequencer",
    "report": "postgres-role-report",
    "replica_reader": "postgres-role-replica-reader",
}
missing = [k for k in need if not vals.get(k)]
if missing:
    raise SystemExit("postgres-roles thiếu khoá: " + ", ".join(missing))
docs = []
for role, name in need.items():
    docs.append(
        "apiVersion: v1\n"
        "kind: Secret\n"
        "metadata:\n"
        f"  name: {name}\n"
        "  namespace: exchange-vn\n"
        "  labels:\n"
        "    cnpg.io/reload: \"true\"\n"
        "type: kubernetes.io/basic-auth\n"
        "stringData:\n"
        f"  username: {role}\n"
        f"  password: {vals[role]}\n"
    )
subprocess.run(["kubectl", "apply", "-f", "-"], input="---\n".join(docs), text=True, check=True)
print("cnpg role secrets applied")
PY
  # OKE cài CSI node plugin và StorageClass oci-bv, nhưng không luôn tạo CSIDriver object.
  if ! kubectl get csidriver blockvolume.csi.oraclecloud.com >/dev/null 2>&1; then
    if kubectl -n kube-system get ds csi-oci-node >/dev/null 2>&1 \
      && kubectl get sc oci-bv -o jsonpath='{.provisioner}' | grep -qx 'blockvolume.csi.oraclecloud.com'; then
      say "OKE chưa tạo CSIDriver blockvolume. Tạo object đó từ plugin node và StorageClass oci-bv."
      kubectl apply -f - <<'EOF'
apiVersion: storage.k8s.io/v1
kind: CSIDriver
metadata:
  name: blockvolume.csi.oraclecloud.com
spec:
  attachRequired: true
  podInfoOnMount: false
  fsGroupPolicy: File
  volumeLifecycleModes:
    - Persistent
EOF
    else
      say "Cụm không có CSI blockvolume.csi.oraclecloud.com. StorageClass exchange-data sẽ không bind." >&2
      kubectl get csidriver >&2 || true
      kubectl -n kube-system get ds >&2 || true
      exit 1
    fi
  fi
  if ! kubectl get csidriver blockvolume.csi.oraclecloud.com >/dev/null 2>&1; then
    say "Cụm không có CSI blockvolume.csi.oraclecloud.com. StorageClass exchange-data sẽ không bind." >&2
    kubectl get csidriver >&2 || true
    exit 1
  fi
  # Job spec is immutable. A previous partial apply can leave Jobs with old images or selectors.
  kubectl -n exchange-vn delete job init-exchange nats-stream object-buckets sequencer-promote --ignore-not-found
  kubectl kustomize --load-restrictor LoadRestrictionsNone "$ROOT/deploy/k8s/vn/overlays/prod-oci" \
    | python3 -c '
import sys
text = sys.stdin.read()
repls = {
    "image: exchange-backend:vn": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/exchange-backend:vn-demo3",
    "image: exchange-mpc:vn": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/exchange-mpc:vn",
    "image: exchange-bots:vn": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/exchange-bots:vn",
    "image: exchange-frontend:vn": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/exchange-frontend:vn",
    "image: exchange-frontend-admin:vn": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/exchange-frontend-admin:vn",
    "image: minio/minio:RELEASE.2024-12-18T13-15-44Z": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/minio:demo",
    "image: minio/mc:RELEASE.2024-11-21T17-21-54Z": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/mc:demo",
    "image: docker.io/minio/minio:RELEASE.2024-12-18T13-15-44Z": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/minio:demo",
    "image: docker.io/minio/mc:RELEASE.2024-11-21T17-21-54Z": "image: ap-singapore-1.ocir.io/axjvsfsg1srv/mc:demo",
    "image: nats:": "image: docker.io/library/nats:",
    "image: natsio/nats-box:": "image: docker.io/natsio/nats-box:",
    "image: redis:": "image: docker.io/library/redis:",
    "image: clickhouse/clickhouse-server:": "image: docker.io/clickhouse/clickhouse-server:",
    "image: postgres:": "image: docker.io/library/postgres:",
    "image: hashicorp/vault:": "image: docker.io/hashicorp/vault:",
}
for src, dst in repls.items():
    text = text.replace(src, dst)
sys.stdout.write(text)
' | kubectl apply -f -
  kubectl label ns ingress-nginx exchange.vn/ingress=allow --overwrite
  kubectl label ns cnpg-system exchange.vn/cnpg=allow --overwrite || true
  # CNPG sinh mật khẩu owner postgres riêng. Vault và exchange-vn giữ POSTGRES_PASSWORD.
  kubectl -n exchange-vn wait --for=condition=Ready cluster/postgres --timeout=600s
  python3 - <<'PY'
import base64, json, subprocess

def secret(name):
    raw = subprocess.check_output(["kubectl", "-n", "exchange-vn", "get", "secret", name, "-o", "json"])
    return json.loads(raw)

app = secret("exchange-vn")
password = base64.b64decode(app["data"]["POSTGRES_PASSWORD"]).decode()
pg = secret("postgres-app")
pg.setdefault("data", {})
pg["data"]["password"] = base64.b64encode(password.encode()).decode()
pg["data"]["username"] = base64.b64encode(b"postgres").decode()
subprocess.run(["kubectl", "apply", "-f", "-"], input=json.dumps(pg), text=True, check=True)
print("postgres-app password synced from exchange-vn")
PY
}

record_new_volumes() {
  python3 - "$COMPARTMENT" "$AD" "$STATE_DIR/prod-volume-baseline.txt" "$STATE_DIR/prod-volume-ids.txt" <<'PY'
import json, subprocess, sys
compartment, ad, baseline_path, out_path = sys.argv[1:]
baseline = {line.strip() for line in open(baseline_path) if line.strip()}

def oci(*args):
    raw = subprocess.check_output(["oci", *args], text=True, stdin=subprocess.DEVNULL).strip()
    return json.loads(raw) if raw else {"data": []}

boots = oci("bv", "boot-volume", "list", "--availability-domain", ad, "--compartment-id", compartment, "--all", "--output", "json")["data"]
vols = oci("bv", "volume", "list", "--compartment-id", compartment, "--all", "--output", "json")["data"]
ids = []
for row in list(boots) + list(vols):
    if row.get("id") and row["id"] not in baseline and row.get("lifecycle-state") != "TERMINATED":
        ids.append(row["id"])
        print(row.get("display-name"), row.get("size-in-gbs"), row["id"])
open(out_path, "w").write("\n".join(ids) + ("\n" if ids else ""))
print(f"new volumes {len(ids)}")
PY
}

on_exit() {
  local rc=$?
  oci_session_revoke
  exit "$rc"
}
trap on_exit EXIT

require_confirm
require_tools
require_secrets
discover_place

say "Cụm production sổ vn"
say "  ${CLUSTER_TYPE} ${K8S_VERSION} ${SHAPE}"
say "  edge    ${EDGE_SIZE} x 8 OCPU / 32 GB"
say "  trade   ${TRADE_SIZE} x 8 OCPU / 16 GB   taint pool=trade"
say "  data    ${DATA_SIZE} x 8 OCPU / 64 GB"
say "  custody ${CUSTODY_SIZE} x 2 OCPU / 8 GB  taint pool=custody"
say "  bastion 1 x 1 OCPU / 8 GB, NAT, load balancer flexible 400–8000 Mbps"

record_volume_baseline
ensure_network
ensure_cluster
pick_image

EDGE_POOL="$(create_pool "${NAME}-edge" "$EDGE_SIZE" 8 32 edge)"
TRADE_POOL="$(create_pool "${NAME}-trade" "$TRADE_SIZE" 8 16 trade)"
DATA_POOL="$(create_pool "${NAME}-data" "$DATA_SIZE" 8 64 data)"
CUSTODY_POOL="$(create_pool "${NAME}-custody" "$CUSTODY_SIZE" 2 8 custody)"
wait_pool "$EDGE_POOL" "$EDGE_SIZE" edge
wait_pool "$TRADE_POOL" "$TRADE_SIZE" trade
wait_pool "$DATA_POOL" "$DATA_SIZE" data
wait_pool "$CUSTODY_POOL" "$CUSTODY_SIZE" custody
ensure_bastion
open_nsgs
open_tunnel
label_nodes
install_controllers
apply_workload
label_nodes
record_new_volumes

say "Deploy xong."
say "  Kubeconfig: $KUBECONFIG_PATH (tunnel cổng ${LOCAL_API_PORT})"
say "  Load balancer: kubectl -n ingress-nginx get svc ingress-nginx-controller"
say "  Tên miền Cloudflare qua Tunnel: $ROOT/deploy/bind-domain.sh prod <tên-miền>"
say "  Gỡ cụm: OCI_PROD_CONFIRM=yes $ROOT/deploy/oci/oke-prod-down.sh"
kubectl get nodes -L pool,topology.kubernetes.io/region
kubectl -n exchange-vn get pods
