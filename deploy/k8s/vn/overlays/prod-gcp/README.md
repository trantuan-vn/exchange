# Production GKE — sổ `vn`

Cụm Google Kubernetes Engine cho sổ Việt Nam. Cùng vai và cùng trần pod với overlay `prod-oci`: mốc 10 triệu tài khoản trong [spec scale](../../../../../docs/spec/12-scale-k8s.md).

Cụm regional mặc định `asia-southeast1` (Singapore). GCP không có region Việt Nam. Nhãn `topology.kubernetes.io/region=vn` là vùng sổ.

Một primary PostgreSQL. Sequencer hai pod, một holder, không HPA.

|                               | Mốc thiết kế                         |
| ----------------------------- | ------------------------------------ |
| Tài khoản                     | 10.000.000                           |
| Phiên và WebSocket đồng thời  | 300.000                              |
| Đọc REST                      | 20.000 yêu cầu/giây                  |
| Lệnh trên thị trường nóng     | 2.000/giây bền                       |
| `edge-ws`                     | 2 tới 20 pod, 20.000 kết nối mỗi pod |
| `edge-api`                    | 2 tới 16 pod                         |
| `frontend` / `frontend-admin` | 2 tới 16 / 2 tới 6                   |
| `sequencer`                   | 2, mỗi pod 4 CPU, QoS Guaranteed     |

## Node

`num-nodes` của cụm regional là số node mỗi zone. Script tạo tổng số node ở cột này.

| Nhóm      | Tổng | Máy                               | Zone    | Taint                     |
| --------- | ---- | --------------------------------- | ------- | ------------------------- |
| `edge`    | 6    | `e2-standard-8` (8 vCPU, 32 GB)   | a, b, c | không                     |
| `trade`   | 2    | `e2-standard-8`                   | a, b    | `pool=trade:NoSchedule`   |
| `data`    | 3    | `e2-standard-16` (16 vCPU, 64 GB) | a, b, c | không                     |
| `custody` | 3    | `e2-standard-2` (2 vCPU, 8 GB)    | a, b, c | `pool=custody:NoSchedule` |

API Kubernetes public, `gcloud container clusters get-credentials` dùng IAM của tài khoản đang đăng nhập. Ingress-nginx tạo load balancer TCP của GCP.

Ổ `exchange-data` là Persistent Disk `pd-ssd`, `Retain`, cho phép nới. Postgres 1 TiB, object storage 1 TiB, ClickHouse 500 GiB. Ảnh hồ sơ ở MinIO trong cụm vì chữ ký SigV4 dùng region sổ `vn`.

## Chạy

Secret ngoài git, trong `deploy/gcp/state/secrets/`. Mỗi file là một Secret, `namespace: exchange-vn`, không còn `CHANGE_ME` hay hai khoá PII mẫu của lab:

| File                      | `metadata.name`      |
| ------------------------- | -------------------- |
| `exchange-vn.yaml`        | `exchange-vn`        |
| `postgres-roles.yaml`     | `postgres-roles`     |
| `exchange-vn-object.yaml` | `exchange-vn-object` |
| `mpc-material.yaml`       | `mpc-material`       |
| `sequencer-tls.yaml`      | `sequencer-tls`      |
| `edge-api-tls.yaml`       | `edge-api-tls`       |

```bash
gcloud auth login
gcloud config set project PROJECT_ID
GCP_PROD_CONFIRM=yes ./deploy/gcp/gke-prod-up.sh
```

Gỡ cụm, giữ đĩa `Retain`:

```bash
GCP_PROD_CONFIRM=yes ./deploy/gcp/gke-prod-down.sh
```

Xoá cả đĩa đã ghi trong `deploy/gcp/state/prod-disk-names.txt`:

```bash
GCP_PROD_DELETE_DISKS=yes GCP_PROD_CONFIRM=yes ./deploy/gcp/gke-prod-down.sh
```

Biến chỉnh được: `GCP_PROJECT`, `GCP_REGION`, `GCP_CLUSTER`.

Apply lên cụm đã có nhãn và CSI Persistent Disk:

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-gcp | kubectl apply -f -
```

Trước khi nhận tiền thật: đổi host `example.vn`, build lại frontend với `wss://ws.example.vn`, có module PKCS#11 trong ảnh backend, và chuyển unseal của Vault sang Cloud KMS. Vault là một process, key unseal nằm trên chính ổ của nó.
