#!/usr/bin/env bash
# One-node GKE Standard cluster for deploy/k8s/vn/overlays/prod-gcp-demo.
# The node is billed. GCP has no Always Free machine for this shape.
# Tear down with deploy/gcp/gke-demo-down.sh.
set -euo pipefail

if [[ "${GCP_DEMO_CONFIRM:-}" != "yes" ]]; then
  echo "Node demo tính phí. Đặt GCP_DEMO_CONFIRM=yes để tạo." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PROJECT="${GCP_PROJECT:-$(gcloud config get-value project 2>/dev/null)}"
ZONE="${GCP_ZONE:-asia-southeast1-a}"
CLUSTER="${GCP_CLUSTER:-exchange-vn-gke-demo}"
MACHINE="${GCP_DEMO_MACHINE:-e2-standard-4}"

if [[ -z "$PROJECT" || "$PROJECT" == "(unset)" ]]; then
  echo "Chưa có project. Chạy: gcloud config set project PROJECT_ID" >&2
  exit 1
fi
command -v kubectl >/dev/null
command -v gcloud >/dev/null

echo "Demo GKE: project=$PROJECT zone=$ZONE cluster=$CLUSTER machine=$MACHINE"
gcloud services enable container.googleapis.com --project "$PROJECT"

if ! gcloud container clusters describe "$CLUSTER" --zone "$ZONE" --project "$PROJECT" >/dev/null 2>&1; then
  gcloud container clusters create "$CLUSTER" \
    --project "$PROJECT" \
    --zone "$ZONE" \
    --machine-type "$MACHINE" \
    --num-nodes 1 \
    --disk-size 50 \
    --disk-type pd-balanced \
    --node-labels pool=demo \
    --release-channel regular \
    --workload-pool "${PROJECT}.svc.id.goog" \
    --quiet
fi

gcloud container clusters get-credentials "$CLUSTER" --zone "$ZONE" --project "$PROJECT"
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

kubectl kustomize --load-restrictor LoadRestrictionsNone "$ROOT/deploy/k8s/vn/overlays/prod-gcp-demo" | kubectl apply -f -
kubectl label node --all pool=demo topology.kubernetes.io/region=vn --overwrite

echo "Demo xong."
echo "  Gỡ: GCP_DEMO_CONFIRM=yes $ROOT/deploy/gcp/gke-demo-down.sh"
kubectl get nodes -L pool,topology.kubernetes.io/region
kubectl -n exchange-vn get pods
