# Kubernetes — sổ `vn`

Manifest trong thư mục này chạy sổ Việt Nam. Image backend build không `test-tools`, config `config.vn.toml`.

```bash
# Build images (example tags)
docker build -f apps/backend/Dockerfile --build-arg BACKEND_CONFIG=config.vn.toml -t exchange-backend:vn .
docker build -f apps/frontend/Dockerfile \
  --build-arg NEXT_PUBLIC_API_URL=https://api.example.vn \
  --build-arg NEXT_PUBLIC_WS_URL=wss://api.example.vn/ws \
  -t exchange-frontend:vn .
docker build -f apps/frontend_admin/Dockerfile \
  --build-arg NEXT_PUBLIC_OPS_BASE_URL=https://ops.example.vn \
  -t exchange-frontend-admin:vn .
docker build -f apps/bots/Dockerfile -t exchange-bots:vn .

kubectl apply -k deploy/k8s/vn
```

Sửa `secrets.example.yaml` thành Secret thật ngoài git. Sửa host trong `ingress.yaml` và `configmap.yaml`.

`kustomization.yaml` dùng image tag `exchange-*:vn`. Đổi registry trước khi apply lên cluster thật.

Lab cluster chưa có HSM, sau khi apply:

```bash
kubectl -n exchange-vn patch configmap exchange-vn --type merge \
  -p '{"data":{"HSM_ENV":"dev","HSM_PROVIDER":"fake"}}'
kubectl -n exchange-vn rollout restart deploy/backend
```

Không dùng bản lab đó cho cụm nhận tiền thật.

Postgres/ClickHouse/Vault trong bộ này là bản tối thiểu để dựng được. Cụm vận hành nên thay bằng dịch vụ có backup, và Vault HA trong lãnh thổ.

Bộ manifest này là lab: `backend` một replica, một process vừa giữ sổ lệnh vừa phục vụ API. Tăng replica của Deployment đó tạo hai sổ nhớ. CI từ chối manifest lab nếu Deployment đó có `replicas` khác 1. Không có HorizontalPodAutoscaler trên lab.

Mỗi workload có request, limit và PodDisruptionBudget. Ingress `exchange-vn-ws` đặt timeout riêng cho đường `/ws` (đọc 3600 giây, tắt buffer) dù host WebSocket chưa tách. `OPS_ADDR` của lab vẫn là `127.0.0.1:8002`. Ảnh hồ sơ của lab vẫn ở PVC `kyc-store`. Postgres lab vẫn một replica, không pool.

Overlay prod nằm ở `overlays/prod`. Không apply overlay đó từ máy lab. Đích cho hàng triệu tài khoản nằm ở [spec scale](../../../docs/spec/12-scale-k8s.md).

Bot `exchange-bots` trên `vn` idle cho đến khi house quoter của giai đoạn E được mở bằng cấu hình pháp lý.
