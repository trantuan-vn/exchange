# 10. API REST và WebSocket

Hợp đồng công khai sinh từ Rust. Nguồn đang chạy là `apps/backend/src/api/` và `apps/backend/src/models/api.rs`. Schema đã sinh nằm ở `packages/shared/openapi.json` và `packages/shared/websocket.json`. Bản đang chạy phục vụ OpenAPI tại `/api/openapi.json` và Swagger tại `/api/docs`.

`just types` sinh lại cả hai schema. SDK Rust, TypeScript và Python bám schema đó. Sửa tay file JSON đã sinh sẽ bị lần sinh sau ghi đè.

Có hai hợp đồng trong tài liệu này. **Hợp đồng hiện tại** là code đang chạy. **Hợp đồng đích** là giai đoạn A trở đi. Client mới viết theo hợp đồng đích. Không thêm trường vào hợp đồng hiện tại để “tạm chạy” trên bản vận hành.

## 1. Quy ước chung

- Tiền, giá và khối lượng trên dây là chuỗi thập phân của số nguyên đơn vị nhỏ nhất. Không dùng số thực JSON.
- Thời gian REST của nến dùng Unix giây ở tham số `from` và `to`.
- Lỗi dùng `ErrorResponse` hiện có. Thêm mã thì thêm vào cùng kiểu đó và sinh lại schema.
- Route vận hành và metric không đưa vào OpenAPI công khai.

## 2. Hợp đồng hiện tại

Không xác thực. Trường `signature` trên lệnh giao dịch và faucet chưa được kiểm. `user_address` trong body đang được tin. Đây là lỗ hổng đã ghi trong khung sản phẩm, không phải cách thiết kế của bản vận hành.

| Phương thức | Đường          | Việc                                                     |
| ----------- | -------------- | -------------------------------------------------------- |
| GET         | `/api/health`  | Kiểm tra sống                                            |
| POST        | `/api/info`    | Token và thị trường                                      |
| POST        | `/api/user`    | Lệnh, số dư, giao dịch theo `user_address`               |
| POST        | `/api/trade`   | Đặt, hủy một, hủy hết                                    |
| POST        | `/api/candles` | OHLCV                                                    |
| POST        | `/api/drip`    | Faucet. Cấm trên bản vận hành                            |
| POST        | `/api/admin`   | Tạo token, tạo thị trường, faucet. Cấm trên bản vận hành |

`POST /api/trade` nhận một trong ba biến thể: `place_order`, `cancel_order`, `cancel_all_orders`. Đặt lệnh gửi `market_id`, `side`, `order_type`, `price`, `size`, `user_address`, `signature`. Giá và khối lượng là chuỗi.

`POST /api/user` nhận `orders`, `balances` hoặc `trades`.

`POST /api/candles` nhận `market_id`, `interval` trong `1m`, `5m`, `15m`, `1h`, `1d`, `from`, `to`, và `count_back` tùy chọn.

WebSocket, thông điệp có trường `type`:

| Chiều   | `type`                          | Việc                                                                     |
| ------- | ------------------------------- | ------------------------------------------------------------------------ |
| Khách   | `subscribe`, `unsubscribe`      | Kênh `trades`, `orderbook`, `user_fills`, `user_orders`, `user_balances` |
| Khách   | `ping`                          | Giữ kết nối                                                              |
| Máy chủ | `subscribed`, `unsubscribed`    | Xác nhận                                                                 |
| Máy chủ | `trade`, `orderbook`, `candle`  | Băng công khai                                                           |
| Máy chủ | sự kiện lệnh, khớp riêng, số dư | Kênh đang gắn bằng `user_address`                                        |

Kênh riêng hiện đăng ký bằng địa chỉ. Bất kỳ kết nối nào cũng có thể nghe số dư của địa chỉ đó. Hợp đồng đích đóng lỗ này.

## 3. Hợp đồng đích

### 3.1 Công khai, không xác thực

Giữ `GET /api/health`, `POST /api/info`, `POST /api/candles`, tài liệu OpenAPI.

Băng `trades`, `orderbook`, `candles` vẫn đăng ký không cần xác thực. Thông điệp giao dịch công khai không còn địa chỉ và không còn `account_id` của hai bên.

### 3.2 Phiên

`POST /api/session` với `signing_address`, `nonce`, `issued_at`, `signature`. Trả `token`, `account_id`, `expires_at`. Token chỉ trả một lần.

