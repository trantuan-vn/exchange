# Production OCI — sổ `vn`

Cụm OKE trả phí cho sổ Việt Nam, đủ vai của overlay `prod` và trần pod của mốc 10 triệu tài khoản trong [spec scale](../../../../../docs/spec/12-scale-k8s.md). Demo Always Free vẫn là `deploy/oci/oke-demo-up.sh` và `overlays/prod-oci-demo`.

Cụm chạy ở region của tenancy. Mặc định là home region Singapore. OCI không có region Việt Nam. OKE giữ `topology.kubernetes.io/region` bằng region cloud, nên `oke-prod-up.sh` gắn `exchange.vn/region=vn` và overlay này schedule theo nhãn đó.

Một primary PostgreSQL. Sequencer hai pod, một holder, không HPA. Edge, API và WebSocket tự tăng trong trần dưới đây.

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

| Nhóm      | Mặc định | Shape          | Taint                     |
| --------- | -------- | -------------- | ------------------------- |
| `edge`    | 6        | 8 OCPU / 32 GB | không                     |
| `trade`   | 2        | 8 OCPU / 16 GB | `pool=trade:NoSchedule`   |
| `data`    | 3        | 8 OCPU / 64 GB | không                     |
| `custody` | 3        | 2 OCPU / 8 GB  | `pool=custody:NoSchedule` |

Thêm một bastion 1 OCPU, NAT gateway cho worker private, và load balancer flexible 400–8000 Mbps trước ingress-nginx (3 replica). API Kubernetes private, tunnel SSH qua bastion, cổng local `6444`.

Ổ `exchange-data` là block volume Higher Performance (20 VPU/GB), `Retain`, cho phép nới. Postgres 1 TiB, object storage 1 TiB, ClickHouse 500 GiB. Nới volume trước khi đầy. Phần lịch sử 10 năm nằm cùng database, cùng vùng, theo spec.

Ảnh hồ sơ ở MinIO trong cụm. Process ký SigV4 bằng `KYC_OBJECT_REGION`, và residency bắt giá trị đó là `vn`. Endpoint OCI từ chối chữ ký không mang tên region cloud, nên hồ sơ không trỏ thẳng sang OCI Object Storage.

## Chạy

Secret nằm ngoài git, trong `deploy/oci/state/secrets/` (thư mục `state/` đã bị ignore). Mỗi file là một Secret, `namespace: exchange-vn`, không còn chữ `CHANGE_ME` hay hai khoá PII mẫu của lab:

| File                  | `metadata.name`  |
| --------------------- | ---------------- |
| `exchange-vn.yaml`    | `exchange-vn`    |
| `postgres-roles.yaml` | `postgres-roles` |

`oke-prod-up.sh` tạo thêm bốn Secret `kubernetes.io/basic-auth` từ `postgres-roles` (`postgres-role-edge`, `postgres-role-sequencer`, `postgres-role-report`, `postgres-role-replica-reader`) vì CloudNativePG đọc mật khẩu role theo dạng đó.
| `exchange-vn-object.yaml` | `exchange-vn-object` |
| `mpc-material.yaml` | `mpc-material` |
| `sequencer-tls.yaml` | `sequencer-tls` |
| `edge-api-tls.yaml` | `edge-api-tls` |

Mẫu khoá nằm ở `secrets.example.yaml`, `postgres-roles.example.yaml`, `object-secret.example.yaml` của overlay prod. Overlay này bỏ các Secret mẫu đó lúc apply.

```bash
OCI_PROD_CONFIRM=yes ./deploy/oci/oke-prod-up.sh
```

Chạy lệnh trong terminal. Nếu OCI chưa gọi được, script mở trình duyệt để đăng nhập tenancy và lấy phiên tạm. Không cần tự tạo API token. Khi lệnh kết thúc, phiên tạm đó bị huỷ.

Gỡ cụm, giữ ổ dữ liệu:

```bash
OCI_PROD_CONFIRM=yes ./deploy/oci/oke-prod-down.sh
```

Xoá cả ổ đã ghi trong `deploy/oci/state/prod-volume-ids.txt`:

```bash
OCI_PROD_DELETE_VOLUMES=yes OCI_PROD_CONFIRM=yes ./deploy/oci/oke-prod-down.sh
```

Biến chỉnh được: `OCI_PROD_COMPARTMENT`, `OCI_PROD_K8S_VERSION`, `OCI_PROD_CLUSTER_TYPE`, `OCI_PROD_SHAPE`, `OCI_PROD_EDGE_SIZE`, `OCI_PROD_TRADE_SIZE`, `OCI_PROD_DATA_SIZE`, `OCI_PROD_CUSTODY_SIZE`.

Apply manifest lên cụm đã có nhãn và CSI block volume:

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod-oci | kubectl apply -f -
```

## Trước khi nhận tiền thật

- Trỏ tên miền Cloudflare vào cụm bằng `./deploy/bind-domain.sh prod <tên-miền>`. Lệnh mở trình duyệt để đăng nhập OCI và Cloudflare, dùng quyền tạm để tạo Tunnel tới ingress ClusterIP, rồi huỷ các phiên tạm khi xong. HTTPS phía trình duyệt do Cloudflare giữ.
- `HSM_ENV=production`, `HSM_PROVIDER=pkcs11`. Ảnh backend phải có module PKCS#11 và HSM phải tới được.
- Vault là một process, lưu file trên PVC. File init trên ổ đó chứa unseal key và root token để pod tự unseal sau restart. Chuyển unseal sang KMS trước khi giữ tiền khách. Đường khớp lệnh không gọi Vault.
- NAT của cụm này làm `oke-demo-up.sh` từ chối chạy, vì script demo dừng khi tenancy đã có NAT.
