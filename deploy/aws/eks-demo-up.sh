#!/usr/bin/env bash
# One-node EKS cluster for deploy/k8s/vn/overlays/prod-aws-demo.
# The node is billed. AWS has no free-tier machine large enough for this overlay.
# Tear down with deploy/aws/eks-demo-down.sh.
set -euo pipefail

if [[ "${AWS_DEMO_CONFIRM:-}" != "yes" ]]; then
  echo "Node demo tính phí. Đặt AWS_DEMO_CONFIRM=yes để tạo." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/aws/state"
mkdir -p "$STATE_DIR"
REGION="${AWS_REGION:-ap-southeast-1}"
CLUSTER="${AWS_CLUSTER:-exchange-vn-eks-demo}"
INSTANCE="${AWS_DEMO_INSTANCE:-m6i.xlarge}"
CFG="$STATE_DIR/demo-cluster.yaml"

command -v aws >/dev/null
command -v eksctl >/dev/null
command -v kubectl >/dev/null
if ! aws sts get-caller-identity --region "$REGION" >/dev/null 2>&1; then
  echo "Chưa có credential AWS. Chạy aws configure, rồi thử aws sts get-caller-identity." >&2
  exit 1
fi

if [[ -n "${AWS_ZONE:-}" ]]; then
  ZONE="$AWS_ZONE"
else
  mapfile -t ZONES < <(aws ec2 describe-availability-zones \
    --region "$REGION" \
    --filters Name=opt-in-status,Values=opt-in-not-required Name=zone-type,Values=availability-zone \
    --query 'AvailabilityZones[].ZoneName' \
    --output text | tr '\t' '\n' | sort)
  ZONE="${ZONES[0]:-}"
fi
if [[ -z "$ZONE" ]]; then
  echo "Không thấy AZ trong $REGION." >&2
  exit 1
fi

echo "Demo EKS: region=$REGION zone=$ZONE cluster=$CLUSTER instance=$INSTANCE"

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
  - name: demo
    instanceType: ${INSTANCE}
    desiredCapacity: 1
    minSize: 1
    maxSize: 1
    volumeSize: 50
    volumeType: gp3
    availabilityZones: ["${ZONE}"]
    labels:
      pool: demo
    iam:
      withAddonPolicies:
        ebs: true
EOF

if ! aws eks describe-cluster --name "$CLUSTER" --region "$REGION" >/dev/null 2>&1; then
  eksctl create cluster -f "$CFG"
elif ! aws eks describe-nodegroup --cluster-name "$CLUSTER" --region "$REGION" --nodegroup-name demo >/dev/null 2>&1; then
  eksctl create nodegroup --config-file "$CFG" --include demo
fi

if ! aws eks describe-addon --cluster-name "$CLUSTER" --region "$REGION" --addon-name aws-ebs-csi-driver >/dev/null 2>&1; then
  eksctl create addon --config-file "$CFG" --name aws-ebs-csi-driver
fi

aws eks update-kubeconfig --name "$CLUSTER" --region "$REGION"
kubectl wait --for=condition=Ready node --all --timeout=300s
kubectl label node --all pool=demo topology.kubernetes.io/region=vn --overwrite

echo "Ingress qua LoadBalancer, CloudNativePG, rồi overlay demo."
kubectl apply -f https://raw.githubusercontent.com/kubernetes/ingress-nginx/controller-v1.12.1/deploy/static/provider/cloud/deploy.yaml
kubectl -n ingress-nginx rollout status deploy/ingress-nginx-controller --timeout=300s
kubectl label ns ingress-nginx exchange.vn/ingress=allow --overwrite

kubectl apply --server-side --force-conflicts -f https://raw.githubusercontent.com/cloudnative-pg/cloudnative-pg/release-1.25/releases/cnpg-1.25.1.yaml
kubectl wait --for=condition=Established crd/clusters.postgresql.cnpg.io --timeout=180s
kubectl -n cnpg-system rollout status deploy/cnpg-controller-manager --timeout=240s || true
kubectl label ns cnpg-system exchange.vn/cnpg=allow --overwrite || true

if ! kubectl get csidriver ebs.csi.aws.com >/dev/null 2>&1; then
  echo "Cụm không có CSI ebs.csi.aws.com. StorageClass gp3 sẽ không bind." >&2
  kubectl get csidriver >&2 || true
  exit 1
fi

kubectl kustomize --load-restrictor LoadRestrictionsNone "$ROOT/deploy/k8s/vn/overlays/prod-aws-demo" | kubectl apply -f -
kubectl label node --all pool=demo topology.kubernetes.io/region=vn --overwrite

echo "Demo xong."
echo "  Gỡ: AWS_DEMO_CONFIRM=yes $ROOT/deploy/aws/eks-demo-down.sh"
kubectl get nodes -L pool,topology.kubernetes.io/region
kubectl -n exchange-vn get pods
