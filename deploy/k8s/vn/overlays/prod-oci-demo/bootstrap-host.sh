#!/usr/bin/env bash
# Run on the Always Free A1 node after SSH is up.
# Installs k3s, labels the node, and prints the apply command for the demo overlay.
set -euo pipefail

if [[ "$(id -u)" -ne 0 ]]; then
  echo "run as root" >&2
  exit 1
fi

curl -sfL https://get.k3s.io | INSTALL_K3S_EXEC="--disable traefik" sh -
export KUBECONFIG=/etc/rancher/k3s/k3s.yaml

kubectl wait --for=condition=Ready node --all --timeout=180s
NODE="$(kubectl get nodes -o jsonpath='{.items[0].metadata.name}')"
kubectl label node "$NODE" pool=demo topology.kubernetes.io/region=vn --overwrite

# Ingress for the demo overlay ingressClassName=nginx
kubectl apply -f https://raw.githubusercontent.com/kubernetes/ingress-nginx/controller-v1.12.1/deploy/static/provider/baremetal/deploy.yaml
kubectl -n ingress-nginx label ns ingress-nginx exchange.vn/ingress=allow --overwrite

# CloudNativePG operator (prod overlay Cluster CR)
kubectl apply --server-side -f https://raw.githubusercontent.com/cloudnative-pg/cloudnative-pg/release-1.25/releases/cnpg-1.25.1.yaml
kubectl label ns cnpg-system exchange.vn/cnpg=allow --overwrite || true

echo "Host ready. Next on a machine with the repo:"
echo "  export KUBECONFIG=... # copy /etc/rancher/k3s/k3s.yaml and set server to public IP:6443"
echo "  kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-oci-demo | kubectl apply -f -"
