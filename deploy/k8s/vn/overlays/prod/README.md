# Overlay prod — sổ `vn`

Manifest này là đích trong lãnh thổ. Không apply từ máy lab và không nhận tiền thật cho đến khi mốc đo ở spec scale đạt trên cụm trong vùng.

`kubectl kustomize deploy/k8s/vn` vẫn là lab: một replica, không HPA, `OPS_ADDR` loopback, PVC `kyc-store`.

Overlay này:

- Service `ops` cổng 8002 và host `ops-api.example.vn`. Service `edge-api` và `backend` chỉ cổng 8888. Ingress `api` không có route `/ops`.
- `SCALE_OVERLAY=prod`. Process thoát nếu cổng ops trùng `PORT` hoặc vẫn là loopback.
- Ảnh hồ sơ ở object storage cùng vùng (`KYC_OBJECT_REGION=vn`). Không mount PVC `kyc-store`.
- CloudNativePG: primary, một replica, WAL để phục hồi theo thời điểm, `topology.kubernetes.io/region=vn`. PgBouncer chế độ transaction trên `postgres-pool`. Process `backend` nối `postgres-rw`, không đi qua pool.
- Prometheus cào `GET /metrics` mỗi 15 giây trên cổng 9090. Cổng đó không có Ingress. HPA chỉ `frontend` và `frontend-admin`. `backend` vẫn `replicas: 1` và không có HPA.
- `vault-token-renewer` một replica đăng nhập Vault theo ServiceAccount và gia hạn. Pod `backend` không ready khi file token còn trống vì chưa nghe cổng.

Nút trong vùng phải có nhãn `topology.kubernetes.io/region=vn`. Operator CloudNativePG được cài trên cụm đó trước khi apply. Auth method `kubernetes` của Vault, role `exchange-backend`, trỏ vào ServiceAccount `backend`, được bật một lần trên cụm, không phải mỗi pod.
