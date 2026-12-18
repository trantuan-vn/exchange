#!/usr/bin/env bash
# Delete the cluster created by deploy/gcp/gke-demo-up.sh.
set -euo pipefail

if [[ "${GCP_DEMO_CONFIRM:-}" != "yes" ]]; then
  echo "Đặt GCP_DEMO_CONFIRM=yes để xoá cụm demo." >&2
  exit 1
fi

PROJECT="${GCP_PROJECT:-$(gcloud config get-value project 2>/dev/null)}"
ZONE="${GCP_ZONE:-asia-southeast1-a}"
CLUSTER="${GCP_CLUSTER:-exchange-vn-gke-demo}"

if [[ -z "$PROJECT" || "$PROJECT" == "(unset)" ]]; then
  echo "Chưa có project. Chạy: gcloud config set project PROJECT_ID" >&2
  exit 1
fi

if gcloud container clusters describe "$CLUSTER" --zone "$ZONE" --project "$PROJECT" >/dev/null 2>&1; then
  gcloud container clusters delete "$CLUSTER" --zone "$ZONE" --project "$PROJECT" --quiet
else
  echo "Không thấy cluster $CLUSTER ở $ZONE."
fi
echo "Đã xoá demo $CLUSTER. Cụm production không nằm trong lệnh này."
