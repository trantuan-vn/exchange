# Bản đồ repo

Một cây mã phục vụ nhiều sổ. Mỗi tiến trình backend gắn một `VENUE_ID` và một database. Sổ này không đọc số dư của sổ kia.

## 1. Cây thư mục

| Đường | Việc |
| --- | --- |
| `apps/backend` | Axum, matching engine, sổ cái, KYC, lưu ký, cổng VND, cổng vận hành, các binary |
| `apps/frontend` | Next.js cho khách: giao dịch, ví, lệnh, bot của khách, công bố |
| `apps/frontend_admin` | Next.js cho nhân sự, chỉ gọi `/ops/*` trên loopback |
| `apps/bots` | Bot tạo thanh khoản của sổ nhà cái. Gọi REST như một khách, không vào bộ nhớ sổ lệnh |
| `packages/shared` | `openapi.json`, `ops.openapi.json`, `websocket.json` |
| `packages/sdk-rust`, `sdk-typescript`, `sdk-python` | Client sinh từ schema. `just types` ghi lại |
| `packages/test-utils` | Database và engine cho test Rust |
| `docs/spec` | Spec giai đoạn và lệnh lập trình. Nguồn khi đang làm một giai đoạn |
| `docs/core` | 12 tài liệu đọc theo vai trò |
| `docs/ops` | Quy trình vận hành viết bằng chữ, không phải router `/ops` |
| `docs/explain` | Bộ này |
| `deploy/local` | Env của hai stack Docker |
| `deploy/vault`, `deploy/mpc` | Vault local và policy MPC local |
| `deploy/railway`, `deploy/k8s` | Bản triển khai sổ `vn` ngoài máy dev |
| `justfile` | Lệnh dev, Compose, migrate, sinh type |

`README.md` ở gốc mô tả bản sàn gốc (USDC, faucet, bot Hyperliquid). Các cửa sổ `vn` nằm ở Compose và config `apps/backend/config.vn.toml`, không nằm ở README gốc.

## 2. Backend trong một process

`apps/backend/src/lib.rs` gom các khối sau. Giai đoạn hiện tại chưa tách engine, API và sổ cái ra process riêng.

| Module | Việc |
| --- | --- |
| `api/rest`, `api/ws` | REST khách cổng `8888`, WebSocket `/ws`, router ops cổng `8002` |
| `engine` | Một luồng khớp. Hàng `mpsc`, sổ nhớ, cửa lệnh, phục hồi từ nhật ký |
| `ledger`, `db/ledger` | Công thức tiền số nguyên và ghi `ledger_entries` |
| `db` | PostgreSQL và ClickHouse |
| `auth`, `passkey`, `db/sessions` | Phiên, passkey, khóa API |
| `kyc` | Hồ sơ định danh. Tắt trên sổ `internal` |
| `custody` | Nạp, rút, đối soát chain, cụm MPC, signer |
| `fiat` | Sao kê VND và khớp mã tham chiếu. `fiatd` chỉ chạy sổ `vn` |
| `ops` | Phiên nhân sự, duyệt, giám sát, thí điểm, niêm phong sổ |
| `secrets`, `kms`, `hsm` | Đọc Vault, envelope, HSM. Local dùng transit và HSM giả |
| `venue`, `boot` | Một process một sổ. Sổ đã niêm phong từ chối database thừa và sai vùng |
| `strategy` | Bot lưới và DCA của khách, chạy trong backend |
| `metrics` | Metric nội bộ, không gắn router công khai |

Matching engine không gọi KYC, ngân hàng hay chain. Cửa đó nằm trước khi lệnh vào hàng, hoặc ở process khác.

## 3. Bề mặt khách

Trình duyệt tải UI từ cổng `3000`, rồi tự gọi `localhost:8888`. Frontend không proxy API.

| Đường UI | Việc |
| --- | --- |
| `/`, `/markets`, `/trade/…` | Sổ lệnh, đặt lệnh, biểu đồ |
| `/wallet` | Số dư, nạp, rút, tài khoản ngân hàng |
| `/orders` | Lệnh của khách |
| `/bots` | Bot lưới và DCA của chính khách |
| `/account` | Phiên, passkey, khóa API |
| `/fees`, `/disclosures`, `/procedures`, `/learn` | Công bố |
| `/support` | Khiếu nại |
| `/developers` | Tài liệu API |

REST khách được khai trong `create_customer`: phiên, passkey, KYC, trade, nến, phí, xem trước lệnh, nạp rút, khóa API, hạn mức, bot khách, công bố và khiếu nại. `POST /api/drip` và `POST /api/admin` chỉ được đăng ký khi binary biên dịch `test-tools`.

## 4. Bề mặt nhân sự

UI cổng `3001` chỉ phục vụ nhân sự trên máy này. Mọi lệnh đi `http://127.0.0.1:8002/ops/…`. Phiên staff nằm trong `sessionStorage`, tách phiên khách.

Các màn: hôm nay, KYC, thị trường, rút, đối soát, giám sát, khiếu nại, công bố, nhân sự, báo cáo, kỹ thuật, thí điểm. Màn sổ nước ngoài chỉ hiện khi `venue_id` phiên không phải `vn` và không phải `internal`.

## 5. SDK và schema

`just types` chạy binary `generate_openapi` và `generate_websocket_schema`, rồi ghi `packages/shared`. SDK TypeScript, Rust và Python đọc các file đó. Sửa handler mà quên sinh lại type thì client và server lệch schema dù Rust vẫn biên dịch.
