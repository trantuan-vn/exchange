# 02. SRS — Đặc tả yêu cầu phần mềm

| Trường    | Giá trị                                                                                           |
| --------- | ------------------------------------------------------------------------------------------------- |
| Mã        | HO-EX-SRS                                                                                         |
| Phiên bản | 1.0                                                                                               |
| Ngày      | 28/12/2026                                                                                        |
| Liên quan | [URD](01-urd.md), [SRS/PRD cốt lõi](../core/03-srs-prd.md), [kiến trúc](06-kien-truc-he-thong.md) |

SRS mô tả yêu cầu phần mềm **as-built**. Mã `PRD-*` và `NFR-*` giữ ổn định với [docs/core/03-srs-prd.md](../core/03-srs-prd.md). Cột trạng thái phản ánh mã tại ngày lập, không phản ánh mục “hiện trạng” cũ trong tài liệu cốt lõi.

Khi một yêu cầu đổi, sửa tại chỗ, không tái sử dụng mã.

## 1. Phạm vi hệ thống

Hệ thống gồm:

- `apps/backend`: Axum, matching engine, sổ cái, KYC, lưu ký, cổng VND, cổng vận hành.
- `apps/frontend`: Next.js cho khách.
- `apps/frontend_admin`: Next.js cho nhân sự, chỉ gọi `/ops`.
- `apps/bots`: bot thanh khoản nhà cái.
- `packages/shared` và `packages/sdk-*`: hợp đồng và client.
- PostgreSQL, ClickHouse, Vault; trên sổ `vn` thêm signer và cụm MPC.

Một binary `backend` nhận vai ở đối số đầu. Không đối số thì vai `all`.

## 2. Tác nhân phần mềm

| Tác nhân            | Xác thực                  | Mặt                                |
| ------------------- | ------------------------- | ---------------------------------- |
| Trình duyệt khách   | Passkey → phiên Bearer    | `:3000` → `:8888`                  |
| Khóa API            | Chữ ký request            | `:8888`                            |
| Trình duyệt nhân sự | Chữ ký địa chỉ staff      | `:3001` → loopback `:8002`         |
| Bot nhà cái         | Tài khoản nội bộ, REST    | Trong mạng Docker                  |
| Bot khách           | Phiên hoặc khóa của khách | Cùng cửa `/api/trade`              |
| Signer              | Token Vault role signer   | Không publish cổng host            |
| `custodyd`, `fiatd` | Process riêng             | Compose `vn` chỉ chạy `custodyd`    |

## 3. Yêu cầu chức năng

### 3.1 Danh tính và phiên

| Mã      | Yêu cầu                                                                          | Trạng thái | Neo mã                              |
| ------- | -------------------------------------------------------------------------------- | ---------- | ----------------------------------- |
| SRS-A01 | Đăng ký và đăng nhập passkey WebAuthn                                            | Đã có      | `api/rest/passkey.rs`, `passkey.rs` |
| SRS-A02 | Phiên Bearer; `DELETE /api/session` thu hồi                                      | Đã có      | `api/rest/session.rs`, `auth.rs`    |
| SRS-A03 | Khóa API: tạo, liệt kê, thu hồi; quyền tách                                      | Đã có      | `api/rest/apikeys.rs`               |
| SRS-A04 | Lệnh giao dịch nhận Bearer, chữ ký từng lệnh, hoặc cả hai khi cùng một tài khoản | Đã có      | `auth.rs`                           |
| SRS-A05 | Trường `source` do server gán                                                    | Đã có      | `engine`, `trade.rs`                |
| SRS-A06 | `venue_id` trong body, nếu có, phải trùng process                                | Đã có      | cửa HTTP                            |
| PRD-U1  | Một tài khoản trên một sổ, theo dõi trạng thái hồ sơ                             | Đã có      | `accounts`, KYC                     |
| PRD-U2  | Chỉ tài khoản đủ điều kiện đặt lệnh mới                                          | Đã có      | cửa engine                          |
| PRD-U7  | Khóa API; rút qua API tắt mặc định                                               | Đã có      | `apikeys`                           |

