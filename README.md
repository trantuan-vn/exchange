# Exchange

Sàn giao dịch tập trung giao ngay. Một mã nguồn chạy hai sổ tách biệt: sổ thử `internal` và sổ Việt Nam `vn`. Mỗi sổ có PostgreSQL, ClickHouse, Vault và thư mục dữ liệu riêng. Không có lệnh chuyển số dư từ sổ này sang sổ kia.

## Cấu trúc

```
exchange/
├── apps/
│   ├── backend/              # Axum, matching engine, sổ cái, KYC, lưu ký, cổng VND, cổng vận hành
│   ├── frontend/             # Next.js cho khách
│   ├── frontend_admin/       # Next.js cho nhân sự, chỉ gọi /ops trên loopback
│   └── bots/                 # Bot tạo thanh khoản, gọi REST như một khách
├── packages/
│   ├── shared/               # openapi.json, ops.openapi.json, websocket.json
│   ├── sdk-rust/             # Client Rust sinh từ schema
│   ├── sdk-typescript/       # Client TypeScript sinh từ schema
│   ├── sdk-python/           # Client Python sinh từ schema
│   └── test-utils/           # Database và engine cho test Rust
├── docs/
│   ├── handover/             # Tài liệu chuyển giao cho đội phát triển mới
│   ├── explain/              # Repo đang được lắp thế nào
│   ├── spec/                 # Spec giai đoạn và lệnh lập trình
│   ├── core/                 # 12 tài liệu đọc theo vai trò
│   └── ops/                  # Quy trình vận hành
├── deploy/
│   ├── local/                # Env của hai stack Docker
│   ├── vault/                # Vault local
│   ├── mpc/                  # Policy MPC local
│   ├── railway/vn/           # Triển khai sổ vn
│   └── k8s/vn/               # Triển khai sổ vn
├── docker-compose.yaml
├── docker-compose.internal.yaml
├── docker-compose.vn.yaml
└── justfile
```

## Hai sổ

Hai stack dùng chung cổng host nên mỗi lúc chỉ chạy một stack. Volume và thư mục dữ liệu của stack kia vẫn còn trên đĩa.

|            | `internal`                                        | `vn`                                                    |
| ---------- | ------------------------------------------------- | ------------------------------------------------------- |
| Lệnh       | `just compose-internal-up`                        | `just compose-vn-up`                                    |
| Dữ liệu    | `data/internal/`                                  | `data/vn/`                                              |
| Backend    | biên dịch kèm `test-tools`, có faucet             | không `test-tools`                                      |
| Thị trường | các cặp `*/USDC` trong `apps/backend/config.toml` | `BTC/VND`, `ETH/VND` trong `apps/backend/config.vn.toml` |
| KYC        | tắt                                               | bật                                                     |
| MPC        | không bật                                         | profile `mpc`: signer và cụm 2-of-3                     |

`just compose` không tham số thì vào sổ `vn`. `just backend` trên máy host biên dịch `test-tools` và dùng database của sổ `internal`.

## Bắt đầu

