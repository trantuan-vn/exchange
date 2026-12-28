# 07. Mô hình dữ liệu

| Trường    | Giá trị                                                                                |
| --------- | -------------------------------------------------------------------------------------- |
| Mã        | HO-EX-DATA                                                                             |
| Phiên bản | 1.0                                                                                    |
| Ngày      | 28/12/2026                                                                             |
| Đọc thêm  | [docs/explain/05-du-lieu.md](../explain/05-du-lieu.md), [sổ cái](../core/07-ledger.md) |

PostgreSQL là nguồn sự thật của lệnh, giao dịch, sổ cái và nhật ký. ClickHouse là bản sao nến. File trên đĩa giữ hồ sơ KYC, secret local và mảnh MPC.

Mỗi stack một database. Sổ `internal` và sổ `vn` không dùng chung volume.

## 1. Nguyên tắc

- Tiền và khối lượng: `NUMERIC(39,0)` / `u128`, đơn vị nhỏ nhất.
- `ledger_entries` chỉ chèn. Mỗi dòng một bên nợ hoặc một bên có.
- Trong một `tx_id`, với từng token, tổng nợ bằng tổng có.
- Hình chiếu số dư cập nhật cùng transaction với bút toán.
- Không đọc số dư từ ClickHouse.
- Không sửa migration đã áp dụng. Thêm file mới.

## 2. Nhóm bảng PostgreSQL

Tên dưới đây là nhóm nghiệp vụ. Cột chi tiết nằm trong migration.

| Nhóm           | Bảng / kiểu tiêu biểu                                              | Việc                                         |
| -------------- | ------------------------------------------------------------------ | -------------------------------------------- |
| Sổ             | `venues`                                                           | Một dòng cho sổ của process                  |
| Danh tính      | `accounts`, passkey, sessions, API keys                            | Một khách, một tài khoản trên một sổ         |
| Thị trường     | `tokens`, `markets`                                                | Tick, lot, phí, trạng thái, `investor_scope` |
| Lệnh           | `orders`, `trades`                                                 | Vòng đời lệnh và khớp                        |
| Nhật ký engine | `engine_events`                                                    | `received` → `committed` hoặc `rejected`     |
| Sổ cái         | `ledger_entries`, enum `ledger_account`                            | Bút toán chỉ chèn                            |
| Hình chiếu     | `balance_projections`                                              | Số dư đọc nhanh                              |
| Phí thuế       | biểu phí, tax lots, tax policies                                   | Phí theo thời điểm; thuế theo sổ             |
| KYC            | application, document metadata                                     | File ở `KYC_STORE`                           |
| Nạp rút        | deposits, withdrawals, địa chỉ, beneficiary                        | Hàng lưu ký                                  |
| Fiat           | bank accounts, sao kê, mã tham chiếu                               | Sổ `vn`                                      |
| Nhân sự        | `staff_members`, `staff_role_events`                               | Vai và chữ ký                                |
| Vận hành       | halt, surveillance, complaints, disclosures, incidents             | Cổng ops                                     |
| Nhà cái        | house limits, pilot                                                | Tách vốn tự doanh                            |
| Scale          | `sequencer_fence`, `market_seq`, `ingest_cursor`, schema `archive` | Tách vai, nến, lưu lạnh                      |
| Bảo mật        | security audit chỉ chèn                                            | Vault, KMS, HSM, MPC, duyệt                  |

Migration khởi tạo `20251020040857_init.sql` còn bảng `users` / `balances` lịch sử. Migration giai đoạn A chuyển sang `accounts` và sổ cái. Khi đọc schema, đi từ migration mới nhất, không lấy init làm mô hình hiện tại.

## 3. Tài khoản sổ cái

