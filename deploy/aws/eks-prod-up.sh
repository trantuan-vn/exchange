#!/usr/bin/env bash
# EKS cluster for deploy/k8s/vn/overlays/prod-aws.
# Four managed node groups, public API, ingress-nginx LoadBalancer.
# Sized for the 10-million-account budget: one Postgres primary, sequencer fixed at 2.
#
# Required: AWS_PROD_CONFIRM=yes
# Secrets, outside git: deploy/aws/state/secrets/*.yaml
# Tear down with deploy/aws/eks-prod-down.sh. gp3 volumes use Retain.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/aws/state"
SECRETS_DIR="${AWS_PROD_SECRETS_DIR:-$STATE_DIR/secrets}"
mkdir -p "$STATE_DIR"

REGION="${AWS_REGION:-ap-southeast-1}"
CLUSTER="${AWS_CLUSTER:-exchange-vn-eks-prod}"
CFG="$STATE_DIR/prod-cluster.yaml"

say() { printf '%s\n' "$*" >&2; }

if [[ "${AWS_PROD_CONFIRM:-}" != "yes" ]]; then
  say "Cụm này tính phí: control plane EKS, 14 node, và volume gp3."
  say "Đặt AWS_PROD_CONFIRM=yes để tạo. Gỡ bằng deploy/aws/eks-prod-down.sh."
  exit 1
fi
command -v aws >/dev/null
command -v eksctl >/dev/null
command -v kubectl >/dev/null
command -v python3 >/dev/null
if ! aws sts get-caller-identity --region "$REGION" >/dev/null 2>&1; then
  say "Chưa có credential AWS. Chạy aws configure, rồi thử aws sts get-caller-identity."
  exit 1
fi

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
    sys.exit(f"Thiếu thư mục secret {root}. Xem deploy/k8s/vn/overlays/prod-aws/README.md")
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

mapfile -t AZS < <(aws ec2 describe-availability-zones \
  --region "$REGION" \
  --filters Name=opt-in-status,Values=opt-in-not-required Name=zone-type,Values=availability-zone \
  --query 'AvailabilityZones[].ZoneName' \
  --output text | tr '\t' '\n' | sort)
if [[ "${#AZS[@]}" -lt 3 ]]; then
  say "Cần 3 AZ trong $REGION, thấy ${#AZS[@]}."
  exit 1
fi
AZ1="${AZS[0]}"
AZ2="${AZS[1]}"
AZ3="${AZS[2]}"

say "Production EKS: region=$REGION cluster=$CLUSTER"
say "  edge    6 x m6i.2xlarge   $AZ1 $AZ2 $AZ3"
say "  trade   2 x m6i.2xlarge   $AZ1 $AZ2, taint pool=trade"
say "  data    3 x m6i.4xlarge   $AZ1 $AZ2 $AZ3"
say "  custody 3 x m6i.large     $AZ1 $AZ2 $AZ3, taint pool=custody"

cat >"$CFG" <<EOF
apiVersion: eksctl.io/v1alpha5
kind: ClusterConfig
metadata:
  name: ${CLUSTER}
  region: ${REGION}
iam:
  withOIDC: true
addons:
  - name: aws-ebs-csi-driver
    attachPolicyARNs:
      - arn:aws:iam::aws:policy/service-role/AmazonEBSCSIDriverPolicy
