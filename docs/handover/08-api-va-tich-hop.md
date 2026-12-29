# 08. API và tích hợp

| Trường        | Giá trị                                                              |
| ------------- | -------------------------------------------------------------------- |
| Mã            | HO-EX-API                                                            |
| Phiên bản     | 1.0                                                                  |
| Ngày          | 28/12/2026                                                           |
| Hợp đồng      | `packages/shared/openapi.json`, `ops.openapi.json`, `websocket.json` |
| Swagger local | http://localhost:8888/api/docs                                       |

Hợp đồng sinh từ Rust. `just types` ghi lại `packages/shared`. Sửa tay file JSON sẽ bị lần sinh sau ghi đè.

Mục “hợp đồng hiện tại” trong [docs/core/10-api.md](../core/10-api.md) còn mô tả API không xác thực. Đó là ảnh cũ. Bản đang chạy dùng phiên, passkey và khóa API. Client mới viết theo OpenAPI đã sinh và theo tài liệu này.

## 1. Quy ước

- Base URL local: `http://localhost:8888`.
- Tiền, giá, khối lượng trên dây là **chuỗi** số nguyên đơn vị nhỏ nhất.
- Thời gian nến: Unix giây ở `from` và `to`.
- Lỗi: `ErrorResponse` với mã ổn định.
- Request riêng tư: `Authorization: Bearer <session>` hoặc chữ ký khóa API.
- Route `/ops` và metric không nằm trong OpenAPI công khai.

## 2. Xác thực khách

| Bước                       | Đường                                |
| -------------------------- | ------------------------------------ |
| Tùy chọn đăng ký passkey   | `POST /api/passkey/register/options` |
| Đăng ký                    | `POST /api/passkey/register`         |
| Tùy chọn đăng nhập         | `POST /api/passkey/login/options`    |
| Đăng nhập                  | `POST /api/passkey/login`            |
| Mở phiên kiểu cũ / bổ sung | `POST /api/session`                  |
| Đóng phiên                 | `DELETE /api/session`                |

Passkey origin local: `http://localhost:3000`, RP ID `localhost`.

Khóa API: `POST /api/keys`, `GET /api/keys`, `POST /api/keys/{id}/revoke` hoặc `DELETE /api/keys/{id}`, `POST /api/keys/{id}/withdraw` để mở quyền rút. Secret chỉ trả một lần. Rút qua API tắt mặc định.

## 3. REST khách đang có

| Phương thức | Đường                                                           | Việc                                             |
| ----------- | --------------------------------------------------------------- | ------------------------------------------------ |
| GET         | `/api/health`                                                   | Sống                                             |
| POST        | `/api/info`                                                     | Token và thị trường                              |
| POST        | `/api/user`                                                     | Lệnh, số dư, giao dịch, sao kê của chủ phiên     |
| POST        | `/api/trade`                                                    | Đặt, hủy một, hủy hết                            |
| POST        | `/api/candles`                                                  | OHLCV                                            |
| POST        | `/api/preview`                                                  | Phí và thuế ước tính                             |
| GET         | `/api/fees`                                                     | Biểu phí đã công bố                              |
| GET         | `/api/venue`                                                    | Thông tin sổ                                     |
| POST        | `/api/kyc/documents`                                            | Tải giấy tờ                                      |
| POST        | `/api/kyc/applications`                                         | Nộp đơn                                          |
| GET         | `/api/kyc/application`                                          | Đọc đơn hiện tại                                 |
| POST        | `/api/kyc/export-consent`, `/api/kyc/export`, `/api/kyc/import` | Đồng ý, xuất, nhập gói định danh                 |
| POST        | `/api/deposits/address`                                         | Địa chỉ nạp                                      |
| GET         | `/api/deposits`                                                 | Lịch sử nạp                                      |
| POST        | `/api/withdrawals/preview`                                      | Xem trước rút                                    |
| POST        | `/api/withdrawals`                                              | Tạo yêu cầu rút                                  |
| GET         | `/api/withdrawals`                                              | Lịch sử rút                                      |
| POST        | `/api/withdrawals/{id}/cancel`                                  | Hủy rút                                          |
| GET         | `/api/fiat/reference`                                           | Mã tham chiếu VND                                |
| GET/POST    | `/api/fiat/bank-accounts`                                       | Liên kết ngân hàng                               |
| GET         | `/api/transfers/policy`                                         | Chính sách nạp rút                               |
| GET/PUT     | `/api/risk-limits`                                              | Hạn mức khách                                    |
| GET         | `/api/stats`                                                    | Thống kê tài khoản                               |
|             | `/api/bots…`                                                    | Bot lưới/DCA, arm, pause, resume, stop, backtest |
| GET         | `/api/disclosures`, `/api/procedures`                           | Công bố công khai                                |
| GET/POST    | `/api/complaints`                                               | Khiếu nại                                        |

Chỉ bản `test-tools`:

| Phương thức | Đường        | Việc           |
| ----------- | ------------ | -------------- |
| POST        | `/api/drip`  | Cấp số thử     |
| POST        | `/api/admin` | Việc admin thử |

Bản `vn` không đăng ký hai đường này.

## 4. Đặt lệnh

`POST /api/trade` nhận một trong ba biến thể, phân biệt bằng `type`:

- `place_order`: `command_id`, `market_id`, `side`, `order_type`, `price`, `size`
- `cancel_order`: `command_id`, `order_id`
- `cancel_all_orders`: `command_id`, `market_id` tùy chọn

