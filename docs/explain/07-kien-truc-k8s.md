# Kiến trúc Kubernetes

Manifest trong `deploy/k8s` dựng hai sổ lab và một overlay prod cho sổ `vn`. Lab chạy binary `backend` không đối số, vai `all`, một replica. Overlay prod đưa từng vai ra Deployment riêng. Vai và cổng của binary nằm ở [tiến trình](06-tien-trinh.md). Khi lệch về đích chịu tải, [spec scale](../spec/12-scale-k8s.md) thắng. File này nói manifest đang lắp thế nào.

## 1. Ba lối apply

| Lối          | Lệnh                                                        | Cái được dựng                               |
| ------------ | ----------------------------------------------------------- | ------------------------------------------- |
| Kind local   | `kubectl apply -k deploy/k8s/kind`                          | Cả hai lab, host `*.localhost`              |
| Lab một sổ   | `kubectl apply -k deploy/k8s/internal` hoặc `deploy/k8s/vn` | Một namespace                               |
| Prod sổ `vn` | `kubectl apply -k deploy/k8s/vn/overlays/prod`              | Lab `vn` cộng vai tách, pool, NetworkPolicy |

Cụm kind lấy tên từ `deploy/k8s/kind/cluster.yaml`: cụm `exchange`, node `kindest/node:v1.32.2`, một control-plane và một worker. Control-plane map cổng host `80` và `443`. File cụm không apply lên cụm thật. Kustomize kind gồm `deploy/k8s/internal` và `deploy/k8s/vn`, rồi vá host và HSM. Overlay prod không nằm trong lối đó.

Ảnh lab: `exchange-backend`, `exchange-frontend`, `exchange-frontend-admin`, `exchange-bots`, tag `internal` hoặc `vn`. Ảnh MPC `exchange-mpc:vn` chỉ có trong overlay prod, build từ `apps/backend/Dockerfile.mpc`.

## 2. Lab: một process mỗi sổ

Hai namespace, `exchange-internal` và `exchange-vn`. Mỗi sổ một Deployment `backend` `replicas: 1`, không truyền đối số. Service `backend` chỉ cổng `8888`. Tăng replica của Deployment đó là hai sổ nhớ.

|                       | `internal`                                                         | `vn`                                             |
| --------------------- | ------------------------------------------------------------------ | ------------------------------------------------ |
| Ảnh backend           | `test-tools`, `config.toml`                                        | không `test-tools`, `config.vn.toml`             |
| HSM trong ConfigMap   | `dev` / `fake`                                                     | `production` / `pkcs11`                          |
| Bot `exchange-bots`   | `replicas: 1`, `VENUE_ID=internal`                                 | `replicas: 0`                                    |
| Host UI / API / admin | `internal.example`, `api.internal.example`, `ops.internal.example` | `example.vn`, `api.example.vn`, `ops.example.vn` |

Kind đổi host `vn` thành `vn.localhost`, `api.vn.localhost`, `ops.vn.localhost`, và host `internal` thành `internal.localhost`, `api.internal.localhost`, `ops.internal.localhost`. Kind cũng ghi `HSM_ENV=dev`, `HSM_PROVIDER=fake` cho ConfigMap `exchange-vn`.

Ingress API trỏ Service `backend:8888`. Ingress WebSocket cùng host API, path `/ws`, timeout đọc và ghi `3600`, tắt buffer. Host `ops.*` trỏ `frontend-admin:3001`. `OPS_ADDR` trong ConfigMap là `127.0.0.1:8002`. Lab không có Service `ops`, nên trình duyệt ngoài pod không tới router nhân sự.

Hồ sơ định danh nằm trên PVC `kyc-store`, `ReadWriteOnce`, 5Gi. Postgres là StatefulSet `postgres:17`, một replica, database `exchange`. ClickHouse và Vault là bản một pod. Vault và backend cùng mount PVC `vault-tokens`. Job `init-exchange` chạy `init_exchange` một lần, bỏ qua token và thị trường đã có.

Frontend và frontend-admin mỗi cái một replica. Mỗi workload có request, limit và PodDisruptionBudget `minAvailable: 1`. Lab không có HorizontalPodAutoscaler, không có NATS, Redis, object storage, signer hay cụm MPC.

## 3. Overlay prod sửa lab

