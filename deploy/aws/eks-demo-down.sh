#!/usr/bin/env bash
# Delete the cluster created by deploy/aws/eks-demo-up.sh.
set -euo pipefail

if [[ "${AWS_DEMO_CONFIRM:-}" != "yes" ]]; then
  echo "Đặt AWS_DEMO_CONFIRM=yes để xoá cụm demo." >&2
  exit 1
fi

REGION="${AWS_REGION:-ap-southeast-1}"
CLUSTER="${AWS_CLUSTER:-exchange-vn-eks-demo}"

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
echo "Đã xoá demo $CLUSTER. Cụm production không nằm trong lệnh này."
