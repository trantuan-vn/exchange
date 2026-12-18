#!/usr/bin/env bash
# Delete the cluster created by deploy/gcp/gke-prod-up.sh.
# Does not delete the demo cluster.
# pd-ssd disks listed in deploy/gcp/state/prod-disk-names.txt stay unless
# GCP_PROD_DELETE_DISKS=yes.
set -euo pipefail

if [[ "${GCP_PROD_CONFIRM:-}" != "yes" ]]; then
  echo "Đặt GCP_PROD_CONFIRM=yes để xoá cụm production." >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
STATE_DIR="$ROOT/deploy/gcp/state"
PROJECT="${GCP_PROJECT:-$(gcloud config get-value project 2>/dev/null)}"
REGION="${GCP_REGION:-asia-southeast1}"
CLUSTER="${GCP_CLUSTER:-exchange-vn-gke-prod}"
DISK_FILE="$STATE_DIR/prod-disk-names.txt"

if [[ -z "$PROJECT" || "$PROJECT" == "(unset)" ]]; then
  echo "Chưa có project. Chạy: gcloud config set project PROJECT_ID" >&2
  exit 1
fi

if gcloud container clusters describe "$CLUSTER" --region "$REGION" --project "$PROJECT" >/dev/null 2>&1; then
  gcloud container clusters delete "$CLUSTER" --region "$REGION" --project "$PROJECT" --quiet
else
  echo "Không thấy cluster $CLUSTER ở $REGION."
fi

if [[ "${GCP_PROD_DELETE_DISKS:-}" == "yes" && -f "$DISK_FILE" ]]; then
  echo "Xoá Persistent Disk đã ghi trong prod-disk-names.txt."
  while read -r name; do
    [[ -n "$name" ]] || continue
    zone=""
    for z in a b c; do
      if gcloud compute disks describe "$name" --zone "${REGION}-${z}" --project "$PROJECT" >/dev/null 2>&1; then
        zone="${REGION}-${z}"
        break
      fi
    done
    if [[ -n "$zone" ]]; then
      gcloud compute disks delete "$name" --zone "$zone" --project "$PROJECT" --quiet || echo "  bỏ qua $name"
    else
      echo "  không thấy disk $name trong ${REGION}-a/b/c"
    fi
  done <"$DISK_FILE"
else
  echo "Giữ đĩa Retain. Xoá sau khi đã backup: GCP_PROD_DELETE_DISKS=yes GCP_PROD_CONFIRM=yes $0"
  if [[ -f "$DISK_FILE" ]]; then
    sed 's/^/  /' "$DISK_FILE"
  fi
fi

echo "Đã xoá production $CLUSTER. Demo không nằm trong lệnh này."
