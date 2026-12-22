#!/usr/bin/env bash
# Publish an existing Cloudflare hostname to the OCI demo or prod cluster
# through a remotely managed Cloudflare Tunnel.
#
# Run this in a terminal. Missing OCI or Cloudflare access opens the browser
# for a temporary login. After setup finishes, those temporary sessions are
# revoked.
#
#   ./deploy/bind-domain.sh demo
#   ./deploy/bind-domain.sh demo exchange.example
#   ./deploy/bind-domain.sh prod exchange.example
#   ./deploy/bind-domain.sh demo --unbind exchange.example
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STATE_DIR="$ROOT/deploy/oci/state"
CF_CLI_DIR="$ROOT/deploy/.cf-cli"
CF_PROFILE="exchange-bind"
OCI_BIND_PROFILE="exchange-bind"
CLUSTER="${1:-}"
shift || true

UNBIND=0
DOMAIN=""
for arg in "$@"; do
  case "$arg" in
    --unbind) UNBIND=1 ;;
    --) ;;
    *)
      if [[ -z "$DOMAIN" ]]; then
        DOMAIN="$arg"
      else
        echo "Tham số thừa: $arg" >&2
        exit 2
      fi
      ;;
  esac
done

if [[ "$CLUSTER" != "demo" && "$CLUSTER" != "prod" ]]; then
  echo "Dùng: $0 demo|prod [tên-miền] [--unbind]" >&2
  exit 2
fi

mkdir -p "$STATE_DIR"

# OCI CLI reads stdin when it is not a TTY and then prints nothing.
oci() { command oci "$@" </dev/null; }

say() { printf '%s\n' "$*"; }

CF=""
CF_SESSION_STARTED=0
OCI_SESSION_STARTED=0

cleanup() {
  local rc=$?
  rm -f "$STATE_DIR/cloudflare.token"
  if [[ "$CF_SESSION_STARTED" -eq 1 && -n "$CF" ]]; then
    "$CF" auth delete "$CF_PROFILE" >/dev/null 2>&1 || true
    say "Đã huỷ phiên Cloudflare tạm."
  fi
  if [[ "$OCI_SESSION_STARTED" -eq 1 ]]; then
    command oci --profile "$OCI_BIND_PROFILE" session terminate </dev/null >/dev/null 2>&1 || true
    say "Đã huỷ phiên OCI tạm."
  fi
  exit "$rc"
}
trap cleanup EXIT

oci_works() {
  oci iam region list --query 'data[0].name' --raw-output >/dev/null 2>&1
}

pick_oci_auth() {
  # Demo kubeconfig lấy token cụm bằng profile DEFAULT.
  # Ép security_token ở đây làm kubectl hỏng dù API key DEFAULT vẫn còn hạn.
  if [[ -n "${OCI_CLI_PROFILE:-}" ]]; then
    oci_works && return 0
  fi
  unset OCI_CLI_AUTH || true
  export OCI_CLI_PROFILE=DEFAULT
  if oci_works; then
    return 0
  fi
  export OCI_CLI_PROFILE=tuanta2021
  export OCI_CLI_AUTH=security_token
  if oci_works; then
    return 0
  fi
  return 1
}

need_oci() {
  if pick_oci_auth; then
    return 0
  fi
  say "NEED_OCI_AUTH"
  say "Phiên OCI tạm thời hết hạn. Trình duyệt sẽ mở để đăng nhập tenancy tuanta2021."
  export OCI_CLI_PROFILE="$OCI_BIND_PROFILE"
  export OCI_CLI_AUTH=security_token
  # session authenticate must keep stdin; the oci() wrapper closes it.
  command oci session authenticate \
    --region ap-singapore-1 \
    --tenancy-name tuanta2021 \
    --profile-name "$OCI_BIND_PROFILE"
  OCI_SESSION_STARTED=1
  if oci_works; then
    say "Đã lấy phiên OCI tạm thời."
    return 0
  fi
  say "Chưa lấy được phiên OCI. Chạy lại lệnh này sau khi đăng nhập xong."
  exit 10
}