Trạng thái tài khoản: `draft`, `in_review`, `approved`, `restricted`, `suspended`, `closed`.

### 3.2 Thị trường và lệnh

| Mã      | Yêu cầu                                                                                              | Trạng thái | Neo mã                                                                 |
| ------- | ---------------------------------------------------------------------------------------------------- | ---------- | ---------------------------------------------------------------------- |
| PRD-M1  | Sổ lệnh trung tâm, giá–thời gian, khớp liên tục, khớp một phần                                       | Đã có      | `engine/`                                                              |
| PRD-M2  | Lệnh `limit` và `market`                                                                             | Đã có      | `OrderType`                                                            |
| PRD-M3  | Hủy một lệnh và hủy hết lệnh chính chủ                                                               | Đã có      | `POST /api/trade`                                                      |
| PRD-M4  | Cấm tự khớp cùng tài khoản                                                                           | Đã có      | ràng buộc trades + engine                                              |
| PRD-M5  | Tick, lot, min size, phí maker/taker theo bps                                                        | Đã có      | `markets`                                                              |
| PRD-M6  | Lệnh market có giá bảo vệ và trần lệch                                                               | Đã có      | `MarketProtection`                                                     |
| PRD-M7  | `ioc`, `fok`, `post_only` như loại lệnh                                                              | Còn mở     | `OrderType` chỉ có Limit, Market. `post_only` là trạng thái thị trường |
| PRD-M8  | Sổ `vn` chỉ tạo cặp báo giá VND                                                                      | Đã có      | `QuoteNotVnd`, `config.vn.toml`                                        |
| PRD-M9  | `investor_scope`: `any_verified` hoặc `foreign_only`                                                 | Đã có      | `domain.rs`                                                            |
| PRD-M10 | Trạng thái thị trường: `pending_notice`, `trading`, `post_only`, `halt`, `withdraw_only`, `delisted` | Đã có      | `MarketStatus`                                                         |
| PRD-M13 | Phí lấy từ biểu giá có hiệu lực; lệnh lưu mã biểu lúc khớp                                           | Đã có      | `fees`, preview                                                        |
| PRD-M14 | Lệnh dừng và algo                                                                                    | Còn mở     | HTTP từ chối `stop_price`                                              |
| SRS-M01 | HTTP từ chối đòn bẩy, ký quỹ, `reduce_only`, `stop_price`                                            | Đã có      | `trade.rs`                                                             |
| SRS-M02 | Ưu tiên hủy trên cùng tài khoản                                                                      | Đã có      | hàng engine                                                            |
| SRS-M03 | `command_id` để gửi lại cùng lệnh không tạo lệnh thứ hai                                             | Đã có      | `CommandConflict`                                                      |

Công thức giữ nguyên:

```text
quote_amount = price_atoms * size_atoms / 10^base_decimals
phí = amount * bps / 10000    # làm tròn về không
```

### 3.3 Số dư, sổ cái, thuế

| Mã      | Yêu cầu                                                 | Trạng thái         | Neo mã                        |
| ------- | ------------------------------------------------------- | ------------------ | ----------------------------- |
| PRD-L1  | Mọi thay đổi số dư là bút toán kép                      | Đã có              | `ledger_entries`, trigger cân |
| PRD-L2  | Số nguyên đơn vị nhỏ nhất; cấm số thực                  | Đã có              | `u128`, `NUMERIC(39,0)`       |
| PRD-L3  | VND `decimals = 0`                                      | Đã có              | `config.vn.toml`              |
| PRD-L4  | Khấu trừ trên lệnh bán cá nhân và tổ chức nước ngoài    | Đã có trên sổ `vn` | `db/tax.rs`                   |
| PRD-L5  | Tổ chức Việt Nam ghi lô giá vốn, không khấu trừ 0,1%    | Đã có trên sổ `vn` | tax lots                      |
| SRS-L01 | Hình chiếu số dư cập nhật cùng transaction với bút toán | Đã có              | `balance_projections`         |
| SRS-L02 | ClickHouse không phải nguồn số dư                       | Đã có              | ingest chỉ ghi nến            |
| PRD-U3  | Khách xem available / locked                            | Đã có              | `POST /api/user`              |
| PRD-U4  | Xem trước phí và thuế                                   | Đã có              | `POST /api/preview`           |

