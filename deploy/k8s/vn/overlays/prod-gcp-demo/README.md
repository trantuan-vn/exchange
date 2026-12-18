# Overlay demo GKE — sổ `vn`

Bản này apply `overlays/prod` đã thu nhỏ lên một node GKE Standard. Không phải cụm nhận tiền thật.

GCP không có node Always Free tương đương Ampere A1 của OCI. Một node `e2-standard-4` (4 vCPU, 16 GB) ở `asia-southeast1-a`, boot disk 50 GB. Ổ dữ liệu là `standard-rwo`, mỗi volume 10 GB vì Persistent Disk cân bằng không tạo được nhỏ hơn.

Một node không có bốn nhóm nút. Overlay giữ workload của prod, rồi:

- gộp mọi pod lên nhãn `pool=demo` và `topology.kubernetes.io/region=vn`
- một replica cho sequencer, edge, NATS, Redis, Postgres
- bỏ HPA, PrometheusRule, và pod giữ chỗ `edge-overprovisioning`
- HSM `dev` / `fake`

```bash
gcloud auth login
gcloud config set project PROJECT_ID
GCP_DEMO_CONFIRM=yes ./deploy/gcp/gke-demo-up.sh
GCP_DEMO_CONFIRM=yes ./deploy/gcp/gke-demo-down.sh
```

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-gcp-demo | kubectl apply -f -
```

Secret `exchange-vn` trong overlay prod vẫn là giá trị mẫu. Đổi secret trước khi đưa dữ liệu thật vào node này.