ensure_cf_cli() {
  if [[ -x "$CF_CLI_DIR/node_modules/.bin/cloudflare" ]]; then
    CF="$CF_CLI_DIR/node_modules/.bin/cloudflare"
    return 0
  fi
  if ! command -v npm >/dev/null 2>&1; then
    say "Cần npm để cài Cloudflare CLI vào deploy/.cf-cli."
    exit 11
  fi
  say "Đang cài Cloudflare CLI vào deploy/.cf-cli."
  npm install --prefix "$CF_CLI_DIR" cf@1.2.0 >/dev/null
  CF="$CF_CLI_DIR/node_modules/.bin/cloudflare"
}

need_cloudflare() {
  ensure_cf_cli
  unset CLOUDFLARE_API_TOKEN CLOUDFLARE_API_KEY CLOUDFLARE_EMAIL || true
  say "NEED_CLOUDFLARE_AUTH"
  say "Mở trình duyệt để đăng nhập Cloudflare. Chấp thuận xong thì lệnh được cấp quyền tạm."
  say "Tài khoản: tuanta2021@gmail.com"
  "$CF" auth create "$CF_PROFILE"
  CF_SESSION_STARTED=1
  if "$CF" --profile "$CF_PROFILE" auth whoami >/dev/null; then
    say "Đã lấy phiên Cloudflare tạm thời."
    return 0
  fi
  say "Chưa lấy được phiên Cloudflare. Chạy lại lệnh này sau khi đăng nhập xong."
  exit 11
}

ensure_demo_kube() {
  local kubeconfig="$STATE_DIR/kubeconfig"
  # Kubeconfig demo gọi `oci` với profile DEFAULT. Đừng ghi đè bằng security_token.
  unset OCI_CLI_AUTH || true
  if [[ -f "$kubeconfig" ]] && kubectl --kubeconfig "$kubeconfig" get nodes >/dev/null 2>&1; then
    export KUBECONFIG="$kubeconfig"
    return 0
  fi
  need_oci
  local cluster_id
  cluster_id="$(oci ce cluster list --compartment-id "${OCI_TENANCY_OCID:-ocid1.tenancy.oc1..aaaaaaaa32upeth552wbqm3aachdy2utr4zcki4qzfalvsijvphrlfvhpjia}" --all --query "data[?name=='exchange-vn-oke-demo' && \"lifecycle-state\"!='DELETED'].id | [0]" --raw-output)"
  [[ -n "$cluster_id" && "$cluster_id" != "null" ]]
  oci ce cluster create-kubeconfig --cluster-id "$cluster_id" --file "$kubeconfig" --token-version 2.0.0 --kube-endpoint PUBLIC_ENDPOINT
  export KUBECONFIG="$kubeconfig"
  kubectl get nodes >/dev/null
}

