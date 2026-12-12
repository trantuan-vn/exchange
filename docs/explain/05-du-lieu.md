# Dữ liệu

PostgreSQL là nguồn sự thật của lệnh, giao dịch, sổ cái và nhật ký. ClickHouse là bản sao nến. File trên đĩa giữ hồ sơ KYC, secret local và mảnh MPC. Không khối nào trong ba khối đó thay được khối kia.

## 1. PostgreSQL

Một database `exchange` cho mỗi stack. Volume Docker tách theo project `exchange-internal` và `exchange-vn`. Migration nằm ở `apps/backend/src/db/pg/migrations/`, từ schema khởi tạo, rồi sổ cái giai đoạn A, thuế và KYC giai đoạn B, lưu ký giai đoạn C, vận hành giai đoạn D, nhà cái giai đoạn E, niêm phong giai đoạn F.

Bảng số dư khách đọc nhanh là hình chiếu. Cập nhật hình chiếu nằm trong cùng transaction với bút toán. Không có đường cộng trừ số dư ngoài sổ cái.

Các tài khoản sổ cái đang có trong enum `ledger_account`:

| Nhóm | Giá trị |
| --- | --- |
| Khách | `client_available`, `client_locked` |
| Phí và thuế | `fee`, `tax`, `bank_fee_tax` |
| Mở sổ | `opening` |
| Đang chuyển và lệch | `suspense`, `shortfall` |
| Lưu ký | `client_custody`, `withdrawal_broadcast`, `network_fee`, `operating_float` |
| Ngân hàng | `bank_client`, `bank_house` |
| Nhà cái | `house`, `house_locked`, `house_custody` |

`ledger_entries` chỉ chèn. Mỗi dòng một bên nợ hoặc một bên có, kèm `business_code`, `command_id` và `tx_id`.

Nhật ký lệnh là `engine_events`: `received` rồi `committed` hoặc `rejected`. Phục hồi đọc lệnh còn mở và phát lại lệnh đã `received` nhưng chưa có kết cục. Ảnh sổ nhớ không phải nguồn phục hồi.

## 2. Một lệnh đã khớp nằm ở đâu

```mermaid
sequenceDiagram
  participant API as REST
  participant Eng as Engine
  participant PG as PostgreSQL
  participant Mem as Sổ nhớ
  participant CH as ClickHouse

  API->>Eng: Place sau khi cửa HTTP cho qua
  Eng->>PG: Commit dòng received
  Eng->>Eng: Lập khớp trên bản sao sổ nhớ
  Eng->>PG: Một transaction: lệnh, trade, bút toán, committed
  Eng->>Mem: Sửa sổ nhớ sau commit
  Eng-->>API: JSON và EngineEvent
  Eng->>CH: Chèn trade ở task nền
```

ClickHouse lỗi thì log cảnh báo. Giao dịch trên PostgreSQL không bị hoàn tác. Mất ClickHouse thì dựng lại nến từ PostgreSQL. Không đọc số dư từ ClickHouse.

## 3. ClickHouse

Mỗi stack một volume. Secret Vault local ghi trường `database` là `exchange`. Client từ chối mọi giá trị khác.

Process sổ đã niêm phong còn đòi biến `CLICKHOUSE_DATABASE` bằng `exchange_` cộng mã sổ, ví dụ `exchange_vn`, trước khi lắng nghe. Đó là cửa cư trú trong `boot::reject_residency`. Tên biến này không phải tên database mà client mở.

Nến OHLCV phục vụ `POST /api/candles`. Host debug qua `localhost:8123` và `localhost:9000`. Frontend chỉ hỏi backend.

## 4. File ngoài database

| Chỗ | Giữ | Ai đọc |
| --- | --- | --- |
| `data/<stack>/vault` | Unseal, mật khẩu Postgres, env ClickHouse | Entrypoint Vault, Postgres, ClickHouse |
| `data/<stack>/vault/tokens` | Token workload, không có unseal | Backend và signer, chỉ đọc |
| `data/<stack>/kyc` | Byte hồ sơ. Postgres không chứa file này | Backend sổ `vn` |
| Volume `mpc_share_*` | Một mảnh mỗi participant, gắn read-only lúc chạy | Đúng participant đó |
| Volume `mpc_public`, `mpc_client`, `mpc_peer` | Điểm công khai và token nói chuyện trong cụm | Coordinator và signer, tùy volume |
| `deploy/mpc/policy.toml`, `deploy/mpc/whitelist` | Trần và danh sách local | Coordinator |

Backend và signer không mount thư mục unseal. Coordinator không mount mảnh khóa.

## 5. Bí mật lúc process chạy

`.env` là hạt giống cho Vault local, không phải cấu hình dài hạn của backend. `main` gọi `secrets::scrub_process_env` sau khi đọc file đó. Workload lấy URL database và khóa PII qua token trong `VAULT_TOKEN_DIR`, policy riêng từng role. Signer không lấy path PII.

Vault local trong Compose là file storage, một unseal key, TLS tắt. Đó là giả lập trên máy dev. Máy host chỉ vào `127.0.0.1:8200`.