managedNodeGroups:
  - name: edge
    instanceType: m6i.2xlarge
    desiredCapacity: 6
    minSize: 6
    maxSize: 6
    volumeSize: 100
    volumeType: gp3
    availabilityZones: ["${AZ1}", "${AZ2}", "${AZ3}"]
    labels:
      pool: edge
    iam:
      withAddonPolicies:
        ebs: true
  - name: trade
    instanceType: m6i.2xlarge
    desiredCapacity: 2
    minSize: 2
    maxSize: 2
    volumeSize: 100
    volumeType: gp3
    availabilityZones: ["${AZ1}", "${AZ2}"]
    labels:
      pool: trade
    taints:
      - key: pool
        value: trade
        effect: NoSchedule
    iam:
      withAddonPolicies:
        ebs: true
  - name: data
    instanceType: m6i.4xlarge
    desiredCapacity: 3
    minSize: 3
    maxSize: 3
    volumeSize: 100
    volumeType: gp3
    availabilityZones: ["${AZ1}", "${AZ2}", "${AZ3}"]
    labels:
      pool: data
    iam:
      withAddonPolicies:
        ebs: true
  - name: custody
    instanceType: m6i.large
    desiredCapacity: 3
    minSize: 3
    maxSize: 3
    volumeSize: 100
    volumeType: gp3
    availabilityZones: ["${AZ1}", "${AZ2}", "${AZ3}"]
    labels:
      pool: custody
    taints:
      - key: pool
        value: custody
        effect: NoSchedule
    iam:
      withAddonPolicies:
        ebs: true
EOF

if ! aws eks describe-cluster --name "$CLUSTER" --region "$REGION" >/dev/null 2>&1; then
  say "Tạo cụm và bốn node group."
  eksctl create cluster -f "$CFG"
else
  say "Cụm đã có. Tạo node group còn thiếu."
  for pool in edge trade data custody; do
    if aws eks describe-nodegroup --cluster-name "$CLUSTER" --region "$REGION" --nodegroup-name "$pool" >/dev/null 2>&1; then
      say "Node group $pool đã có."
    else
      eksctl create nodegroup --config-file "$CFG" --include "$pool"
    fi
  done
fi

if ! aws eks describe-addon --cluster-name "$CLUSTER" --region "$REGION" --addon-name aws-ebs-csi-driver >/dev/null 2>&1; then
  say "Cài addon aws-ebs-csi-driver."
  eksctl create addon --config-file "$CFG" --name aws-ebs-csi-driver
fi

aws eks update-kubeconfig --name "$CLUSTER" --region "$REGION"
kubectl wait --for=condition=Ready node --all --timeout=600s

say "Gắn nhãn vùng sổ vn. Taint đã gắn lúc tạo node group."
label_pool() {
  local pool=$1
  if [[ -n "$(kubectl get node -l "pool=${pool}" --no-headers 2>/dev/null || true)" ]]; then
    kubectl label node -l "pool=${pool}" "pool=${pool}" topology.kubernetes.io/region=vn --overwrite
  else
    kubectl label node -l "eks.amazonaws.com/nodegroup=${pool}" "pool=${pool}" topology.kubernetes.io/region=vn --overwrite
  fi
}
label_pool edge
label_pool trade
label_pool data
label_pool custody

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

if ! kubectl get csidriver ebs.csi.aws.com >/dev/null 2>&1; then
  say "Cụm không có CSI ebs.csi.aws.com. StorageClass exchange-data sẽ không bind."
  kubectl get csidriver >&2 || true
  exit 1
fi

say "Áp secret ngoài git, rồi overlay prod-aws."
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
kubectl kustomize --load-restrictor LoadRestrictionsNone "$ROOT/deploy/k8s/vn/overlays/prod-aws" | kubectl apply -f -

python3 - "$STATE_DIR/prod-volume-ids.txt" <<'PY'
import json, subprocess, sys
path = sys.argv[1]
raw = subprocess.check_output(["kubectl", "get", "pv", "-o", "json"], text=True)
pvs = json.loads(raw).get("items") or []
names = []
for pv in pvs:
    csi = (pv.get("spec") or {}).get("csi") or {}
    handle = csi.get("volumeHandle") or ""
    if "vol-" in handle:
        names.append(handle.rsplit("/", 1)[-1])
open(path, "w").write("\n".join(names) + ("\n" if names else ""))
print(f"recorded volumes {len(names)}")
PY

say "Deploy xong."
say "  Load balancer: kubectl -n ingress-nginx get svc ingress-nginx-controller"
say "  Gỡ cụm, giữ volume: AWS_PROD_CONFIRM=yes $ROOT/deploy/aws/eks-prod-down.sh"
kubectl get nodes -L pool,topology.kubernetes.io/region
kubectl -n exchange-vn get pods
