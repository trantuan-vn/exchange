#!/usr/bin/env bash
# Regional GKE Standard cluster for deploy/k8s/vn/overlays/prod-gcp.
# Four node pools, public API, ingress-nginx LoadBalancer.
# Sized for the 10-million-account budget: one Postgres primary, sequencer fixed at 2.
#
# Required: GCP_PROD_CONFIRM=yes
# Secrets, outside git: deploy/gcp/state/secrets/*.yaml
# Tear down with deploy/gcp/gke-prod-down.sh. pd-ssd volumes use Retain.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/gcp/state"
SECRETS_DIR="${GCP_PROD_SECRETS_DIR:-$STATE_DIR/secrets}"
mkdir -p "$STATE_DIR"

PROJECT="${GCP_PROJECT:-$(gcloud config get-value project 2>/dev/null)}"
REGION="${GCP_REGION:-asia-southeast1}"
CLUSTER="${GCP_CLUSTER:-exchange-vn-gke-prod}"
ZONES="${REGION}-a,${REGION}-b,${REGION}-c"

say() { printf '%s\n' "$*" >&2; }

if [[ "${GCP_PROD_CONFIRM:-}" != "yes" ]]; then
  say "Cụm này tính phí: control plane regional, 14 node, và đĩa pd-ssd."
  say "Đặt GCP_PROD_CONFIRM=yes để tạo. Gỡ bằng deploy/gcp/gke-prod-down.sh."
  exit 1
fi
if [[ -z "$PROJECT" || "$PROJECT" == "(unset)" ]]; then
  say "Chưa có project. Chạy: gcloud config set project PROJECT_ID"
  exit 1
fi
command -v kubectl >/dev/null
command -v gcloud >/dev/null
command -v python3 >/dev/null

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
    sys.exit(f"Thiếu thư mục secret {root}. Xem deploy/k8s/vn/overlays/prod-gcp/README.md")
missing = [name for name in need if not (root / name).is_file()]
if missing:
    sys.exit("Thiếu file secret: " + ", ".join(missing))
for name, expected in need.items():
    text = (root / name).read_text()
    for token in banned:
        if token in text:
            sys.exit(f"{name} còn giá trị mẫu. Điền secret thật.")
    if f"name: {expected}" not in text:
        sys.exit(f"{name} phải có metadata.name {expected}")
    if "namespace: exchange-vn" not in text:
        sys.exit(f"{name} phải đặt namespace: exchange-vn")
print(f"secrets ok ({len(need)} file)")
PY

say "Production GKE: project=$PROJECT region=$REGION cluster=$CLUSTER"
say "  edge    6 x e2-standard-8   (2 mỗi zone a/b/c)"
say "  trade   2 x e2-standard-8   zone a/b, taint pool=trade"
say "  data    3 x e2-standard-16  zone a/b/c"
say "  custody 3 x e2-standard-2   zone a/b/c, taint pool=custody"

gcloud services enable container.googleapis.com --project "$PROJECT"

if ! gcloud container clusters describe "$CLUSTER" --region "$REGION" --project "$PROJECT" >/dev/null 2>&1; then
  say "Tạo cụm regional và node pool edge."
  gcloud container clusters create "$CLUSTER" \
    --project "$PROJECT" \
    --region "$REGION" \
    --node-locations "$ZONES" \
    --release-channel regular \
    --node-pool-name edge \
    --machine-type e2-standard-8 \
    --num-nodes 2 \
    --disk-size 100 \
    --disk-type pd-balanced \
    --node-labels pool=edge \
    --workload-pool "${PROJECT}.svc.id.goog" \
    --enable-autorepair \
    --enable-autoupgrade \
    --quiet
fi

ensure_pool() {
  local name=$1 machine=$2 per_zone=$3 locations=$4 taint=$5
  if gcloud container node-pools describe "$name" --cluster "$CLUSTER" --region "$REGION" --project "$PROJECT" >/dev/null 2>&1; then
    say "Node pool $name đã có."
    return 0
  fi
  say "Tạo node pool $name: ${per_zone} node mỗi zone, $machine"
  local args=(
    container node-pools create "$name"
    --cluster "$CLUSTER"
    --project "$PROJECT"
    --region "$REGION"
    --node-locations "$locations"
    --machine-type "$machine"
    --num-nodes "$per_zone"
    --disk-size 100
    --disk-type pd-balanced
    --node-labels "pool=${name}"
    --enable-autorepair
    --enable-autoupgrade
    --quiet
  )
  if [[ -n "$taint" ]]; then
    args+=(--node-taints "$taint")
  fi
  gcloud "${args[@]}"
}