| Mã                     | Ý nghĩa                               |
| ---------------------- | ------------------------------------- |
| `client_available`     | Khách được đặt lệnh hoặc rút          |
| `client_locked`        | Đang giữ cho lệnh mở hoặc yêu cầu rút |
| `fee`                  | Phí đã thu                            |
| `tax`                  | Thuế đã khấu trừ, chưa nộp            |
| `bank_fee_tax`         | Phí/thuế phía ngân hàng               |
| `opening`              | Đối ứng mở sổ và faucet bản thử       |
| `suspense`             | Nạp đã thấy, chưa đủ điều kiện ghi có |
| `shortfall`            | Lệch                                  |
| `client_custody`       | Tài sản khách trên ví lưu ký          |
| `withdrawal_broadcast` | Rút đã phát, chờ xác nhận             |
| `network_fee`          | Phí mạng                              |
| `operating_float`      | Float vận hành                        |
| `bank_client`          | Tiền khách trên ngân hàng             |
| `bank_house`           | Tiền nhà cái trên ngân hàng           |
| `house`                | Vốn nhà cái                           |
| `house_locked`         | Vốn nhà cái đang khóa                 |
| `house_custody`        | Tài sản nhà cái trên ví lưu ký        |

## 4. Vòng đời một lệnh đã khớp

```text
HTTP qua cửa
  → engine_events.received
    → lập khớp trên bản sao sổ nhớ
      → transaction: orders, trades, ledger_entries, projection, committed
        → sửa sổ nhớ
          → ingest → ClickHouse
```

Phục hồi đọc lệnh còn mở và phát lại lệnh đã `received` nhưng chưa có kết cục. Ảnh sổ nhớ không phải nguồn phục hồi.

## 5. ClickHouse

Nến OHLCV phục vụ `POST /api/candles`. Interval: `1m`, `5m`, `15m`, `1h`, `1d`.

Client từ chối database khác `exchange` trên đường local hiện tại. Process sổ đã niêm còn đòi biến `CLICKHOUSE_DATABASE` dạng `exchange_` cộng mã sổ trước khi lắng nghe. Tên biến này không phải tên database client mở. Chi tiết: [dữ liệu](../explain/05-du-lieu.md).

Mất ClickHouse thì dựng lại nến từ PostgreSQL.

## 6. File ngoài database

| Chỗ                         | Giữ                                 | Ai đọc              |
| --------------------------- | ----------------------------------- | ------------------- |
| `data/<stack>/vault`        | Unseal, mật khẩu DB, env ClickHouse | Entrypoint hạ tầng  |
| `data/<stack>/vault/tokens` | Token workload                      | Backend, signer     |
| `data/<stack>/kyc`          | Byte hồ sơ                          | Backend sổ `vn`     |
| Volume MPC                  | Một mảnh mỗi participant            | Đúng participant đó |
| `deploy/mpc/policy.toml`    | Trần, tạm dừng, whitelist           | Coordinator         |

Không commit `data/`, `.env`, hồ sơ KYC, unseal key.

## 7. Enum nghiệp vụ cần thuộc

**Tài khoản:** `draft`, `in_review`, `approved`, `restricted`, `suspended`, `closed`.

**Lệnh:** `pending`, `filled`, `partially_filled`, `cancelled`. Loại: `limit`, `market`. Phía: `buy`, `sell`.

**Thị trường:** `pending_notice`, `trading`, `post_only`, `halt`, `withdraw_only`, `delisted`.

**Bên:** `vn_individual`, `foreign_individual`, `vn_organization`, `foreign_organization`.

**Vai staff:** `kyc`, `withdrawals`, `market`, `reconciliation`, `compliance`, `engineering`, `legal`, `support`.

## 8. Việc lập trình viên không làm trên dữ liệu

- `UPDATE` số dư tay để “chữa” lệch. Lệch thì ngắt, đối soát, bút toán điều chỉnh theo quy trình.
- Xóa `ledger_entries`.
- Dùng ClickHouse để tính available.
- Trỏ hai `VENUE_ID` vào một database.
- Copy volume `internal` sang `vn`.
