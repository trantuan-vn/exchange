# Production EKS — sổ `vn`

Cụm Amazon EKS cho sổ Việt Nam. Cùng vai và cùng trần pod với overlay `prod-oci`: mốc 10 triệu tài khoản trong [spec scale](../../../../../docs/spec/12-scale-k8s.md).

Cụm mặc định `ap-southeast-1` (Singapore). AWS không có region Việt Nam. Nhãn `topology.kubernetes.io/region=vn` là vùng sổ.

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

Script lấy ba AZ đầu tiên của region rồi trải node group.

| Nhóm      | Số node | Máy                            | Taint                     |
| --------- | ------- | ------------------------------ | ------------------------- |
| `edge`    | 6       | `m6i.2xlarge` (8 vCPU, 32 GB)  | không                     |
| `trade`   | 2       | `m6i.2xlarge`                  | `pool=trade:NoSchedule`   |
| `data`    | 3       | `m6i.4xlarge` (16 vCPU, 64 GB) | không                     |
| `custody` | 3       | `m6i.large` (2 vCPU, 8 GB)     | `pool=custody:NoSchedule` |

API Kubernetes public. `aws eks update-kubeconfig` dùng IAM của tài khoản đang đăng nhập. Ingress-nginx tạo load balancer của AWS.

Ổ `exchange-data` là EBS `gp3` mã hoá, `Retain`, cho phép nới. Postgres 1 TiB, object storage 1 TiB, ClickHouse 500 GiB. Ảnh hồ sơ ở MinIO trong cụm vì chữ ký SigV4 dùng region sổ `vn`.

## Chạy

Secret ngoài git, trong `deploy/aws/state/secrets/`. Mỗi file là một Secret, `namespace: exchange-vn`, không còn `CHANGE_ME` hay hai khoá PII mẫu của lab:

| File                      | `metadata.name`      |
| ------------------------- | -------------------- |
| `exchange-vn.yaml`        | `exchange-vn`        |
| `postgres-roles.yaml`     | `postgres-roles`     |
| `exchange-vn-object.yaml` | `exchange-vn-object` |
| `mpc-material.yaml`       | `mpc-material`       |
| `sequencer-tls.yaml`      | `sequencer-tls`      |
| `edge-api-tls.yaml`       | `edge-api-tls`       |

```bash
aws sts get-caller-identity
AWS_PROD_CONFIRM=yes ./deploy/aws/eks-prod-up.sh
```

Gỡ cụm, giữ volume `Retain`:

```bash
AWS_PROD_CONFIRM=yes ./deploy/aws/eks-prod-down.sh
```

Xoá cả volume đã ghi trong `deploy/aws/state/prod-volume-ids.txt`:

```bash
AWS_PROD_DELETE_VOLUMES=yes AWS_PROD_CONFIRM=yes ./deploy/aws/eks-prod-down.sh
```

Biến chỉnh được: `AWS_REGION`, `AWS_CLUSTER`.

Apply lên cụm đã có nhãn và CSI EBS:

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-aws | kubectl apply -f -
```

Trước khi nhận tiền thật: đổi host `example.vn`, build lại frontend với `wss://ws.example.vn`, có module PKCS#11 trong ảnh backend, và chuyển unseal của Vault sang AWS KMS. Vault là một process, key unseal nằm trên chính ổ của nó.
