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

| | `internal` | `vn` |
| --- | --- | --- |
| Lệnh | `just compose-internal-up` | `just compose-vn-up` |
| Dữ liệu | `data/internal/` | `data/vn/` |
| Backend | biên dịch kèm `test-tools`, có faucet | không `test-tools` |
| Thị trường | các cặp `*/USDC` trong `apps/backend/config.toml` | `BTC/VND`, `BP/VND` trong `apps/backend/config.vn.toml` |
| KYC | tắt | bật |
| MPC | không bật | profile `mpc`: signer và cụm 2-of-3 |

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

| Dịch vụ | Địa chỉ |
| --- | --- |
| Giao diện khách | http://localhost:3000 |
| Giao diện nhân sự | http://127.0.0.1:3001 |
| REST và WebSocket | http://localhost:8888 |
| Swagger | http://localhost:8888/api/docs |
| Cổng vận hành | http://127.0.0.1:8002 |
| PostgreSQL | `postgresql://localhost:5433` |
| ClickHouse | http://localhost:8123 |
| Vault | http://127.0.0.1:8200 |

Trình duyệt khách tải UI từ cổng `3000` rồi tự gọi `localhost:8888`. Frontend không proxy API. Cổng nhân sự chỉ gọi `/ops` trên loopback.

## Tài liệu

Đọc [giải thích repo](docs/explain/README.md) trước khi sửa Compose hoặc luồng dữ liệu. Khi spec giai đoạn và tài liệu cốt lõi lệch nhau ở việc đang làm, spec giai đoạn thắng.

| Bộ | Dùng khi |
| --- | --- |
| [docs/explain](docs/explain/README.md) | Bản đồ thư mục, hai sổ, tiến trình, cổng, luồng đang chạy |
| [docs/core](docs/core/README.md) | Đọc theo vai trò: pháp lý, KYC, kiến trúc, engine, sổ cái, API |
| [docs/spec](docs/spec/00-khung-san-pham.md) | Khung sản phẩm và spec từng giai đoạn |
| [deploy/local](deploy/local/README.md) | Hai stack Docker trên máy dev |
| [deploy/railway/vn](deploy/railway/vn/README.md) | Đưa sổ `vn` lên Railway |
| [deploy/k8s/vn](deploy/k8s/vn/README.md) | Đưa sổ `vn` lên Kubernetes |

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