ensure_pool trade e2-standard-8 1 "${REGION}-a,${REGION}-b" "pool=trade:NoSchedule"
ensure_pool data e2-standard-16 1 "$ZONES" ""
ensure_pool custody e2-standard-2 1 "$ZONES" "pool=custody:NoSchedule"

gcloud container clusters get-credentials "$CLUSTER" --region "$REGION" --project "$PROJECT"
kubectl wait --for=condition=Ready node --all --timeout=600s

say "Gắn nhãn vùng sổ vn. Taint đã gắn lúc tạo pool."
kubectl label node -l cloud.google.com/gke-nodepool=edge pool=edge topology.kubernetes.io/region=vn --overwrite
kubectl label node -l cloud.google.com/gke-nodepool=trade pool=trade topology.kubernetes.io/region=vn --overwrite
kubectl label node -l cloud.google.com/gke-nodepool=data pool=data topology.kubernetes.io/region=vn --overwrite
kubectl label node -l cloud.google.com/gke-nodepool=custody pool=custody topology.kubernetes.io/region=vn --overwrite

say "Ingress qua LoadBalancer. Ba replica controller."
kubectl apply -f https://raw.githubusercontent.com/kubernetes/ingress-nginx/controller-v1.12.1/deploy/static/provider/cloud/deploy.yaml
kubectl -n ingress-nginx rollout status deploy/ingress-nginx-controller --timeout=300s
kubectl -n ingress-nginx scale deploy/ingress-nginx-controller --replicas=3
kubectl label ns ingress-nginx exchange.vn/ingress=allow --overwrite

say "Cài CloudNativePG."
kubectl apply --server-side --force-conflicts -f https://raw.githubusercontent.com/cloudnative-pg/cloudnative-pg/release-1.25/releases/cnpg-1.25.1.yaml
kubectl wait --for=condition=Established crd/clusters.postgresql.cnpg.io --timeout=180s
kubectl -n cnpg-system rollout status deploy/cnpg-controller-manager --timeout=240s || true
kubectl label ns cnpg-system exchange.vn/cnpg=allow --overwrite || true

if ! kubectl get csidriver pd.csi.storage.gke.io >/dev/null 2>&1; then
  say "Cụm không có CSI pd.csi.storage.gke.io. StorageClass exchange-data sẽ không bind."
  kubectl get csidriver >&2 || true
  exit 1
fi

say "Áp secret ngoài git, rồi overlay prod-gcp."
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
kubectl kustomize --load-restrictor LoadRestrictionsNone "$ROOT/deploy/k8s/vn/overlays/prod-gcp" | kubectl apply -f -

python3 - "$STATE_DIR/prod-disk-names.txt" <<'PY'
import json, subprocess, sys
path = sys.argv[1]
raw = subprocess.check_output(["kubectl", "get", "pv", "-o", "json"], text=True)
pvs = json.loads(raw).get("items") or []
names = []
for pv in pvs:
    csi = (pv.get("spec") or {}).get("csi") or {}
    handle = csi.get("volumeHandle") or ""
    # projects/P/zones/Z/disks/NAME or projects/P/regions/R/disks/NAME
    if "/disks/" in handle:
        names.append(handle.rsplit("/", 1)[-1])
open(path, "w").write("\n".join(names) + ("\n" if names else ""))
print(f"recorded disks {len(names)}")
PY

say "Deploy xong."
say "  Load balancer: kubectl -n ingress-nginx get svc ingress-nginx-controller"
say "  Gỡ cụm, giữ đĩa: GCP_PROD_CONFIRM=yes $ROOT/deploy/gcp/gke-prod-down.sh"
kubectl get nodes -L pool,topology.kubernetes.io/region
kubectl -n exchange-vn get pods
