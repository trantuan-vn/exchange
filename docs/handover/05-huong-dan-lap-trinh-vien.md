# 05. Hướng dẫn lập trình viên

| Trường    | Giá trị    |
| --------- | ---------- |
| Mã        | HO-EX-DEV  |
| Phiên bản | 1.0        |
| Ngày      | 28/12/2026 |

Đọc tài liệu này trước khi sửa mã. Bản đồ thư mục đầy đủ: [docs/explain/03-ban-do-repo.md](../explain/03-ban-do-repo.md).

## 1. Máy cần có

- Rust 1.90 (`rust-version` trong workspace)
- Bun
- Docker Compose
- Just
- Python 3 và uv (SDK Python)
- Trình duyệt có passkey

Secret local (`PII_KEY`, mật khẩu Vault) nằm ở `.env`, không commit. Mỗi stack tự bootstrap Vault lần đầu.

## 2. Dựng môi trường

Cách đủ nhất để thấy cả khách lẫn nhân sự:

```bash
just compose-internal-up   # sổ thử
# hoặc
just compose-vn-up         # sổ Việt Nam
```

Hai stack dùng chung cổng host. Lệnh trên tự dừng stack kia. Volume của stack kia vẫn còn trên đĩa.

Chạy từng phần trên máy host (database sổ `internal`):

```bash
just install
just db
just backend     # cổng 8888, feature test-tools
just frontend    # sinh type rồi Next.js
just bots
```

`just backend` trên host biên dịch `test-tools` và dùng database `internal`. Không dùng lệnh này để giả lập bản `vn`.

Reset dữ liệu một stack:

```bash
just db-reset-internal
just db-reset-vn
```

## 3. Cổng local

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

Frontend không proxy API. Trình duyệt khách tải UI từ `:3000` rồi gọi `localhost:8888`.

## 4. Cây mã cần nhớ

```text
apps/backend/src/
  api/rest, api/ws     HTTP khách và WebSocket
  engine/              khớp lệnh, một luồng trên vai all
  ledger/, db/         sổ cái, PostgreSQL, ClickHouse
  auth, passkey        phiên, khóa API
  kyc/                 hồ sơ; tắt trên internal
  custody/, fiat/      nạp rút, MPC, VND
  ops/                 nhân sự, giám sát, thí điểm
  process.rs           chọn vai
apps/frontend/         web khách
apps/frontend_admin/   web nhân sự
apps/bots/             bot nhà cái
packages/shared/       openapi.json, ops.openapi.json, websocket.json
packages/sdk-*         client sinh từ schema
```

## 5. Luật sửa mã

1. Không cộng trừ số dư ngoài sổ cái.
2. Engine không gọi KYC, ngân hàng, chain.
3. Tiền là số nguyên. Không đưa `f64` vào giá, khối lượng, phí, thuế.
4. Không tin `source` hay `venue_id` do client gửi nếu cửa đã quy định server gán hoặc phải trùng process.
5. Không đăng ký `/api/drip` và `/api/admin` ngoài `test-tools`.
6. Không gắn router `/ops` vào cổng khách.
7. Không log PII, secret, token phiên.
8. Sổ `vn` không bật mirror Hyperliquid.
9. Sửa REST hoặc WebSocket thì chạy `just types`. Quên bước này thì SDK lệch dù Rust vẫn biên dịch.
10. Migration mới thêm file SQL, không sửa migration đã chạy trên máy người khác.

## 6. Thêm REST endpoint khách

1. Handler trong `apps/backend/src/api/rest/`.
2. Route trong `create_customer` tại `apps/backend/src/api/rest/mod.rs`.
3. Khai path và schema vào `ApiDoc` (cả nhánh có và không có `test-tools` nếu endpoint thuộc bản vận hành).
4. `just types`.
5. Dùng type đã sinh ở frontend hoặc SDK. Không viết tay JSON schema.
6. Test trong `apps/backend/tests/`.

## 7. Thêm route vận hành

1. Handler ops, kiểm vai staff.
2. Route trên router ops, cổng `OPS_ADDR`.
3. Cập nhật OpenAPI ops.
4. Màn hình trong `apps/frontend_admin` chỉ khi route đã có. Không vẽ form giả.
5. Việc hai người: ghi đủ hai actor, từ chối khi trùng một người.

## 8. Thêm thông điệp WebSocket

1. Kiểu trong `apps/backend/src/models/` với schema.
2. Handler `apps/backend/src/api/ws/`.
3. `just types`.
4. Kênh riêng phải gắn phiên. Không đăng ký số dư theo địa chỉ không xác thực.

## 9. Database

- Migration: `apps/backend/src/db/pg/migrations/`.
- ClickHouse: `apps/backend/src/db/ch/schema.sql`.
- Sau khi đổi query SQLx: `just db-prepare`.
- Pool ghi tạo role `edge`, `sequencer`, `report`, `replica_reader`.

Đọc [mô hình dữ liệu](07-mo-hinh-du-lieu.md) trước khi thêm bảng số dư. Bảng số dư khách là hình chiếu, không phải nguồn sự thật.

## 10. Lệnh chất lượng

```bash
just types
just test        # cargo test --workspace
just fmt
just lint
just --list
```

Test backend cần database. Dựng `just db` hoặc stack Compose trước khi chạy integration test.

Bản không `test-tools` phải không có faucet. Process `vn` kèm `test-tools` phải thoát lúc khởi động.

## 11. Giao diện

- Khách: `apps/frontend`. App router. i18n trong `src/lib/i18n.ts`.
- Nhân sự: `apps/frontend_admin`. Gọi `opsJson` tới `NEXT_PUBLIC_OPS_BASE_URL`.
- Một việc một trang. Toast chỉ cho việc vừa xong hoặc lỗi vừa xảy ra.
- Faucet chỉ khi `NEXT_PUBLIC_TEST_TOOLS=1`.

Khi đổi UI, kiểm trên trình duyệt: đăng nhập, đặt lệnh, trang vừa sửa, và cổng còn lại nếu dùng chung trạng thái.

## 12. Việc nên đọc trong tuần đầu

1. [Hai sổ](../explain/04-hai-so.md)
2. [Luồng chính](../explain/02-luong-chinh.md)
3. [Sổ cái](../core/07-ledger.md) — đọc quy tắc; đối chiếu mã nếu mục hiện trạng còn cũ
4. [Matching engine](../core/06-matching-engine.md)
5. [Bảo mật](09-bao-mat.md)
6. [Khoảng trống](14-khoang-trong-rui-ro.md)

## 13. Những chỗ dễ làm hỏng

| Chỗ                                                     | Hậu quả                                         |
| ------------------------------------------------------- | ----------------------------------------------- |
| Sửa `balances` hoặc projection ngoài transaction sổ cái | Lệch tiền                                       |
| Đọc số dư từ ClickHouse                                 | Sai nguồn                                       |
| Bật `test-tools` trên image `vn`                        | Process từ chối chạy, hoặc tệ hơn nếu cửa bị gỡ |
| Gọi Hyperliquid từ bot trên `vn`                        | Vi phạm cửa `MIRROR_FORBIDDEN`                  |
| Đưa `OPS_ADDR` ra `0.0.0.0` trên sổ `vn` lab            | Lộ cổng nhân sự                                 |
| Commit `.env` hoặc `data/`                              | Lộ secret và hồ sơ KYC                          |
| Sửa tay `packages/shared/*.json`                        | Lần `just types` sau ghi đè                     |