`overlays/prod/kustomization.yaml` lấy nguyên lab `vn` rồi vá. Những chỗ sau là trạng thái sau khi kustomize:

- Deployment `backend` còn trong danh sách, `replicas: 0`. Pod vai `all` không được xếp.
- PVC `kyc-store` bị xóa. ConfigMap bỏ `KYC_STORE`. Ảnh hồ sơ đọc `KYC_OBJECT_ENDPOINT=http://object-storage:9000`, bucket `kyc-vn`, vùng `vn`.
- StatefulSet, Service, PVC và PodDisruptionBudget `postgres` của lab bị xóa. Thay bằng Cluster CloudNativePG tên `postgres`, `instances: 2`, database `exchange`. Operator tạo `postgres-rw` và `postgres-ro`. Pooler `postgres-pool` chạy PgBouncer chế độ transaction. Backup WAL tới `s3://exchange-vn-backup/postgres` trên cùng object storage, giữ 30 ngày.
- `SCALE_OVERLAY=prod`. `OPS_ADDR=0.0.0.0:8002`. Process sổ đã niêm thoát nếu cổng ops là loopback hoặc trùng `PORT`.
- `PG_HOST=postgres-rw`. `PG_REPLICA_HOST=postgres-ro`. `NATS_URL=nats://nats:4222`. `REDIS_URL=redis://redis-0.redis:6379`. `METRICS_ADDR=0.0.0.0:9090`. `VAULT_AUTH=kubernetes`.
- `NEXT_PUBLIC_OPS_BASE_URL` thành `https://ops.example.vn`. Pod `frontend-admin` đặt `OPS_UPSTREAM=http://ops:8002` và chỉ nhận request cùng origin.
- Workload gắn Secret `backend-vault-token`, không gắn PVC `vault-tokens`. Job `init-exchange` của lab vẫn mount PVC đó.

Role PostgreSQL `edge`, `sequencer`, `report`, `replica_reader` được khai trong Cluster, login bật, mật khẩu lấy từ Secret `postgres-roles`. Process lúc khởi động thu hồi `CONNECT` của `report`.

## 4. Sơ đồ overlay prod

Bốn nhóm nút, nhãn `pool` và `topology.kubernetes.io/region=vn`. Nhóm `trade` và `custody` có taint `NoSchedule`. Pod không khai toleration tương ứng không lên hai nhóm đó. ConfigMap `node-pools` ghi autoscaler chỉ thêm nút `edge`.

```mermaid
flowchart LR
  subgraph Edge["pool edge"]
    FE["frontend :3000"]
    Admin["frontend-admin :3001"]
    API["edge-api :8888<br/>cửa :9102"]
    WS["edge-ws :8888"]
    Ops["ops :8002"]
    Strat["strategy"]
  end

  subgraph Trade["pool trade"]
    Seq["sequencer<br/>ready :9100<br/>lệnh :9101"]
  end

  subgraph Data["pool data"]
    RW["postgres-rw"]
    RO["postgres-ro"]
    Pool["postgres-pool"]
    NATS["nats :4222"]
    CH["clickhouse"]
    In["ingest"]
    Surv["surveillance"]
  end

  subgraph Custody["pool custody"]
    Signer["signer"]
    Coord["mpc-coordinator :8090"]
    P["mpc-1 mpc-2 mpc-3"]
  end

  FE -.-> API
  Admin -.-> Ops
  API -->|"mTLS :9101"| Seq
  API --> Pool
  WS --> RO
  WS --> NATS
  Ops --> Pool
  Strat -->|"HTTP :9102"| API
  Seq --> RW
  Seq --> NATS
  In --> RW
  In --> CH
  Surv --> RO
  Signer --> Coord
  Coord --> P
```

Giải thích:

1. Trình duyệt khách tải UI từ `frontend`. REST đi `api.example.vn` tới Service `edge-api:8888`. WebSocket đi `ws.example.vn` tới Service `edge-ws:8888`.
2. UI nhân sự vẫn là `frontend-admin` trên `ops.example.vn`. Trình duyệt gọi cùng host đó. Pod chuyển `/ops` tới Service `ops:8002`. NetworkPolicy chỉ cho pod `frontend-admin` vào cổng đó. Ingress `api` không có path `/ops`.
3. `edge-api` chuyển đặt và hủy tới `https://sequencer:9101`. Service `sequencer` chỉ nhận pod sẵn sàng. Probe `/ready` trả `holder` khi pod giữ epoch, `standby` thì `503`, nên pod thứ hai không vào Endpoint cổng lệnh.
4. `strategy` và `ops` đặt lệnh nội bộ qua Service `edge-api-door:9102`, path `/internal/strategy/commands`.
5. `ingest` đọc `postgres-rw` và ghi ClickHouse. `surveillance` đọc `postgres-ro`.
6. Signer, coordinator và ba participant dùng ảnh `exchange-mpc:vn`. `custodyd` và `fiatd` dùng ảnh `exchange-backend:vn`. Cụm không có Ingress.

