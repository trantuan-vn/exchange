# Kubernetes — sổ `internal`

Sổ thử: ảnh build với `test-tools`, HSM `fake`, cặp thị trường từ `config.toml`. Không nhận tiền thật. Namespace `exchange-internal`.

```bash
docker build -f apps/backend/Dockerfile \
  --build-arg CARGO_FEATURES="--features test-tools" \
  --build-arg BACKEND_CONFIG=config.toml \
  -t exchange-backend:internal .
docker build -f apps/frontend/Dockerfile \
  --build-arg NEXT_PUBLIC_API_URL=https://api.internal.example \
  --build-arg NEXT_PUBLIC_WS_URL=wss://api.internal.example/ws \
  --build-arg NEXT_PUBLIC_TEST_TOOLS=1 \
  --build-arg NEXT_PUBLIC_VENUE_ID=internal \
  -t exchange-frontend:internal .
docker build -f apps/frontend_admin/Dockerfile \
  --build-arg NEXT_PUBLIC_OPS_BASE_URL=https://ops.internal.example \
  -t exchange-frontend-admin:internal .
docker build -f apps/bots/Dockerfile -t exchange-bots:internal .

kubectl apply -k deploy/k8s/internal
```

Sửa `secrets.example.yaml` thành Secret thật ngoài git trước khi đưa lên cụm có dữ liệu. Host trong `ingress.yaml` và `configmap.yaml` là `internal.example`.

Cụm kind local dùng `deploy/k8s/kind`, không dùng thư mục này trực tiếp.