Cần [Rust](https://rustup.rs/) 1.90, [Bun](https://bun.sh/), [Docker](https://www.docker.com/) Compose, [Just](https://github.com/casey/just), Python 3 và [uv](https://docs.astral.sh/uv/) (SDK Python).

Secret local (`PII_KEY`, mật khẩu Vault) nằm ở `.env`, không commit. Mỗi stack tự bootstrap Vault riêng lần đầu.

```bash
# Sổ thử: faucet, bot USDC, data/internal
just compose-internal-up

# Sổ Việt Nam: không test-tools, profile mpc, data/vn
just compose-vn-up
```

Reset một stack:

```bash
just db-reset-internal
just db-reset-vn
```

### Chạy từng phần

`just db` khởi tạo database sổ `internal` để chạy backend trên máy host.

```bash
just install    # bun install và uv sync cho SDK Python
just db         # Vault, PostgreSQL, ClickHouse, migrate, init sổ internal
just backend    # API kèm test-tools, cổng 8888
just frontend   # sinh type rồi chạy Next.js
just bots       # bot tạo thanh khoản
```

### Cổng trên máy host

| Dịch vụ           | Địa chỉ                        |
| ----------------- | ------------------------------ |
| Giao diện khách   | http://localhost:3000          |
| Giao diện nhân sự | http://127.0.0.1:3001          |
| REST và WebSocket | http://localhost:8888          |
| Swagger           | http://localhost:8888/api/docs |
| Cổng vận hành     | http://127.0.0.1:8002          |
| PostgreSQL        | `postgresql://localhost:5433`  |
| ClickHouse        | http://localhost:8123          |
| Vault             | http://127.0.0.1:8200          |

Trình duyệt khách tải UI từ cổng `3000` rồi tự gọi `localhost:8888`. Frontend không proxy API. Cổng nhân sự chỉ gọi `/ops` trên loopback.

## Thử giao diện

Chạy sổ thử. Cổng `3001` chỉ có khi Compose đang chạy, không có khi chỉ chạy `just frontend`.

```bash
just compose-internal-up
```

### Cổng khách, http://localhost:3000

Mở đúng `localhost`, không mở `127.0.0.1`. Passkey gắn origin `http://localhost:3000`.

1. Bấm **Đăng nhập**, rồi **Tạo passkey mới**.
2. Trình duyệt hỏi khóa. Sổ `internal` không bật KYC, tạo xong là vào được sàn.
3. Mở lại menu tài khoản, chọn **Cấp số thử** để nhận 1000 đơn vị của một tài sản. Mục này chỉ có trên sổ thử.

### Cổng nhân sự, http://127.0.0.1:3001

Thay hai địa chỉ bằng hai địa chỉ ví khác nhau, rồi chạy một lần trên Postgres của sổ đang mở. Sổ `vn` thì đổi tên container thành `exchange-vn-postgres` và `venue` thành `vn`.

```bash
docker exec -i exchange-internal-postgres psql -U postgres -d exchange <<'SQL'
SELECT * FROM staff_bootstrap(
  'internal',
  'Nhân sự một',
  '0x8d9d30A53a55723ef844cf60d8f497Cc03411452',
  ARRAY['kyc', 'withdrawals', 'market', 'reconciliation', 'compliance', 'engineering', 'legal', 'support'],
  'Nhân sự hai',
  '0x95e2a5Aad1cbff216b494117e304E37ddc4e3847',
  ARRAY['kyc', 'withdrawals', 'market', 'reconciliation', 'compliance', 'engineering', 'legal', 'support']
);
SQL
```

Mở http://127.0.0.1:3001 và bấm **Ký và vào** bằng một trong hai địa chỉ đó.

## Railway và Kubernetes

Cả hai chỉ đưa sổ `vn`: không `test-tools`, không faucet. Biến, Vault và cảnh báo HSM nằm ở [Railway](deploy/railway/vn/README.md) và [Kubernetes](deploy/k8s/vn/README.md).

### Railway

Mỗi service trỏ một file trong `deploy/railway/vn/`. Root directory của repo giữ nguyên. Dockerfile vẫn nằm trong `apps/`.

| Service        | File                          |
| -------------- | ----------------------------- |
| backend        | `backend.railway.toml`        |
| frontend       | `frontend.railway.toml`       |
| frontend-admin | `frontend-admin.railway.toml` |
| bots           | `bots.railway.toml`           |

Postgres và ClickHouse là plugin Railway hoặc instance riêng. Backend đọc `PG_HOST` và `CH_HOST`. Vault phải có trước backend. Token workload mount vào `VAULT_TOKEN_DIR`.

Biến chép từ `deploy/railway/vn/env.example`, rồi đổi hostname. Build backend để `CARGO_FEATURES` trống và `BACKEND_CONFIG=config.vn.toml`. `NEXT_PUBLIC_API_URL` cùng `NEXT_PUBLIC_WS_URL` là URL công khai của backend. `PASSKEY_ORIGIN` khớp origin trình duyệt. `NEXT_PUBLIC_OPS_BASE_URL` là URL cổng nhân sự.

### Kubernetes

Sửa host trong `deploy/k8s/vn/ingress.yaml` và `deploy/k8s/vn/configmap.yaml` (`example.vn`, `api.example.vn`, `ops.example.vn`). Copy `deploy/k8s/vn/secrets.example.yaml` thành Secret thật, không commit. `kustomization.yaml` gắn tag `exchange-*:vn`. Đổi registry trước khi apply lên cụm thật.

```bash
docker build -f apps/backend/Dockerfile \
  --build-arg BACKEND_CONFIG=config.vn.toml \
  -t exchange-backend:vn .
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

Postgres, ClickHouse và Vault trong bộ manifest là bản tối thiểu. Cụm vận hành thay bằng dịch vụ có backup, Vault HA trong lãnh thổ. Lab chưa có HSM thì dùng lệnh patch trong README Kubernetes. Bản lab đó không nhận tiền thật.

## Tài liệu

Đọc [tài liệu chuyển giao](docs/handover/README.md) trước nếu bạn mới nhận dự án. Đọc [giải thích repo](docs/explain/README.md) trước khi sửa Compose hoặc luồng dữ liệu. Khi spec giai đoạn và tài liệu cốt lõi lệch nhau ở việc đang làm, spec giai đoạn thắng.

| Bộ                                                     | Dùng khi                                                                                |
| ------------------------------------------------------ | --------------------------------------------------------------------------------------- |
| [docs/handover](docs/handover/README.md)               | Đội mới: URD, SRS, hướng dẫn người dùng, kiến trúc, API, triển khai, checklist bàn giao |
| [docs/explain](docs/explain/README.md)                 | Bản đồ thư mục, hai sổ, tiến trình, cổng, luồng đang chạy                               |
| [docs/core](docs/core/README.md)                       | Đọc theo vai trò: pháp lý, KYC, kiến trúc, engine, sổ cái, API                          |
| [docs/spec](docs/spec/00-khung-san-pham.md)            | Khung sản phẩm và spec từng giai đoạn                                                   |
| [docs/spec/12-scale-k8s.md](docs/spec/12-scale-k8s.md) | Tách process để một sổ chịu hàng triệu tài khoản trên Kubernetes                        |
| [deploy/local](deploy/local/README.md)                 | Hai stack Docker trên máy dev                                                           |
| [deploy/railway/vn](deploy/railway/vn/README.md)       | Đưa sổ `vn` lên Railway                                                                 |
| [deploy/k8s/vn](deploy/k8s/vn/README.md)               | Đưa sổ `vn` lên Kubernetes                                                              |

## Lệnh thường dùng

```bash
just types       # sinh OpenAPI, WebSocket schema và SDK
just test        # cargo test --workspace
just fmt         # bun format và cargo fmt
just lint        # bun lint và cargo clippy
just db-prepare  # cargo sqlx prepare
```

Danh sách đầy đủ: `just --list`.

## Giấy phép

[MIT](LICENSE)
