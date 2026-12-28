# Overlay prod — sổ `vn`

Manifest này là đích trong lãnh thổ. Không apply từ máy lab và không nhận tiền thật cho đến khi mốc đo ở spec scale đạt trên cụm trong vùng.

`kubectl kustomize deploy/k8s/vn` vẫn là lab: một replica, không HPA, `OPS_ADDR` loopback, PVC `kyc-store`.

Overlay này:

- Service `ops` cổng 8002 chỉ nhận pod `frontend-admin`. Trình duyệt nhân sự gọi cùng host `ops.example.vn`, rồi pod đó chuyển `/ops` vào `http://ops:8002`. Không có Ingress riêng cho cổng ops. Service `edge-api` và `backend` chỉ cổng 8888. Ingress `api` không có route `/ops`.
- `SCALE_OVERLAY=prod`. Process thoát nếu cổng ops trùng `PORT` hoặc vẫn là loopback.
- Ảnh hồ sơ ở object storage cùng vùng (`KYC_OBJECT_REGION=vn`). Không mount PVC `kyc-store`.
- CloudNativePG: một primary, một replica, WAL để phục hồi theo thời điểm, `topology.kubernetes.io/region=vn`. PgBouncer chế độ transaction trên `postgres-pool`. Process `backend` nối `postgres-rw`, không đi qua pool. Không có primary thứ hai.
- Lịch sử đọc qua `postgres-ro` với role `replica_reader`. Role `report` bị thu hồi CONNECT. Redis primary `redis-0` và standby `redis-1` trên pool `data`. `statement_timeout` của `edge` là 2s, của `sequencer` là 5s. Lịch sử đã đóng quá 90 ngày chuyển vào schema `archive` cùng database, giữ 10 năm. Process `ingest` đứng ngoài vòng khớp lệnh.
- Prometheus cào `GET /metrics` mỗi 15 giây trên cổng 9090. Cổng đó không có Ingress. HPA cho `frontend`, `frontend-admin`, `edge-api`, và `edge-ws`. `sequencer`, `ingest`, và process `backend` gộp không có HPA. `backend` vẫn `replicas: 1`.
- `vault-token-renewer` một replica đăng nhập Vault theo ServiceAccount và gia hạn. Pod `backend` không ready khi file token còn trống vì chưa nghe cổng.

Nút trong vùng phải có nhãn `topology.kubernetes.io/region=vn` và một nhãn `pool`. Bốn nhóm:

| Nhóm      | Pod                                                                                              | Taint                     |
| --------- | ------------------------------------------------------------------------------------------------ | ------------------------- |
| `edge`    | frontend, frontend-admin, edge-api, edge-ws, ops, strategy, bots                                 | không                     |
| `trade`   | sequencer                                                                                        | `pool=trade:NoSchedule`   |
| `data`    | Postgres, PgBouncer, Redis, NATS ba pod, ClickHouse, object storage, ingest, surveillance, Vault | không                     |
| `custody` | signer, ba participant MPC, coordinator, custodyd, fiatd                                         | `pool=custody:NoSchedule` |

Pod không chịu taint `trade` hoặc `custody` không được xếp lên hai nhóm đó. Cluster autoscaler chỉ thêm nút `edge`. Deployment `edge-overprovisioning` giữ chỗ một nút edge (4 CPU, 8Gi), bằng tổng request của workload edge đang chạy làm tròn lên theo cỡ nút, đủ cho một lần gấp đôi. Pod thật chiếm chỗ đó trước. Sequencer là QoS Guaranteed, `replicas: 2`, anti-affinity bắt buộc theo hostname, không có HPA.

```bash
kubectl kustomize --load-restrictor LoadRestrictionsNone deploy/k8s/vn/overlays/prod | kubectl apply -f -
kubectl label node NODE pool=edge topology.kubernetes.io/region=vn
kubectl taint node -l pool=trade pool=trade:NoSchedule --overwrite
kubectl taint node -l pool=custody pool=custody:NoSchedule --overwrite
kubectl label ns ingress-nginx exchange.vn/ingress=allow
kubectl label ns cnpg-system exchange.vn/cnpg=allow
```

NetworkPolicy chặn ingress mặc định. Internet vào qua namespace ingress. Cổng lệnh sequencer chỉ nhận `edge-api`. `edge-ws` chỉ ra replica, không ra primary. Bot chỉ gọi `http://edge-api:8888`, cùng cửa lệnh với khách; tài khoản `house` dùng quỹ 128, không dùng 32 chỗ của khách. Nhóm custody không nhận namespace khác: signer chỉ tới coordinator, coordinator chỉ tới participant.

NATS là ba pod trên ba nút nhóm `data`. Ảnh `exchange-mpc:vn` build từ `apps/backend/Dockerfile.mpc`. `custodyd` và `fiatd` nằm trong ảnh `exchange-backend`. Secret `mpc-material` tạo ngoài git. Policy MPC gắn từ `deploy/mpc` đang tạm dừng.

Operator CloudNativePG được cài trên cụm đó trước khi apply. Auth method `kubernetes` của Vault, role `exchange-backend`, trỏ vào ServiceAccount `backend`, được bật một lần trên cụm, không phải mỗi pod.
