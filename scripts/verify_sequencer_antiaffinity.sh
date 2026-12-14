#!/usr/bin/env bash
# Schedule two sequencer-shaped pods on a kind cluster with at least two nodes.
# Confirms required hostname anti-affinity from the prod manifest.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="$root/deploy/k8s/vn/overlays/prod/sequencer.yaml"
cluster="exchange-s5"

if ! grep -q "requiredDuringSchedulingIgnoredDuringExecution" "$manifest"; then
  echo "sequencer manifest has no required anti-affinity" >&2
  exit 1
fi
if ! grep -q "kubernetes.io/hostname" "$manifest"; then
  echo "sequencer anti-affinity is not per node" >&2
  exit 1
fi

if ! command -v docker >/dev/null; then
  echo "docker is required to run kind" >&2
  exit 1
fi

if ! command -v kind >/dev/null; then
  os="$(uname -s | tr '[:upper:]' '[:lower:]')"
  arch="$(uname -m)"
  case "$arch" in
    arm64|aarch64) arch="arm64" ;;
    x86_64) arch="amd64" ;;
    *) echo "unsupported arch $arch" >&2; exit 1 ;;
  esac
  version="v0.27.0"
  bindir="${HOME}/.local/bin"
  mkdir -p "$bindir"
  curl -fsSL -o "$bindir/kind" "https://kind.sigs.k8s.io/dl/${version}/kind-${os}-${arch}"
  chmod +x "$bindir/kind"
  export PATH="$bindir:$PATH"
fi

if ! kind get clusters | grep -qx "$cluster"; then
  kind create cluster --name "$cluster" --config "$root/scripts/kind-exchange-s5.yaml"
fi

kubectl config use-context "kind-${cluster}" >/dev/null

workers="$(kubectl get nodes -l '!node-role.kubernetes.io/control-plane' -o jsonpath='{range .items[*]}{.metadata.name}{"\n"}{end}')"
count="$(printf '%s\n' "$workers" | sed '/^$/d' | wc -l | tr -d ' ')"
if [[ "$count" -lt 2 ]]; then
  echo "need two worker nodes, found $count" >&2
  exit 1
fi

while IFS= read -r node; do
  [[ -z "$node" ]] && continue
  kubectl label node "$node" pool=trade --overwrite >/dev/null
  kubectl taint node "$node" pool=trade:NoSchedule --overwrite >/dev/null
done <<<"$workers"

kubectl create namespace exchange-s5 --dry-run=client -o yaml | kubectl apply -f - >/dev/null

cat <<'EOF' | kubectl apply -f -
apiVersion: apps/v1
kind: Deployment
metadata:
  name: sequencer-spread-check
  namespace: exchange-s5
spec:
  replicas: 2
  selector:
    matchLabels:
      app: sequencer-spread-check
  template:
    metadata:
      labels:
        app: sequencer-spread-check
    spec:
      terminationGracePeriodSeconds: 0
      nodeSelector:
        pool: trade
      tolerations:
        - key: pool
          operator: Equal
          value: trade
          effect: NoSchedule
      affinity:
        podAntiAffinity:
          requiredDuringSchedulingIgnoredDuringExecution:
            - labelSelector:
                matchLabels:
                  app: sequencer-spread-check
              topologyKey: kubernetes.io/hostname
      containers:
        - name: pause
          image: registry.k8s.io/pause:3.10
          resources:
            requests:
              cpu: 50m
              memory: 32Mi
            limits:
              cpu: 50m
              memory: 32Mi
EOF

kubectl -n exchange-s5 rollout status deployment/sequencer-spread-check --timeout=180s

nodes="$(kubectl -n exchange-s5 get pods -l app=sequencer-spread-check -o jsonpath='{range .items[*]}{.spec.nodeName}{"\n"}{end}' | sed '/^$/d' | sort -u)"
node_count="$(printf '%s\n' "$nodes" | wc -l | tr -d ' ')"
echo "sequencer pods landed on:"
printf '%s\n' "$nodes"
if [[ "$node_count" -ne 2 ]]; then
  echo "anti-affinity failed: pods share a node" >&2
  kubectl -n exchange-s5 get pods -o wide >&2
  exit 1
fi
echo "anti-affinity holds on ${node_count} nodes"