Tài khoản sổ cái đang có: `client_available`, `client_locked`, `fee`, `tax`, `bank_fee_tax`, `opening`, `suspense`, `shortfall`, `client_custody`, `withdrawal_broadcast`, `network_fee`, `operating_float`, `bank_client`, `bank_house`, `house`, `house_locked`, `house_custody`.

### 3.4 Định danh

| Mã      | Yêu cầu                                                     | Trạng thái | Neo mã                     |
| ------- | ----------------------------------------------------------- | ---------- | -------------------------- |
| SRS-K01 | Sổ `internal` tắt KYC; route trả `KycDisabled`              | Đã có      | `kyc`                      |
| SRS-K02 | Sổ `vn` nhận giấy tờ vào `KYC_STORE`; Postgres giữ metadata | Đã có      | `kyc/documents.rs`         |
| SRS-K03 | Khách nộp đơn; nhân sự duyệt hoặc từ chối                   | Đã có      | `/api/kyc/*`, `/ops/kyc/*` |
| SRS-K04 | Nhân sự không tự duyệt tài khoản của chính mình             | Đã có      | `SelfApproval`             |
| SRS-K05 | PII mã hóa; hai khóa PII khác nhau trên sổ `vn`             | Đã có      | Vault, `kyc/crypto.rs`     |

Loại bên: `vn_individual`, `foreign_individual`, `vn_organization`, `foreign_organization`.

### 3.5 Nạp rút và lưu ký

| Mã      | Yêu cầu                                                         | Trạng thái               | Neo mã                                                  |
| ------- | --------------------------------------------------------------- | ------------------------ | ------------------------------------------------------- |
| PRD-U5  | Nạp rút, xem trạng thái từng yêu cầu                            | Đã có trên API và UI     | `transfers.rs`, `/wallet`                               |
| PRD-W1  | Nạp on-chain vào sổ tạm đến khi đủ xác nhận                     | Một phần                 | Adapter `bitcoin`, `evm`; `custodyd` chạy ở Compose `vn` |
| PRD-W2  | Rút khóa số dư, sàng lọc, ký, phát, đủ xác nhận rồi đóng        | Một phần                 | API + ops + signer; phát sóng thuộc `custodyd`          |
| PRD-W3  | Tỷ lệ nóng/ấm/lạnh là tham số                                   | Đã có chính sách tài sản | `/ops/assets/policies`                                  |
| PRD-W4  | Lệch đối soát quá ngưỡng thì ngắt rút tài sản đó                | Đã có cơ chế             | `custody/recon.rs`, ops                                 |
| SRS-W01 | API không ký. Signer không phát sóng. `custodyd` không giữ mảnh | Đã có                    | tách process                                            |
| SRS-W02 | Rút ấm cần hai nhân sự khác nhau                                | Đã có                    | `/ops/withdrawals/approve`                              |
| SRS-W03 | Policy MPC local `paused = true`                                | Đã có, cố ý              | `deploy/mpc/policy.toml`                                |
| PRD-L6  | Nạp VND chỉ ghi có khi khớp tên, số tài khoản, mã tham chiếu    | Một phần                 | `fiatd` đọc feed `Scripted`; Compose không chạy `fiatd` |
| PRD-L7  | Nhà đầu tư nước ngoài nạp rút qua tài khoản chuyên dùng         | Đã có cửa phần mềm       | fiat + KYC                                              |

### 3.6 Cổng vận hành