## 5. Workload overlay prod

| Workload                                               | Replica        | Lệnh                          | Nhóm nút       | Postgres                            |
| ------------------------------------------------------ | -------------- | ----------------------------- | -------------- | ----------------------------------- |
| `backend`                                              | 0              | mặc định của image, vai `all` | cùng nút Vault | `postgres-rw` nếu pod được bật      |
| `edge-api`                                             | 2, HPA tới 6   | `backend edge-api`            | `edge`         | `postgres-pool`                     |
| `edge-ws`                                              | 2, HPA tới 6   | `backend edge-ws`             | `edge`         | `postgres-ro` qua `PG_REPLICA_HOST` |
| `sequencer`                                            | 2, không HPA   | `backend sequencer`           | `trade`        | `postgres-rw`                       |
| `ops`                                                  | 1              | `backend ops`                 | `edge`         | `postgres-pool`                     |
| `strategy`                                             | 1              | `backend strategy`            | `edge`         | `postgres-pool`                     |
| `surveillance`                                         | 1              | `backend surveillance`        | `data`         | `postgres-ro`                       |
| `ingest`                                               | 1, không HPA   | `backend ingest`              | `data`         | `postgres-rw`                       |
| `frontend`                                             | 1, HPA 2 tới 8 | image Next.js                 | `edge`         | —                                   |
| `frontend-admin`                                       | 1, HPA 2 tới 4 | image Next.js                 | `edge`         | —                                   |
| `bots`                                                 | 0              | image bot                     | `edge`         | `EXCHANGE_URL=http://edge-api:8888` |
| `vault-token-renewer`                                  | 1              | `vault_token_renewer`         | `data`         | —                                   |
| `nats`                                                 | 3              | `nats:2.10 -js`               | `data`         | —                                   |
| `redis`                                                | 2              | `redis:7`                     | `data`         | —                                   |
| `object-storage`                                       | 1              | MinIO                         | `data`         | —                                   |
| `signer`, `mpc-coordinator`, `mpc-1`, `mpc-2`, `mpc-3` | 1              | ảnh MPC                       | `custody`      | —                                   |
| `custodyd`, `fiatd`                                    | 1              | binary cùng tên               | `custody`      | —                                   |
| `edge-overprovisioning`                                | 1              | `pause`                       | `edge`         | —                                   |

`sequencer` để request bằng limit, anti-affinity bắt buộc theo hostname, `PodDisruptionBudget` `minAvailable: 1`, `maxUnavailable: 0`, `maxSurge: 1`. `preStop` đợi tối đa 25 giây rồi thoát khi `/ready` không còn là `holder`. Job `sequencer-promote` nằm `suspend: true`. Apply không đổi holder.

`edge-ws` có `preStop`: `POST /internal/drain` trên loopback rồi ngủ 30 giây. `terminationGracePeriodSeconds` là 45.

HPA đọc metric ngoài `exchange_*_scale_ratio` do PrometheusRule ghi. Sequencer, ingest và Deployment `backend` không có HPA.

Deployment `edge-overprovisioning` giữ một pod `pause` ưu tiên âm, để autoscaler dành chỗ trên nhóm `edge`. Pod workload thật chiếm chỗ đó trước.

NATS bật JetStream. Job `nats-stream` tạo stream `EVENTS`, subject `market.>` và `account.>`, tuổi tối đa 60 giây, ba replica. Process trong ảnh gửi `PUB`/`SUB` tới `nats:4222`. Redis `redis-0` là primary, `redis-1` theo sau. URL trong ConfigMap trỏ `redis-0`. Mất Redis thì đọc lại PostgreSQL. Redis không giữ sổ cái.