ensure_prod_kube() {
  need_oci
  local kubeconfig="$STATE_DIR/oke-prod.kubeconfig"
  local sock="$STATE_DIR/oke-prod-ssh.sock"
  local port="${OCI_PROD_API_PORT:-6444}"
  if [[ -f "$kubeconfig" ]] && kubectl --kubeconfig "$kubeconfig" get nodes >/dev/null 2>&1; then
    export KUBECONFIG="$kubeconfig"
    return 0
  fi
  if [[ ! -f "$STATE_DIR/oke-prod.env" ]]; then
    say "Chưa có cụm prod. Chạy OCI_PROD_CONFIRM=yes ./deploy/oci/oke-prod-up.sh trước."
    exit 13
  fi
  # shellcheck disable=SC1091
  source "$STATE_DIR/oke-prod.env"
  [[ -n "${CLUSTER_ID:-}" && -n "${BASTION_IP:-}" ]]
  local endpoint endpoint_ip ssh_key ssh_port
  ssh_key="${OCI_PROD_SSH_KEY:-$HOME/.ssh/id_ed25519}"
  ssh_port="${BASTION_SSH_PORT:-}"
  endpoint="$(oci ce cluster get --cluster-id "$CLUSTER_ID" --query 'data.endpoints."private-endpoint"' --raw-output)"
  endpoint_ip="${endpoint%%:*}"
  oci ce cluster create-kubeconfig --cluster-id "$CLUSTER_ID" --file "$kubeconfig" --token-version 2.0.0 --kube-endpoint PRIVATE_ENDPOINT
  python3 - "$kubeconfig" "$endpoint_ip" "$port" <<'PY'
import sys
path, ip, port = sys.argv[1:]
text = open(path).read()
needle = f"server: https://{ip}:6443"
repl = f"server: https://127.0.0.1:{port}\n    tls-server-name: {ip}"
if needle not in text:
    raise SystemExit("kubeconfig không chứa private endpoint " + ip)
open(path, "w").write(text.replace(needle, repl, 1))
PY
  if [[ -S "$sock" ]]; then
    ssh -S "$sock" -O exit opc@127.0.0.1 >/dev/null 2>&1 || true
    rm -f "$sock"
  fi
  if [[ -z "$ssh_port" ]]; then
    for candidate in 443 22; do
      if ssh -p "$candidate" -i "$ssh_key" -o BatchMode=yes -o ConnectTimeout=8 -o StrictHostKeyChecking=accept-new opc@"$BASTION_IP" true; then
        ssh_port="$candidate"
        break
      fi
    done
  fi
  if [[ -z "$ssh_port" ]] || ! ssh -p "$ssh_port" -i "$ssh_key" -o BatchMode=yes -o ConnectTimeout=8 -o StrictHostKeyChecking=accept-new opc@"$BASTION_IP" true; then
    say "Máy này không mở được SSH tới bastion prod. Cần đường SSH cổng 22 hoặc 443, hoặc kubeconfig prod sẵn."
    exit 13
  fi
  ssh -p "$ssh_port" -i "$ssh_key" \
    -o StrictHostKeyChecking=accept-new \
    -o ExitOnForwardFailure=yes \
    -o ServerAliveInterval=30 \
    -S "$sock" \
    -f -N \
    -L "127.0.0.1:${port}:${endpoint_ip}:6443" \
    opc@"$BASTION_IP"
  export KUBECONFIG="$kubeconfig"
  kubectl get nodes >/dev/null
}

pick_domain() {
  if [[ -n "$DOMAIN" ]]; then
    return 0
  fi
  local zones zone_count first
  zones="$(python3 "$ROOT/deploy/bind_domain.py" list-zones --cf-bin "$CF" --cf-profile "$CF_PROFILE")"
  zone_count="$(printf '%s\n' "$zones" | awk 'NF{n++} END{print n+0}')"
  first="$(printf '%s\n' "$zones" | awk 'NF{print; exit}')"
  if [[ "$zone_count" -eq 1 ]]; then
    DOMAIN="$first"
    say "Dùng zone duy nhất trên Cloudflare: $DOMAIN"
    return 0
  fi
  say "NEED_DOMAIN"
  say "Các zone Cloudflare:"
  printf '%s\n' "$zones" | awk 'NF{print "  "$0}'
  if [[ -t 0 ]]; then
    say "Nhập tên miền cần trỏ:"
    read -r DOMAIN
  fi
  if [[ -z "$DOMAIN" ]]; then
    say "Chạy lại với tên miền, ví dụ: $0 $CLUSTER $first"
    exit 12
  fi
}

if [[ "$CLUSTER" == "demo" ]]; then
  ensure_demo_kube
else
  ensure_prod_kube
fi

need_cloudflare
pick_domain

if [[ "$UNBIND" -eq 1 ]]; then
  python3 "$ROOT/deploy/bind_domain.py" unbind \
    --cf-bin "$CF" \
    --cf-profile "$CF_PROFILE" \
    --cluster "$CLUSTER" \
    --domain "$DOMAIN" \
    --kubeconfig "$KUBECONFIG"
  exit 0
fi

python3 "$ROOT/deploy/bind_domain.py" bind \
  --cf-bin "$CF" \
  --cf-profile "$CF_PROFILE" \
  --cluster "$CLUSTER" \
  --domain "$DOMAIN" \
  --kubeconfig "$KUBECONFIG" \
  --state-dir "$STATE_DIR"