| Mã      | Yêu cầu                                                                                                    | Trạng thái | Neo mã                          |
| ------- | ---------------------------------------------------------------------------------------------------------- | ---------- | ------------------------------- |
| PRD-R5  | Cổng tách, đăng nhập nhân sự, phân quyền theo việc                                                         | Đã có      | `frontend_admin`, `/ops`        |
| SRS-S01 | Tám vai: `kyc`, `withdrawals`, `market`, `reconciliation`, `compliance`, `engineering`, `legal`, `support` | Đã có      | enum `staff_role`               |
| SRS-S02 | Phiên staff trong `sessionStorage`, tách phiên khách                                                       | Đã có      | admin UI                        |
| SRS-S03 | Sổ `vn` bắt `OPS_ADDR` loopback trên Compose/lab                                                           | Đã có      | boot + ops-proxy                |
| PRD-R1  | Ngắt một tài sản, một chiều rút, hoặc cả sổ                                                                | Đã có      | `/ops/book/halt`, market status |
| PRD-R3  | Hai người duyệt với việc đã cấu hình                                                                       | Đã có      | phí, rút ấm, pilot, seal        |
| PRD-R4  | Giám sát mẫu và mở hồ sơ                                                                                   | Đã có      | `/ops/surveillance`             |
| PRD-R6  | Bản không `test-tools` không đăng ký `/api/drip` và `/api/admin`                                           | Đã có      | `cfg(feature = "test-tools")`   |
| SRS-S04 | Process `vn` biên dịch kèm `test-tools` thì thoát lúc khởi động                                            | Đã có      | `ops::reject_vn_test_tools`     |

### 3.7 Công bố, khiếu nại, báo cáo

| Mã      | Yêu cầu                                     | Trạng thái                                 |
| ------- | ------------------------------------------- | ------------------------------------------ |
| PRD-U6  | Khiếu nại và mã theo dõi                    | Đã có                                      |
| SRS-P01 | Công bố, quy trình công khai trên web khách | Đã có                                      |
| SRS-P02 | Báo cáo tháng, xuất lưu giữ, gói cấp phép   | Đã có binary và `/ops`                     |
| PRD-R7  | Sự cố ảnh hưởng giao dịch có bản công bố    | Đã có đường phần mềm; nội dung do pháp chế |

### 3.8 Bot

| Mã      | Yêu cầu                                              | Trạng thái |
| ------- | ---------------------------------------------------- | ---------- |
| SRS-B01 | Bot nhà cái gọi REST như khách, không vào sổ nhớ     | Đã có      |
| SRS-B02 | Sổ `vn` thoát `MIRROR_FORBIDDEN` nếu mirror đang bật | Đã có      |
| SRS-B03 | Bot lưới và DCA của khách qua `/api/bots`            | Đã có      |
| SRS-B04 | Bot khách đặt lệnh cùng cửa với lệnh tay             | Đã có      |

## 4. Yêu cầu giao diện

| Mã      | Yêu cầu                                                       | Trạng thái       |
| ------- | ------------------------------------------------------------- | ---------------- |
| SRS-U01 | Kênh khách không gọi `/ops`                                   | Đã có            |
| SRS-U02 | Admin không gọi `/api/trade`, `/api/drip`, `/api/admin`       | Đã có            |
| SRS-U03 | Hai app không gửi Bearer của nhau                             | Đã có            |
| SRS-U04 | Faucet chỉ khi `NEXT_PUBLIC_TEST_TOOLS=1`                     | Đã có            |
| SRS-U05 | Số định danh và ảnh giấy tờ không vào URL, toast, tiêu đề tab | Đã có quy tắc UI |
| SRS-U06 | Frontend khách không proxy API; trình duyệt gọi thẳng backend | Đã có            |

Trang khách: `/`, `/markets`, `/trade/…`, `/wallet`, `/orders`, `/bots`, `/account`, `/parameters`, `/stats`, `/fees`, `/disclosures`, `/procedures`, `/learn`, `/support`, `/developers`.