Policy MPC gắn từ `deploy/mpc/policy.toml` và `deploy/mpc/whitelist` vào ConfigMap `mpc-policy`. File trong repo đang `paused = true`. Participant là `mpc-1`, `mpc-2`, `mpc-3`, cổng `8091`. Coordinator gọi `1=http://mpc-1:8091,2=http://mpc-2:8091,3=http://mpc-3:8091`.

Prometheus cào `GET /metrics` mỗi 15 giây, cổng `9090`, trên pod có nhãn `backend`, `edge-api`, `edge-ws`, `sequencer`, `ops`, `strategy`, `surveillance`. Cổng metric không có Ingress. Service `backend-metrics` vẫn chọn `app: backend`.

## 6. Host và cửa mạng

| Host             | Service          | Cổng |
| ---------------- | ---------------- | ---- |
| `example.vn`     | `frontend`       | 3000 |
| `api.example.vn` | `edge-api`       | 8888 |
| `ws.example.vn`  | `edge-ws`        | 8888 |
| `ops.example.vn` | `frontend-admin` | 3001 |

Ingress `exchange-vn` (UI, API, UI nhân sự) đặt `limit-rps: 20` và tắt buffer. Ingress WebSocket thêm `limit-rps: 10`, `limit-connections: 20`, và ba annotation `exchange.vn/ws-*` ghi trần handshake. Timeout đọc và ghi `3600` giữ từ Ingress lab.

NetworkPolicy `default-deny-ingress` chặn vào mọi pod, rồi từng policy mở cửa:

| Policy                                       | Cửa được mở                                                                                    |
| -------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| `ingress-frontend`, `ingress-frontend-admin` | Namespace có nhãn `exchange.vn/ingress=allow`                                                  |
| `ingress-ops`                                | Chỉ pod `frontend-admin` vào `8002`. Cổng `9090` vẫn mở để cào metric                          |
| `edge-api`                                   | Ingress và `bots` vào `8888`. `strategy` và `ops` vào `9102`                                   |
| `edge-ws`                                    | Ingress vào `8888`. Ra replica, Redis, NATS, Vault. Không ra primary                           |
| `sequencer-commands`                         | Mọi nguồn vào `9100` và `9090`. Chỉ `edge-api` vào `9101`                                      |
| `bots-edge-api`                              | DNS và `edge-api:8888`                                                                         |
| `custody-signer`                             | DNS, primary, Vault, coordinator cổng `8090`                                                   |
| `custody-coordinator`                        | Coordinator tới participant                                                                    |
| `custody-participant`                        | Chỉ coordinator vào `8091`                                                                     |
| `postgres-primary`                           | `pgbouncer`, `sequencer`, `ingest`, `signer`, `custodyd`, `fiatd`, replica                     |
| `postgres-replica`                           | `edge-api`, `edge-ws`, `surveillance`                                                          |
| `pgbouncer`                                  | `edge-api`, `ops`, `strategy`, `ingest`                                                        |
| `nats`                                       | Các pod NATS với nhau. `sequencer`, `edge-api`, `edge-ws`, `ingest`, `surveillance` vào `4222` |
| `clickhouse`                                 | `ingest` và `edge-api`                                                                         |
| `object-storage`                             | `edge-api`, `ops`, cụm Postgres, cổng `9000`                                                   |
| `vault`                                      | Mọi pod trong namespace, cổng `8200`                                                           |

Nhóm custody không nhận namespace khác. Secret `mpc-material` và Secret TLS `sequencer-tls` tạo ngoài git. Kustomize prod có `postgres-roles.example.yaml` và `object-secret.example.yaml`.

## 7. Việc manifest cố định

- Lab và kind không dựng overlay prod. Overlay prod không phải bản nhận tiền thật cho đến khi mốc trong spec scale được đo trên cụm trong vùng.
- Sổ `internal` không có overlay prod. Kind chạy sổ đó ở dạng lab, bot một replica.
- Bot sổ `vn` để `replicas: 0` vì binary hiện tại thoát `MIRROR_FORBIDDEN` khi `VENUE_ID=vn`.
- Một holder khớp lệnh là pod sequencer đang `/ready`. Deployment `backend` `replicas: 0` để pod vai `all` không mở sổ nhớ thứ hai.
- File policy MPC trong repo vẫn tạm dừng. Cụm trả lời health và từ chối ký cho đến khi ConfigMap `mpc-policy` đổi.