`order_type`: `limit` hoặc `market`. Giá và khối lượng là chuỗi.

Gửi lại cùng `command_id` không tạo lệnh thứ hai. Xung đột nội dung trả `CommandConflict`.

Hết 2 giây chưa có kết cục đã lưu trên đường edge: `OUTCOME_UNKNOWN`. Gửi lại cùng `command_id`. Đây không phải thất bại chắc chắn.

Hàng đầy: `ACCOUNT_QUEUE` (một tài khoản), `QUEUE_FULL` hoặc `SHED` (thị trường). Hủy vẫn được nhận khi thị trường đang shed lệnh mới.

## 5. WebSocket

Đường: `ws://localhost:8888/ws`.

Khách gửi: `auth` (token phiên), `auth_api` (khóa API), `subscribe`, `unsubscribe`, `ping`.

Máy chủ gửi: `authed`, `subscribed`, `unsubscribed`, `trade`, `orderbook`, `candle`, `user_fill`, `user_order`, `user_balance`, `transfer`, `error`, `pong`.

Kênh riêng cần xác thực. REST lấy ảnh chụp ban đầu. WebSocket giữ UI sống.

Schema: `packages/shared/websocket.json`.

## 6. Cổng vận hành

Base local: `http://127.0.0.1:8002`. Phiên: `POST /ops/session`, thoát `DELETE /ops/session`.

Nhóm đường:

| Nhóm                       | Ví dụ                                                                      |
| -------------------------- | -------------------------------------------------------------------------- |
| Hôm nay / rủi ro           | `/ops/today`, `/ops/risk/today`, `/ops/parameters`                         |
| KYC                        | `/ops/kyc/queue`, `/ops/kyc/view`, `/ops/kyc/decide`                       |
| Rút                        | `/ops/withdrawals`, `/ops/withdrawals/approve`                             |
| Thị trường / tài sản / phí | `/ops/markets`, `/ops/assets`, `/ops/fees/propose`, `/ops/fees/approve`    |
| Đối soát                   | `/ops/reconciliation`, `/ops/sweeps`                                       |
| Giám sát                   | `/ops/surveillance`                                                        |
| Khiếu nại / công bố        | `/ops/complaints`, `/ops/disclosures`, `/ops/procedures`                   |
| Nhân sự                    | `/ops/staff`, `/ops/staff/roles`                                           |
| Báo cáo / xuất             | `/ops/reports/monthly`, `/ops/exports/retention`, `/ops/exports/licensing` |
| Ngắt                       | `/ops/book/halt`, `/ops/book/resume`, `/ops/halts/clear`                   |
| Thí điểm / niêm            | `/ops/pilot`, `/ops/venue/seal`, `/ops/foreign/arm`                        |

Danh sách đủ nằm ở `packages/shared/ops.openapi.json`.

## 7. SDK

| Gói        | Đường                     |
| ---------- | ------------------------- |
| TypeScript | `packages/sdk-typescript` |
| Rust       | `packages/sdk-rust`       |
| Python     | `packages/sdk-python`     |

Sinh lại: `just types`. Frontend khách có trang `/developers` với mẫu ký request.

## 8. Mã lỗi thường gặp

| Mã / lỗi                                                  | Khi nào                                    |
| --------------------------------------------------------- | ------------------------------------------ |
| `UNAUTHENTICATED`                                         | Thiếu hoặc hết phiên                       |
| `FORBIDDEN`                                               | Sai chủ, sai quyền khóa API                |
| `AccountNotApproved`                                      | Tài khoản chưa được đặt lệnh mới           |
| `MarketNotTrading`                                        | Thị trường không ở trạng thái nhận lệnh đó |
| `InvalidTickSize` / `InvalidLotSize` / `SizeBelowMinimum` | Sai thông số cặp                           |
| `InsufficientBalance`                                     | Không đủ available                         |
| `MarketProtection`                                        | Lệnh market ngoài trần lệch                |
| `KycDisabled`                                             | Gọi KYC trên sổ `internal`                 |
| `VenueMismatch`                                           | `venue_id` lệch process                    |
| `ProductOutOfScope`                                       | Gửi đòn bẩy, ký quỹ, stop                  |
| `OutcomeUnknown`                                          | Chưa có kết cục sau hạn chờ                |
| `CommandConflict`                                         | Cùng `command_id`, khác nội dung           |

Danh sách đủ: `apps/backend/src/errors.rs`.

## 9. Tích hợp bên ngoài

| Hệ                 | Trạng thái trong repo                                                    |
| ------------------ | ------------------------------------------------------------------------ |
| Passkey / WebAuthn | Đang dùng. Không Turnkey                                                 |
| Vault              | Bắt buộc lúc process lên                                                 |
| MPC 2-of-3         | Sổ `vn`. Local paused                                                    |
| Chain              | `custodyd` theo chain khai cho từng token. Compose `vn` có chạy           |
| Ngân hàng VND      | `fiatd`, feed `Scripted` trong mã hiện tại                               |
| Hyperliquid        | Chỉ bot sổ `internal`                                                    |
| NATS               | Tùy chọn khi có `NATS_URL`. Không có thì broadcast trong process         |

## 10. Việc người tích hợp không làm

- Gọi `/ops` từ ứng dụng khách.
- Gửi số thực JSON cho giá.
- Tin `user_address` không kèm phiên.
- Dùng faucet trên môi trường giống vận hành.
- Coi ClickHouse là API số dư.
