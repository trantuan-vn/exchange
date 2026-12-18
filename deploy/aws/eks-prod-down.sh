#!/usr/bin/env bash
# Delete the cluster created by deploy/aws/eks-prod-up.sh.
# Does not delete the demo cluster.
# gp3 volumes listed in deploy/aws/state/prod-volume-ids.txt stay unless
# AWS_PROD_DELETE_VOLUMES=yes.
set -euo pipefail

if [[ "${AWS_PROD_CONFIRM:-}" != "yes" ]]; then
  echo "Đặt AWS_PROD_CONFIRM=yes để xoá cụm production." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/aws/state"
REGION="${AWS_REGION:-ap-southeast-1}"
CLUSTER="${AWS_CLUSTER:-exchange-vn-eks-prod}"
VOLUME_FILE="$STATE_DIR/prod-volume-ids.txt"

command -v aws >/dev/null
command -v eksctl >/dev/null
if ! aws sts get-caller-identity --region "$REGION" >/dev/null 2>&1; then
  echo "Chưa có credential AWS. Chạy aws configure, rồi thử aws sts get-caller-identity." >&2
  exit 1
fi

if aws eks describe-cluster --name "$CLUSTER" --region "$REGION" >/dev/null 2>&1; then
  eksctl delete cluster --name "$CLUSTER" --region "$REGION"
else
  echo "Không thấy cluster $CLUSTER ở $REGION."
fi

if [[ "${AWS_PROD_DELETE_VOLUMES:-}" == "yes" && -f "$VOLUME_FILE" ]]; then
  echo "Xoá EBS volume đã ghi trong prod-volume-ids.txt."
  while read -r name; do
    [[ -n "$name" ]] || continue
    aws ec2 delete-volume --region "$REGION" --volume-id "$name" \
      || echo "  bỏ qua $name"
  done <"$VOLUME_FILE"
else
  echo "Giữ volume Retain. Xoá sau khi đã backup: AWS_PROD_DELETE_VOLUMES=yes AWS_PROD_CONFIRM=yes $0"
  if [[ -f "$VOLUME_FILE" ]]; then
    sed 's/^/  /' "$VOLUME_FILE"
  fi
fi

echo "Đã xoá production $CLUSTER. Demo không nằm trong lệnh này."
