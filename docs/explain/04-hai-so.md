# Hai sổ

Cùng mã nguồn. Khác `VENUE_ID`, khác database, khác khóa, khác thư mục dữ liệu. Không có lệnh nội bộ chuyển số dư từ sổ này sang sổ kia.

```mermaid
flowchart TB
  Src["apps/backend + apps/frontend + apps/bots"]
  Src --> Internal["Sổ internal<br/>VENUE_ID=internal"]
  Src --> Vn["Sổ vn<br/>VENUE_ID=vn"]
  Internal --> PgI["Postgres + ClickHouse + Vault<br/>data/internal"]
  Vn --> PgV["Postgres + ClickHouse + Vault<br/>data/vn"]
```

Local chỉ có hai stack. Mã còn có cửa niêm phong và `foreign_arm` cho một sổ đã cấp phép không phải `vn`. Compose không dựng stack thứ ba đó.

## 1. Khác nhau khi chạy local

|                               | `internal`                 | `vn`                                                                        |
| ----------------------------- | -------------------------- | --------------------------------------------------------------------------- |
| Lệnh                          | `just compose-internal-up` | `just compose-vn-up`                                                        |
| Project Docker                | `exchange-internal`        | `exchange-vn`                                                               |
| Dữ liệu                       | `data/internal`            | `data/vn`                                                                   |
| Biên dịch backend             | `--features test-tools`    | không feature thử                                                           |
| Config thị trường             | `apps/backend/config.toml` | `apps/backend/config.vn.toml`                                               |
| Cặp trong config              | nhiều cặp `*/USDC`         | `BTC/VND`, `ETH/VND`                                                        |
| Trạng thái thị trường lúc tạo | `trading`                  | `pending_notice`                                                            |
| Faucet `POST /api/drip`       | có                         | không có route                                                              |
| KYC                           | tắt, `KycDisabled`         | bật, hồ sơ ở `KYC_STORE`                                                    |
| Passkey                       | bật                        | bật, origin `http://localhost:3000`                                         |
| Bot `apps/bots`               | chạy bot USDC              | thoát `MIRROR_FORBIDDEN`, không gọi API                                     |
| Profile `mpc`                 | không bật                  | bật: signer và cụm 2-of-3                                                   |
| Cửa trước khi lắng nghe       | bỏ qua                     | một dòng `venues` đã niêm phong, đúng vùng, không có `DATABASE_URL` thứ hai |

`just compose` không tham số thì đi vào sổ `vn`. `just backend` trên máy host biên dịch `test-tools` và dùng database stack `internal`.

Process `vn` mà bị biên dịch kèm `test-tools` thì thoát lúc khởi động. Đó là cửa `ops::reject_vn_test_tools`.

## 2. Cửa lệnh

Cả hai sổ dùng cùng engine. Cửa đổi theo sổ và theo trạng thái đã ghi.

1. HTTP từ chối trường đòn bẩy, ký quỹ, `reduce_only`, `stop_price`.
2. `venue_id` trong body, nếu có, phải trùng process. Sai thì `VenueMismatch`.
3. Trường `source` do server gán. Khách gửi trường này thì bị từ chối, trừ tài khoản `house`.
4. Trước khi ghi nhật ký `received`, engine kiểm tài khoản, thị trường, IP, tick, lot, hạn mức. Sổ `vn` bắt buộc có IP.
5. Thị trường không ở `trading` thì lệnh mới bị `MarketNotTrading`. Sổ `vn` tạo thị trường ở `pending_notice`, nên lệnh mới đứng lại cho đến khi nhân sự đổi trạng thái.
6. Đặt lệnh mới cần tài khoản `approved`. `restricted` có cờ đóng thì chỉ được bán. `in_review` và `closed` không đặt mới.
7. Lệnh nhà cái còn cần `pilot_open` và hạn mức house. Thiếu thì `PilotClosed` trước khi có dòng `received`.

Sổ `internal` không có phân loại nhà đầu tư. Sổ `vn` có `investor_scope` trên thị trường: `any_verified` hoặc `foreign_only`.

## 3. Tiền và thuế

Mọi số tiền và khối lượng là số nguyên theo đơn vị nhỏ nhất. VND có `decimals = 0`.

Sổ `internal` không có bên chịu thuế (`TaxTreatment::None`). Sổ `vn` khấu trừ trên lệnh bán của cá nhân và tổ chức nước ngoài, và ghi giá vốn cho tổ chức Việt Nam. Phiếu xem trước là `POST /api/preview`. Phí trên lệnh lấy từ biểu phí đã công bố, không lấy hằng số trong config làm nguồn lúc khớp.

## 4. Việc cố ý không trộn

- Bot tạo thanh khoản không có socket riêng vào sổ nhớ và không đọc hàng chờ rút.
- Frontend khách không gọi `/ops` và không gọi coordinator.
- Cổng nhân sự không dùng phiên khách.
- Signer trong Compose gắn `VENUE_ID=vn` và chỉ được lệnh `just compose-vn-up` khởi động, vì service đó nằm trong profile `mpc`.
- Policy MPC trong repo (`deploy/mpc/policy.toml`) đang `paused = true`, trần một atom, whitelist đi kèm file đó. Cụm trả lời health và từ chối ký cho đến khi file policy đổi.