`DELETE /api/session` thu hồi phiên đang gửi.

Các request còn lại gửi `Authorization: Bearer`. Hết hạn hoặc không có: HTTP 401, `UNAUTHENTICATED`.

Thông điệp ký phiên và thông điệp ký từng lệnh nằm ở spec giai đoạn A, mục danh tính. Có cả Bearer lẫn chữ ký thì cả hai phải ra cùng một tài khoản. Lệch: HTTP 403, `FORBIDDEN`.

### 3.3 Giao dịch và dữ liệu riêng

`POST /api/trade` giữ ba biến thể. Bỏ `user_address` trên đường Bearer. Thêm `command_id`. Đường ký từng lệnh vẫn gửi `signature`, `signing_address`, `nonce`, `issued_at`.

`POST /api/user` chỉ trả lệnh, số dư và giao dịch của chủ phiên. Bỏ `user_address`. Nếu body còn `account_id` thì giá trị đó phải trùng chủ. Khác: HTTP 403 và không trả dữ liệu.

Số dư trả `available` và `locked`. Lệnh trả `account_id`. Giao dịch trên đường riêng của khách trả hai tài khoản vì người gọi là một bên. Băng công khai không trả hai trường này.

Hủy lệnh của người khác hoặc hủy lệnh không tồn tại cùng mã `ORDER_NOT_FOUND`.

| Mã                  | HTTP |
| ------------------- | ---- |
| `UNAUTHENTICATED`   | 401  |
| `BAD_SIGNATURE`     | 401  |
| `FORBIDDEN`         | 403  |
| `COMMAND_CONFLICT`  | 409  |
| `MARKET_PROTECTION` | 400  |
| `ORDER_NOT_FOUND`   | 404  |

`InsufficientBalance` giữ nguyên và chỉ nói về tài khoản đã xác thực.

### 3.4 WebSocket đích

Khách gửi `{ "type": "auth", "token": "<bearer>" }` trước khi đăng ký kênh riêng. Máy chủ trả `authed` cùng `account_id`, hoặc `error` với `UNAUTHENTICATED`.

`user_fills`, `user_orders`, `user_balances` chỉ đăng ký sau `auth`. Server gắn kênh với tài khoản của phiên. Gửi định danh của tài khoản khác: `FORBIDDEN` và không thêm kênh.

### 3.5 Route không có trong schema vận hành

`/api/drip` và `/api/admin` chỉ được gắn khi biên dịch với `test-tools`. OpenAPI của bản mặc định không có hai tag này. SDK công khai không có phương thức faucet. Test gọi faucet bằng HTTP thô tới server đã dịch với cờ đó.

`GET /metrics` lắng nghe ở `METRICS_ADDR`, mặc định `127.0.0.1:9090`. Không nằm trong OpenAPI, không nhãn tài khoản.

## 4. Giai đoạn B

Route hồ sơ, biểu phí, ước tính và sao kê nằm ở [spec giai đoạn B](../spec/02-giai-doan-b.md). Tài liệu này không nhân đôi các route đó. Chúng đi vào OpenAPI công khai khi giai đoạn B được làm, cùng lần `just types`.

## 5. Khóa API, sau khi phiên đã ổn

Ba quyền tách: đọc, giao dịch, rút. Khóa mới không có quyền rút. Bật quyền rút là một bước riêng, có nhật ký. Khóa API không bỏ qua hạn mức rút, trạng thái tài khoản hay trần giá.

Chưa làm trong giai đoạn A. Đừng gắn quyền rút vào token phiên để tạm thay.

## 6. Tương thích

Giai đoạn A được phép đổi trường `user_address` thành `account_id` trong một lần, cùng lúc frontend tối thiểu chuyển sang Bearer và `command_id`. Không giữ song song hai cách chọn chủ trên bản sắp nhận tiền nội bộ.

Frontend tối thiểu khi cắt: `useTradeFormSubmit.ts` và `useCancelOrder.ts` mở phiên bằng chữ ký ví rồi gửi Bearer; WebSocket riêng gửi `auth` trước; số dư đọc `available` và `locked`; nút faucet chỉ hiện khi `NEXT_PUBLIC_TEST_TOOLS=1`.

Bot chỉ trỏ vào server có `test-tools` cho đến khi chúng ký lệnh như khách nội bộ trên sổ được chỉ định.