Trang nhân sự: `/`, `/kyc`, `/markets`, `/assets`, `/fees`, `/house`, `/withdrawals`, `/reconciliation`, `/surveillance`, `/complaints`, `/publications`, `/staff`, `/reports`, `/risk`, `/statistics`, `/engineering`, `/pilot`, `/foreign`, `/accounts/[id]`.

## 5. Yêu cầu phi chức năng

| Mã     | Hạng mục                      | Mức as-built                                                                                           |
| ------ | ----------------------------- | ------------------------------------------------------------------------------------------------------ |
| NFR-1  | Đúng số dư                    | Bút toán cân theo token. Đối soát có đường phần mềm. Lệch thì ngắt rút                                 |
| NFR-2  | Độ bền lệnh                   | `engine_events`: `received` rồi `committed` hoặc `rejected`. Phục hồi từ nhật ký                       |
| NFR-3  | Độ trễ khớp                   | Có bench. Chưa cam kết với khách                                                                       |
| NFR-4  | Một luồng khớp trên vai `all` | Compose chạy một luồng. Scale tách sequencer khi overlay prod                                          |
| NFR-5  | Cấp độ 4                      | Phần mềm có vùng và nhật ký. Hồ sơ thẩm định còn trống — xem [khoảng trống](14-khoang-trong-rui-ro.md) |
| NFR-6  | Lưu trú                       | Cửa `boot::reject_residency` trên sổ đã niêm. Hạ tầng thật do triển khai                               |
| NFR-7  | Lưu giữ 10 năm                | Có xuất retention. Hạ tầng lưu do vận hành                                                             |
| NFR-8  | Riêng tư                      | PII mã hóa, KYC_STORE tách file, truy cập theo vai                                                     |
| NFR-9  | Tiếp tục kinh doanh           | Runbook có. Diễn tập mất ví nóng còn là việc vận hành                                                  |
| NFR-10 | Quan sát                      | Metric loopback `:9090`. Compose không publish cổng đó                                                 |
| NFR-11 | Bí mật                        | `.env` không commit. Workload đọc Vault. `secrets::scrub` sau khi nạp                                  |
| NFR-12 | Tách sổ                       | `VENUE_ID` + database riêng + không API chuyển số dư                                                   |
| NFR-13 | Ưu tiên hủy                   | Có trên hàng engine                                                                                    |

## 6. Giao diện ngoài

| Hệ            | Hợp đồng                                            |
| ------------- | --------------------------------------------------- |
| REST khách    | `packages/shared/openapi.json`, Swagger `/api/docs` |
| REST vận hành | `packages/shared/ops.openapi.json`                  |
| WebSocket     | `packages/shared/websocket.json`, đường `/ws`       |
| PostgreSQL    | migration `apps/backend/src/db/pg/migrations/`      |
| ClickHouse    | `apps/backend/src/db/ch/schema.sql`                 |
| Vault         | token trong `VAULT_TOKEN_DIR`                       |
| MPC           | coordinator `:8090` trong mạng nội bộ               |

Chi tiết ở [API](08-api-va-tich-hop.md).

## 7. Ràng buộc thiết kế bắt buộc khi sửa mã

1. Sổ cái là sự thật về số dư.
2. Engine không gọi KYC, ngân hàng hay chain.
3. Cấm số thực cho tiền, khối lượng, phí, thuế.
4. Một process, một sổ, một database.
5. Không thêm faucet vào bản không `test-tools`.
6. Không nhét cổng `/ops` vào router khách.
7. Sửa handler thì chạy `just types`.
8. Yêu cầu đụng đòn bẩy trên sổ Việt Nam bị từ chối.

## 8. Ngoài SRS bản này

- Ứng dụng iOS/Android.
- Nối thanh khoản với sàn khác trên sổ `vn`.
- Loại lệnh `ioc` / `fok` / stop.
- Mẫu tờ khai thuế chi tiết.
- Cam kết SLA độ trễ.
