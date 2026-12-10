# Spec: Bot giao dịch của khách

**Trạng thái:** Để lập trình
**Ngày:** 10/12/2026
**Lệnh:** `Làm bot 1` … `Làm bot 5`. Một tin nhắn một lệnh. Lệnh trước chưa xong thì không làm lệnh sau.

Spec này không nằm trong hàng `Làm giai đoạn N` của [08 lệnh lập trình](08-lenh-lap-trinh.md). Bot tạo thanh khoản của sổ nhà cái vẫn thuộc [spec giai đoạn E](05-giai-doan-e.md) và tiến trình `apps/bots`. Spec này không sửa tiến trình đó.

Đọc cùng [API](../core/10-api.md), [matching engine](../core/06-matching-engine.md), [quản trị rủi ro](../core/09-quan-tri-rui-ro.md) và [khung sản phẩm](00-khung-san-pham.md). Khi spec này khác tài liệu cốt lõi ở đúng việc bot của khách, làm theo spec này cho đến khi lát cắt tương ứng đóng.

**Không phải tư vấn pháp lý.** Bot trong spec này chỉ đặt lệnh của chính tài khoản đã xác nhận cấu hình. Copy trading và câu chữ tư vấn nằm ngoài các lệnh lập trình.

## 1. Xong khi

Năm lát cắt đóng lần lượt. Mỗi lát có bộ kiểm thử đặt tên ở mục 12. Bộ test giai đoạn A–E và bảo mật đã đóng vẫn xanh.

| Lệnh        | Đóng khi                                                  |
| ----------- | --------------------------------------------------------- |
| `Làm bot 1` | `KEY-1` … `KEY-5` xanh                                    |
| `Làm bot 2` | `RISK-1` … `RISK-4` xanh                                  |
| `Làm bot 3` | `BOT-1` … `BOT-4` xanh                                    |
| `Làm bot 4` | `BT-1` … `BT-3` xanh                                      |
| `Làm bot 5` | Màn `/bots` làm được các việc ở mục 10 trên sổ `internal` |

## 2. Ngoài spec này

| Việc                                                              | Chỗ nhận                                                                         |
| ----------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| Bot nhà cái, phản chiếu sổ ngoài, `source = house_bot`            | Spec E, `apps/bots`                                                              |
| API dạng Binance (`/api/v3/order`, listen key, tên trường ccxt)   | Adapter sau, tiến trình riêng. Không thêm route song song trong `apps/backend`   |
| Chạy Freqtrade hoặc Hummingbot trên máy chủ sàn                   | Không có tiến trình, không có image                                              |
| Giữ khóa API của sàn khác                                         | Không có cột                                                                     |
| Quyền rút trên khóa API                                           | Không có cột. Route nạp rút từ chối khóa API                                     |
| Đòn bẩy, vay, đóng vị thế, thanh lý                               | Sổ Việt Nam là giao ngay. Không thêm mã sổ                                       |
| Lệnh `ioc`, `fok`, `post_only`, lệnh dừng, trailing stop          | Engine chưa có. Trailing stop cần tín hiệu giá ngoài vòng khớp, làm sau spec này |
| Rebalance nhiều tài sản                                           | Sau grid và DCA. Chưa có biến thể trong enum                                     |
| Copy trading, trợ lý LLM, tối ưu tham số, trường lợi suất kỳ vọng | Không có bảng, không có route, không có trường JSON                              |
| Bán hoặc cho tải lịch sử sổ lệnh                                  | Backtest chỉ đọc nến ClickHouse đã có                                            |

## 3. Quyết định đã chốt

1. **Hai nguồn bot, một cổng lệnh.** Khách bên ngoài dùng khóa API trên hợp đồng hiện có: `POST /api/trade`, `POST /api/user`, `POST /api/candles`, WebSocket đã có. Bot tích hợp sẵn chạy trong tiến trình backend, module `apps/backend/src/strategy/`, và đẩy `TradeCommand` vào cùng hàng của engine. Máy chủ gán `source`. Body không có trường `source`; có thì `INVALID_PARAMETER`.
2. **`command_id` là khóa chống trùng.** Không thêm `clientOrderId`. Gửi lại cùng mã, cùng nội dung: trả kết quả đã lưu. Cùng mã, nội dung khác: `COMMAND_CONFLICT`.
3. **Hạn mức là gate trong `engine/gates.rs`, trước khi ghi hàng `received`.** Từ chối thì không khóa số dư và không có dòng nhật ký lệnh. Bot, khóa API và giao diện không có câu `UPDATE` lên bảng trần của sổ.
4. **Trần sàn siết được, không nới được.** Khách lưu hạn mức riêng nhỏ hơn hoặc bằng trần trong `venue_risk_caps`. Null trên hàng khách nghĩa là dùng trần sổ.
5. **Lỗ trong ngày chỉ tính lỗ đã thực hiện của lệnh `user_bot`.** Không định giá vị thế để ngắt. Chạm ngưỡng thì chuyển bot đang chạy sang `halted` và hủy lệnh mở có `source = user_bot` của tài khoản đó. Không gửi lệnh market để bán số dư còn lại.
6. **Grid chỉ bán số cơ sở mà chính bot đó đã mua, sau phí.** Số dư cơ sở có từ trước của khách không bị đưa lên sổ bán.
7. **DCA đặt lệnh limit.** Scheduler không gửi `OrderType::Market`.
8. **Backtest viết bằng Rust, số nguyên `u128`.** Phí dùng `amount * bps / 10000`, làm tròn về không, cùng công thức engine. Không gọi thư viện Python và không dùng `f64` cho giá, khối lượng, phí.
9. **Sổ để bot bên ngoài thử là `internal` với binary `test-tools`.** Không dựng một deployment testnet thứ hai trong spec này. Sổ `vn` không bật `user_bots_enabled` bằng biến môi trường.
10. **Khóa API dùng `PiiKeys::seal` / `open`.** Bản rõ chỉ có trong phản hồi tạo khóa. Log, `Debug` và audit không chứa bản rõ.

Câu hỏi mở của bản nháp đóng như sau. Sổ Việt Nam không có ký quỹ ([quản trị rủi ro](../core/09-quan-tri-rui-ro.md)). Engine là `apps/backend/src/engine`. Ưu đãi phí cho nhà tạo thanh khoản bên ngoài không thuộc spec này. Phản chiếu Hummingbot hay Hyperliquid lên sổ `vn` bị cấm bởi `MIRROR-1` của spec E. Dữ liệu backtest là nến đã lưu, không phải bản sao sổ lệnh.

## 4. Điều kiện bắt đầu `Làm bot 1`

Các việc sau đã có trong cây hiện tại. Lệnh bot không được làm lại chúng.

- Phiên Bearer và `command_id` trên `POST /api/trade`.
- `OrderSource` với `ui`, `api`, `house_bot`, và check `engine_events.source`.
- `PiiKeys::seal` trong `apps/backend/src/kyc/crypto.rs`.
- Nến OHLCV số nguyên trên ClickHouse, `apps/backend/src/db/candles.rs`.
- Gate tài khoản, thị trường, trần market trong `apps/backend/src/engine/gates.rs`.

`Làm bot 1` từ chối tạo khóa trên sổ `vn` khi `PiiKeys` không có KMS (`kms` là `None`). Test của lát 1 chạy trên sổ `internal` và được phép dùng seal cục bộ.

## 5. Mã lỗi thêm

Thêm vào `ExchangeError` và sinh lại schema bằng `just types`.

| Mã                 | HTTP | Khi                                                                           |
| ------------------ | ---- | ----------------------------------------------------------------------------- |
| `API_KEY_SCOPE`    | 403  | Khóa thiếu quyền, hoặc khóa đụng route nạp rút                                |
| `API_KEY_IP`       | 403  | IP nguồn không nằm trong danh sách của khóa                                   |
| `API_KEY_REVOKED`  | 401  | Khóa đã thu hồi hoặc không tồn tại                                            |
| `TIMESTAMP`        | 400  | Lệch giờ lớn hơn `recvWindow`                                                 |
| `RATE_LIMIT`       | 429  | Vượt ngưỡng khóa hoặc tài khoản. Header `Retry-After` là số giây, tối thiểu 1 |
| `RISK_CAP_MISSING` | 503  | Sổ chưa có hàng `venue_risk_caps`                                             |
| `RISK_LIMIT`       | 400  | Vượt trần lệnh, số lệnh mở, hoặc tốc độ                                       |
| `PRICE_BAND`       | 400  | Giá limit lệch quá `price_band_bps` so với giá tham chiếu                     |
| `DAILY_LOSS`       | 400  | Lỗ đã thực hiện trong ngày đã chạm trần                                       |
| `RISK_ACK`         | 400  | Bật bot khi chưa xác nhận đúng số vốn khóa                                    |
| `BOT_HALTED`       | 409  | Bot đang `halted` hoặc cờ sổ đang tắt                                         |
| `BOT_NOT_FOUND`    | 404  | Không có bot, hoặc bot của tài khoản khác                                     |
| `CANDLES_GAP`      | 400  | Backtest thiếu nến ở giữa khoảng                                              |

`API_KEY_REVOKED` dùng chung cho khóa không tồn tại, để không tiết lộ mã khóa.

## 6. Bot 1 — Khóa API

### 6.1 Bảng

Migration `apps/backend/src/db/pg/migrations/20261210180000_user_bots.sql` tạo các bảng của cả spec. Bot 1 chỉ ghi và chỉ đọc nhóm khóa.

`api_keys`

| Cột                 | Kiểu        | Ràng buộc                                                |
| ------------------- | ----------- | -------------------------------------------------------- |
| `id`                | UUID        | Khóa chính                                               |
| `account_id`        | UUID        | Tài khoản chủ, cùng `venue_id` với tiến trình            |
| `venue_id`          | TEXT        |                                                          |
| `label`             | TEXT        | 1–64 ký tự, do khách đặt                                 |
| `key_id`            | TEXT        | Duy nhất, dạng `exk_` + 16 hex                           |
| `secret_ciphertext` | BYTEA       | `PiiKeys::seal` của 32 byte ngẫu nhiên                   |
| `can_read`          | BOOLEAN     |                                                          |
| `can_trade`         | BOOLEAN     | `CHECK (can_read OR can_trade)`                          |
| `ip_allowlist`      | CIDR[]      | `CHECK (NOT can_trade OR cardinality(ip_allowlist) > 0)` |
| `created_at`        | TIMESTAMPTZ |                                                          |
| `revoked_at`        | TIMESTAMPTZ | Null khi còn hiệu lực                                    |
| `last_used_at`      | TIMESTAMPTZ |                                                          |

`api_key_events` chỉ chèn: `key_id`, `account_id`, `ip`, `route`, `result`, `at`. `result` là mã lỗi hoặc `ok`. Không có cột body, không có chữ ký, không có bí mật.

Role `exchange_app` được `SELECT`/`INSERT`/`UPDATE revoked_at, last_used_at` trên `api_keys` và `INSERT` trên `api_key_events`. Không có `UPDATE` cho `secret_ciphertext`.

### 6.2 Route

Mở bằng Bearer phiên. Khóa API không được gọi các route này.

| Phương thức | Đường                   | Việc                                                        |
| ----------- | ----------------------- | ----------------------------------------------------------- |
| POST        | `/api/keys`             | Tạo. Body: `label`, `can_read`, `can_trade`, `ip_allowlist` |
| GET         | `/api/keys`             | Liệt kê khóa của chủ phiên. Không trả ciphertext            |
| POST        | `/api/keys/{id}/revoke` | Đặt `revoked_at`. Lần gọi sau vẫn `ok` nếu đã thu hồi       |

`POST /api/keys` trả `key_id` và `secret` (hex của 32 byte) đúng một lần. Hàng đã lưu không còn bản rõ.

### 6.3 Chữ ký

Header trên `POST /api/trade`, `POST /api/user`, `POST /api/candles`, `POST /api/info`:

- `X-API-KEY`: `key_id`
- `X-API-TIMESTAMP`: Unix milli
- `X-API-RECV-WINDOW`: milli, mặc định 5000, tối đa 60000
- `X-API-SIGN`: hex HMAC-SHA256

Xâu được ký, mỗi trường một dòng:

```text
exchange.api.v1
{key_id}
{timestamp}
{recv_window}
{METHOD}
{path_and_query}
{sha256_hex(body)}
```

`METHOD` là chữ hoa. Body rỗng thì hash của bộ byte rỗng. Khóa HMAC là 32 byte gốc, không phải chuỗi hex.

Lệch `|now - timestamp| > recv_window`: `TIMESTAMP`. MAC sai hoặc khóa không tồn tại: `API_KEY_REVOKED`. Có cả Bearer lẫn header khóa thì hai đường phải ra cùng `account_id`, lệch thì `FORBIDDEN`.

Quyền: `can_read` cho `POST /api/user`, `POST /api/candles`, `POST /api/info`. `can_trade` cho `POST /api/trade`. Thiếu quyền: `API_KEY_SCOPE`. Máy chủ gán `source = api`.

Mọi route dưới `/api/transfers` và `/api/withdrawals`, nếu xác thực bằng khóa API, trả `API_KEY_SCOPE` trước khi đọc số dư hay tạo yêu cầu rút.

IP nguồn lấy cùng hàm `auth::resolve_client_ip` đang dùng cho phiên. Khóa `can_trade` có danh sách IP; IP không khớp thì `API_KEY_IP` và không tới engine. Khóa chỉ đọc với `ip_allowlist` rỗng chấp nhận mọi IP. Danh sách không rỗng thì kiểm như khóa giao dịch.

WebSocket: thông điệp `{ "type": "auth_api", "key_id", "timestamp", "signature" }` đứng trước kênh riêng. Xâu ký:

```text
exchange.ws.v1
{key_id}
{timestamp}
```

`recv_window` của khung này là 5000. Cần `can_read`. Thành công thì cùng hiệu lực với `auth` bằng Bearer: kênh riêng gắn `account_id` của khóa.

### 6.4 Tốc độ khóa

Đếm trong bộ nhớ theo `key_id`, cửa sổ 10 giây. Trần mặc định nằm ở `venue_risk_caps.api_read_per_10s` và `api_trade_per_10s`. Hết lượt: `RATE_LIMIT` và `Retry-After`. Bộ đếm này chưa phải gate engine; gate tài khoản làm ở bot 2.

### 6.5 Thứ tự làm

1. Migration nhóm `api_keys`, `api_key_events`.
2. Tạo, liệt kê, thu hồi trong `apps/backend/src/api/rest/apikeys.rs`. Gắn route và OpenAPI trong `api/rest/mod.rs`.
3. Xác thực header trong `auth.rs`. `trade.rs` và `user.rs` nhận `account_id` từ khóa khi không có Bearer.
4. Chặn route chuyển tiền. Gán `OrderSource::Api`.
5. `auth_api` trong `api/ws/client.rs`.
6. Test `KEY-*`. `just types`.

## 7. Bot 2 — Trần lệnh

### 7.1 Bảng

`venue_risk_caps`, một hàng mỗi sổ.

| Cột                     | Seed `internal` và seed ban đầu của `vn`                                                              |
| ----------------------- | ----------------------------------------------------------------------------------------------------- |
| `max_order_quote`       | `100_000_000` đơn vị báo giá (VND: 100 triệu; sổ thử: cùng con số, đúng `decimals` của token báo giá) |
| `max_open_orders`       | 50                                                                                                    |
| `max_orders_per_minute` | 30                                                                                                    |
| `max_daily_loss_quote`  | `10_000_000`                                                                                          |
| `price_band_bps`        | 500                                                                                                   |
| `api_read_per_10s`      | 200                                                                                                   |
| `api_trade_per_10s`     | 100                                                                                                   |
| `user_bots_enabled`     | `false`                                                                                               |

`max_order_quote` và `max_daily_loss_quote` là `NUMERIC(39,0)`.

`account_risk_limits`: khóa chính `account_id`. Cùng các cột trần, tất cả nullable. `updated_at`.

`user_bot_pnl`:

| Cột                | Việc                                                                             |
| ------------------ | -------------------------------------------------------------------------------- |
| `id`               | UUID                                                                             |
| `account_id`       |                                                                                  |
| `bot_id`           | UUID, nullable cho đến bot 3; bot 2 ghi null                                     |
| `trade_id`         | Duy nhất                                                                         |
| `side`             | `buy` hoặc `sell`                                                                |
| `base_amount`      | Số cơ sở khách thực nhận hoặc thực giao, sau phí cơ sở                           |
| `quote_amount`     | `pay` của lát, `NUMERIC(39,0)`                                                   |
| `fee_quote`        | Phí quy về token báo giá. Phí cơ sở để 0 ở cột này và đã trừ trong `base_amount` |
| `tax_quote`        | Thuế của lát nếu khách là bên bán                                                |
| `closed_quote_pnl` | 0 với lát mua. Với lát bán: phần lãi đã thực hiện của lát đó sau FIFO            |
| `at`               | Thời điểm khớp                                                                   |

FIFO của lỗ trong ngày chỉ ghép các hàng `user_bot_pnl` của cùng tài khoản, theo `at` rồi `id`. Lát bán lấy giá vốn từ các lát mua còn mở. `closed_quote_pnl = quote_nhận_ròng - giá_vốn`. Giá vốn của một đơn vị cơ sở là `quote_amount / base_amount` tính bằng số nguyên: phần giá vốn của lượng `q` là `floor(q * quote_amount / base_amount)`.

Lỗ trong ngày = tổng `-closed_quote_pnl` của các hàng có `closed_quote_pnl < 0` và `at` từ 00:00 `Asia/Ho_Chi_Minh` của ngày hiện tại. Ngày sổ không phải UTC.

### 7.2 Gate

Trong `gate_place`, sau gate thị trường và trước `received`:

1. Không có hàng `venue_risk_caps` của sổ: `RISK_CAP_MISSING`.
2. Hạn mức hiệu lực = min(trần sổ, giá trị khách) với từng cột khách khác null. Với cột khách null, dùng trần sổ.
3. `quote_amount(price, size, base_decimals)` của lệnh limit lớn hơn hạn mức: `RISK_LIMIT`. Lệnh market: notional kiểm tại giá xấu nhất còn nằm trong `max_slippage_bps` của thị trường. Không tính được vì sổ đối diện trống thì để gate `MARKET_PROTECTION` hiện có từ chối.
4. Số lệnh `pending` + `partially_filled` của tài khoản đã bằng `max_open_orders`: `RISK_LIMIT`.
5. Số lệnh đã `received` của tài khoản trong 60 giây đã bằng `max_orders_per_minute`: `RISK_LIMIT`.
6. Giá tham chiếu = giá khớp cuối của thị trường; chưa có thì giá đóng nến `1m` cuối. Chưa có cả hai: bỏ qua bước này. Lệnh limit có giá ngoài biên thì `PRICE_BAND`. Biên, số nguyên, cùng kiểu làm tròn với trần market:

```text
low  = ceil(ref * (10000 - price_band_bps) / 10000)
high = floor(ref * (10000 + price_band_bps) / 10000)
```

Sau đó kéo `low` lên tick và `high` xuống tick. Tràn số: từ chối lệnh.

7. Lỗ trong ngày đã đạt `max_daily_loss_quote` và lệnh có `source = user_bot`: `DAILY_LOSS`. Lệnh `ui` và `api` vẫn đặt được. Việc hủy lệnh bot đang mở nằm ở bot 3; bot 2 chỉ từ chối lệnh `user_bot` mới.

Gate này áp cho `ui`, `api`, `user_bot`, `house_bot`. Trần riêng của nhà cái ở spec E vẫn chạy. Lệnh nhà cái phải qua cả hai. Gate bot 2 không đọc hàng rút, không đọc hồ sơ KYC.

### 7.3 Route khách

Bearer phiên. Khóa API không ghi được hạn mức.

| Phương thức | Đường              | Việc                                                             |
| ----------- | ------------------ | ---------------------------------------------------------------- |
| GET         | `/api/risk-limits` | Trần hiệu lực và trần sổ, để giao diện hiện mức đang siết        |
| PUT         | `/api/risk-limits` | Ghi hàng khách. Giá trị lớn hơn trần sổ: `RISK_LIMIT`, không ghi |

Nới hạn mức có hiệu lực với lệnh sau, không sửa lệnh đã mở.

Ops: cột `user_bots_enabled` trên `venue_controls`, mặc định false, do migration bot 2 thêm. Hàm `set_user_bots_enabled(actor_a, actor_b, enabled, reason)` trong `apps/backend/src/ops/`. `actor_a` và `actor_b` là hai nhân sự khác nhau, cùng kiểu `halt_clear`. Ghi `audit_log` action `user_bots_enabled`. Chưa có route khách nào đặt cờ này.

### 7.4 Thứ tự làm

1. Thêm bảng trần, bảng hạn mức khách, `user_bot_pnl`, cột `user_bots_enabled`, seed trần.
2. Hàm FIFO và lỗ trong ngày, có test thuần không cần sổ lệnh.
3. Gate trong `gates.rs` với các mã ở mục 5.
4. `GET`/`PUT /api/risk-limits`.
5. `set_user_bots_enabled`.
6. Test `RISK-*`.

## 8. Bot 3 — Grid và DCA

### 8.1 Trạng thái

Enum `user_bot_status`: `draft`, `running`, `paused`, `halted`, `stopped`.

`draft` sang `running` khi bật thành công. `running` sang `paused` theo khách. `paused` sang `running` khi khách chạy tiếp. `running` hoặc `paused` sang `stopped` theo khách, và sang `halted` khi lỗ ngày hoặc khi `user_bots_enabled` chuyển false. `halted` chỉ sang `stopped`. `stopped` không đổi nữa.

### 8.2 Bảng

`user_bots`

| Cột                                   | Việc                                        |
| ------------------------------------- | ------------------------------------------- |
| `id`                                  | UUID                                        |
| `account_id`, `venue_id`, `market_id` | Chủ và một thị trường                       |
| `kind`                                | `grid` hoặc `dca`                           |
| `status`                              | Enum trên                                   |
| `config`                              | JSONB đã kiểm bởi struct Rust trước khi ghi |
| `max_quote_locked`                    | `NUMERIC(39,0)`, tính lúc bật               |
| `risk_ack_at`                         | Null khi còn `draft`                        |
| `generation`                          | INT, tăng mỗi lần pause hoặc resume         |
| `base_bought`, `base_sold`            | `NUMERIC(39,0)`, chỉ grid                   |
| `quote_spent`                         | `NUMERIC(39,0)`, chỉ DCA                    |
| `halt_reason`                         | `daily_loss` hoặc `venue` hoặc null         |
| `created_at`, `updated_at`            |                                             |

`user_bot_levels` cho grid: `bot_id`, `level_index`, `price`, `cycle`, `buy_status`, `sell_status`, `buy_command_id`, `sell_command_id`, `buy_order_id`, `sell_order_id`. Khóa chính `(bot_id, level_index)`. Trạng thái mỗi phía: `idle`, `open`, `filled`.

`user_bot_slices` cho DCA: `bot_id`, `slice_index`, `due_at`, `command_id`, `order_id`, `status` (`scheduled`, `open`, `filled`, `expired`). Khóa chính `(bot_id, slice_index)`.

`user_bot_events` chỉ chèn: `bot_id`, `at`, `kind`, `detail` JSON. `kind` thuộc `armed`, `paused`, `resumed`, `stopped`, `halted`, `placed`, `cancelled`, `filled`.

Namespace UUID v5 cố định:

```text
USER_BOT_COMMAND_NS = 6f1c2a40-9b3e-4d17-8a55-0c7e4b2d91aa
```

`command_id = UUIDv5(USER_BOT_COMMAND_NS, "{bot_id}:{intent}")`.

Intent grid: `grid:{level}:{cycle}:{side}:g{generation}`. Intent hủy: `cancel:{order_id}`. Intent DCA: `dca:{slice_index}`. Cùng intent thì cùng nội dung lệnh. Đổi kích thước là cycle hoặc slice mới, không sửa lệnh cũ tại chỗ.

### 8.3 Cấu hình grid

Struct `GridConfig`, mọi số là chuỗi nguyên trên dây và `u128` trong Rust.

| Trường                       | Ràng buộc                         |
| ---------------------------- | --------------------------------- |
| `lower_price`, `upper_price` | `lower < upper`, cả hai khớp tick |
| `levels`                     | 2 đến 100                         |
| `quote_budget`               | Khớp lot sau khi chia             |
| `spacing`                    | `arithmetic` hoặc `geometric`     |

`arithmetic`: `(upper - lower)` chia hết cho `(levels - 1) * tick`. Giá mức `i` là `lower + i * step`. Không làm tròn.

`geometric`: `price_i = round_to_tick(lower * r^i)` với `r` tính trong số hữu tỉ đủ chính xác để sau khi về tick không có hai mức trùng. Trùng thì `INVALID_PARAMETER` lúc lưu cấu hình. Phép này chỉ để ra giá mức; lệnh và khóa vẫn là số nguyên.

Ngân sách mỗi lệnh mua:

```text
quote_each = quote_budget / số_mức_mua
size_i = floor(quote_each * 10^base_decimals / price_i)
```

Số mức mua là số mức có `price < giá tham chiếu`. Giá tham chiếu là giá khớp cuối, cùng nguồn với `PRICE_BAND`. Một `size_i` dưới `min_size` hoặc lệch lot: từ chối cả cấu hình.

`max_quote_locked = quote_each * số_mức_mua`. Đó là số đưa ra cho khách xác nhận.

Khi bật:

- Tạo các mức. Mức dưới giá tham chiếu nhận lệnh mua limit, `buy_status = open`.
- Mức còn lại để `idle`. Không đặt bán.
- Mỗi lần một lệnh mua của bot chuyển `filled`, cộng `base_bought` bằng số cơ sở thực nhận sau phí mua. Nếu còn mức `level_index + 1`, đặt bán tại giá mức đó với kích thước bằng lần cộng này, miễn `base_bought - base_sold` đủ. Không đủ thì không đặt.
- Khi lệnh bán `filled`, cộng `base_sold`, tăng `cycle` của mức mua gốc, đặt lại lệnh mua tại giá mức đó với `generation` hiện tại.

Khớp một phần: để nguyên đến khi lệnh `filled`. Không đặt phía đối diện cho phần đã khớp dở.

### 8.4 Cấu hình DCA

| Trường             | Ràng buộc                                                                   |
| ------------------ | --------------------------------------------------------------------------- |
| `quote_per_slice`  | > 0, và notional sau khi ra size vẫn đạt `min_size`                         |
| `interval_seconds` | Tối thiểu 3600                                                              |
| `max_quote_total`  | Bội của `quote_per_slice`, lớn hơn hoặc bằng một lát                        |
| `ceiling_price`    | Null hoặc một giá limit. Có thì mọi lát dùng `min(ceiling, giá tham chiếu)` |

`max_quote_locked = max_quote_total`.

Mỗi lát đến hạn: giá tham chiếu là giá khớp cuối. Giá đặt = giá tham chiếu, hoặc `ceiling` nếu thấp hơn. `size = floor(quote_per_slice * 10^base_decimals / price)`. Đặt limit mua. Sau 60 giây còn `pending` hoặc `partially_filled` thì hủy phần còn, lát thành `expired`, `quote_spent` chỉ cộng phần đã khớp. Lát sau vẫn theo lịch, không bù lát hết hạn. `quote_spent + quote_per_slice > max_quote_total` thì không đặt lát mới và chuyển bot sang `stopped` với event `stopped`.

### 8.5 Scheduler

`apps/backend/src/strategy/mod.rs`, một task tokio khởi động từ `main` sau engine. Chu kỳ 1 giây. Đọc bot `running` của đúng `venue_id`.

Đặt và hủy đi qua channel lệnh của engine với `source = user_bot` và `account_id` của chủ bot. Không gọi HTTP tới chính tiến trình. Không giữ bí mật khóa API.

Khởi động lại: với mức hoặc lát `open`, gửi lại đúng `command_id` đã lưu. Engine trả kết quả cũ nếu lệnh đã nhận. Không tạo intent mới chỉ vì tiến trình chết.

Pause: tăng `generation`, hủy mọi lệnh `open` của bot đó, mức về `idle`. Resume: đặt lại phía đang dang dở với intent chứa `generation` mới.

Stop: hủy lệnh mở của bot, trạng thái `stopped`.

`user_bots_enabled = false`, hoặc lỗ ngày chạm trần: mọi bot `running` và `paused` của sổ (hoặc của tài khoản, với lỗ ngày) sang `halted`, hủy lệnh `user_bot` đang mở, event `halted`. Tick sau không đặt lệnh mới cho bot `halted`.

Cờ tắt và lỗ ngày dùng cùng đường hủy với khách: `CancelOrder` theo `order_id`, `command_id` dạng `cancel:{order_id}`. Hủy lệnh không tồn tại trả `ORDER_NOT_FOUND` và được ghi event, không làm tick panic.

### 8.6 Route

Bearer phiên, trừ pause và stop.

| Phương thức | Đường                   | Việc                                                                                                                                                           |
| ----------- | ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| POST        | `/api/bots`             | Tạo `draft`. Body: `kind`, `market_id`, `config`                                                                                                               |
| GET         | `/api/bots`             | Bot của chủ phiên                                                                                                                                              |
| GET         | `/api/bots/{id}`        | Cấu hình, trạng thái, `base_bought`, `base_sold`, `quote_spent`, event mới nhất                                                                                |
| POST        | `/api/bots/{id}/arm`    | Body bắt buộc `risk_ack: true` và `max_quote_locked` đúng bằng số máy chủ vừa tính. Sai số: `RISK_ACK`. Cờ sổ tắt hoặc lỗ ngày: `BOT_HALTED` hoặc `DAILY_LOSS` |
| POST        | `/api/bots/{id}/pause`  |                                                                                                                                                                |
| POST        | `/api/bots/{id}/resume` |                                                                                                                                                                |
| POST        | `/api/bots/{id}/stop`   |                                                                                                                                                                |

Pause, resume, stop nhận Bearer hoặc khóa `can_trade` của cùng chủ. Tạo và arm chỉ nhận Bearer. Bot của người khác: `BOT_NOT_FOUND`.

`GET /api/bots/{id}` kèm các lệnh mở của bot (đọc `user_bot_levels` / `user_bot_slices` rồi khớp `orders`) và tổng phí đã trả của các `trade_id` trong `user_bot_pnl` của bot đó.

### 8.7 Thứ tự làm

1. Enum trạng thái, bảng bot, mức, lát, event. Thêm `user_bot` vào `OrderSource` và vào check `engine_events.source`.
2. Kiểm struct cấu hình, tính `max_quote_locked`, từ chối cấu hình xấu trước khi ghi.
3. Route CRUD và arm.
4. Scheduler grid, rồi DCA. Ghi `user_bot_pnl` khi thấy khớp của lệnh bot.
5. Pause, resume, stop, halt theo cờ sổ và theo lỗ ngày.
6. Test `BOT-*`, gồm tắt tiến trình giữa chừng.

## 9. Bot 4 — Backtest

### 9.1 Route

| Phương thức | Đường                      | Việc                                         |
| ----------- | -------------------------- | -------------------------------------------- |
| POST        | `/api/bots/backtests`      | Chạy thử một cấu hình, không ghi `user_bots` |
| GET         | `/api/bots/backtests/{id}` | Đọc kết quả                                  |

Bearer và khóa `can_read` đều gọi được. Body: `kind`, `config`, `market_id`, `from`, `to`, `oos_from`. Thời gian Unix giây. `from < oos_from < to`. Khoảng `to - from` tối đa 366 ngày.

Grid đọc nến `1m`. DCA đọc nến `1h`. Thiếu một nhịp ở giữa khoảng: `CANDLES_GAP`, không thay bằng khung nến khác.

Số nến ước tính trên 50 000: ghi hàng `bot_backtests` trạng thái `running`, trả HTTP 202 và `id`. Task strategy chạy tiếp. Nhỏ hơn thì trả 200 với cùng thân kết quả.

`bot_backtests`: `id`, `account_id`, `request` JSONB, `status` (`running`, `done`, `failed`), `result` JSONB, `error_code`, `created_at`. Kết quả và request không chứa bí mật.

### 9.2 Cách khớp thử

Đi nến theo thời gian. Quyết định tại nến `t` chỉ được đọc các nến có thời điểm đóng nhỏ hơn `t`. Cần ít nhất một nến trước `from`; không có thì `INVALID_PARAMETER`.

Lệnh limit mua giá `P` khớp trên nến `t` khi `low < P`. Lệnh bán khớp khi `high > P`. Giá khớp là `P`, không phải đáy hay đỉnh. Chạm đúng `P` thì chưa khớp.

Phí lấy biểu phí đang hiệu lực tại thời điểm nến, cùng `effective_fee_schedule`. Không có biểu trên sổ `vn`: `FEE_SCHEDULE_MISSING`. Sổ `internal` dùng cột phí của thị trường như engine.

Trượt giá là tham số của lần chạy, `slippage_bps`, mặc định 10, tối đa 100. Khách gửi 0 thì vẫn dùng 10. Mua: số cơ sở nhận giảm `floor(size * slippage_bps / 10000)`. Bán: số báo giá nhận giảm cùng kiểu trên `pay`. Đây là phần bù vì chưa lưu độ sâu sổ lệnh theo thời gian. Không suy độ sâu từ một nến.

Grid trong backtest dùng đúng quy tắc tồn kho mục 8.3. Giá tham chiếu ban đầu là giá đóng của nến ngay trước `from`. DCA đặt theo lịch và theo giá đóng nến trước đó, hết hạn nếu không có nến thỏa `low < P` cho đến lát kế.

Khoảng `[from, oos_from)` và `[oos_from, to)` tính riêng. Cùng một cấu hình, không chỉnh tham số giữa hai khoảng.

### 9.3 Thân kết quả

Mỗi khoảng có `trade_count`, `fees_quote`, `net_quote`, `max_drawdown_quote`. Tất cả là chuỗi nguyên. `net_quote` là báo giá nhận ròng trừ báo giá đã trả, tính đến hết khoảng, gồm cả phần tồn kho định giá bằng giá đóng nến cuối của khoảng đó. `max_drawdown_quote` là mức giảm lớn nhất của đường `net_quote` cộng dồn. Không có trường phần trăm năm, không có chữ “APY”, không có câu hứa lợi nhuận.

Cả hai khoảng nằm trong `in_sample` và `out_of_sample`. Trường `disclaimer` luôn là đúng câu:

```text
Kết quả backtest không bảo đảm kết quả tương lai. Hiệu suất trên dữ liệu quá khứ không phản ánh lợi nhuận thật.
```

### 9.4 Thứ tự làm

1. Bảng `bot_backtests` và hai route.
2. Bộ mô phỏng grid và DCA trong `apps/backend/src/strategy/backtest.rs`, test thuần trên nến giả.
3. Nối ClickHouse. Áp dụng `CANDLES_GAP` và ngưỡng 50 000.
4. Test `BT-*`.

## 10. Bot 5 — Giao diện

Trang `apps/frontend/src/app/bots/page.tsx` và `apps/frontend/src/app/bots/new/page.tsx`. Thêm mục “Bot” cạnh các mục đã có trên thanh điều hướng.

Trang danh sách: từng bot với trạng thái, thị trường, vốn khóa đã xác nhận, phí đã trả, nút tạm dừng, chạy tiếp, dừng hẳn. Trạng thái `halted` hiện `halt_reason` và chỉ còn nút dừng hẳn.

Trang tạo: chọn grid hoặc DCA, gửi cấu hình, nhận `max_quote_locked` từ `POST /api/bots` (trường trả về thêm trên bản ghi `draft`). Ô xác nhận ghi rõ số đó và câu: bot có thể khóa tới số này, giá ra ngoài vùng thì lưới không khớp thêm, phí tính theo biểu đang niêm yết. Nút bật gọi `arm` với đúng số máy chủ trả. Chưa chọn ô xác nhận thì nút bật không gửi request.

Khối backtest trên trang tạo: hai cột trong mẫu và ngoài mẫu, bốn số của mục 9.3, và `disclaimer` nguyên văn. Không đổi câu, không thêm tỷ suất.

Form hạn mức trên `/account`: các trường của `PUT /api/risk-limits`, hiện trần sổ bên cạnh. Lỗi `RISK_LIMIT` và `PRICE_BAND` hiện mã đó trên phiếu đặt lệnh hiện có.

`Làm bot 5` xong khi, trên sổ `internal` đang chạy: tạo một grid nháp, thấy số vốn khóa, bật sau khi xác nhận, tạm dừng, và backtest hiện đủ hai cột cùng câu cảnh báo. Chuỗi giao diện không chứa “APY” hay “lợi nhuận dự kiến”.

## 11. Kiểm thử

Đặt tên trong `apps/backend/tests/user_bot_tests.rs`, trừ test thuần của FIFO và backtest nằm cạnh module.

| Mã       | Việc phải thấy                                                                                                          |
| -------- | ----------------------------------------------------------------------------------------------------------------------- |
| `KEY-1`  | Khóa `can_trade` gọi route rút và nhận `API_KEY_SCOPE`. Không có hàng rút mới                                           |
| `KEY-2`  | Cùng `command_id`, cùng thân: một lệnh. Thân khác: `COMMAND_CONFLICT`                                                   |
| `KEY-3`  | IP ngoài `ip_allowlist` nhận `API_KEY_IP`                                                                               |
| `KEY-4`  | Sau revoke, request kế tiếp nhận `API_KEY_REVOKED`                                                                      |
| `KEY-5`  | Log của lần tạo khóa không chứa hex bí mật                                                                              |
| `RISK-1` | Lệnh trên trần bị `RISK_LIMIT` và không có hàng `received`                                                              |
| `RISK-2` | `PUT` hạn mức trên trần sổ không ghi hàng                                                                               |
| `RISK-3` | Giá limit ngoài `price_band_bps` nhận `PRICE_BAND`                                                                      |
| `RISK-4` | FIFO: mua 2, bán 1, `closed_quote_pnl` đúng phần đã đóng. Phần mua còn lại không làm tăng lỗ ngày                       |
| `BOT-1`  | Giết tiến trình khi grid đang có lệnh mở. Sau khi lên lại, cùng các `command_id`, không có lệnh thứ hai cho cùng intent |
| `BOT-2`  | Pause hủy đúng lệnh của bot đó. Lệnh tay cùng tài khoản còn trên sổ                                                     |
| `BOT-3`  | Grid không đặt bán khi `base_bought = base_sold`                                                                        |
| `BOT-4`  | Lỗ ngày chạm trần: bot sang `halted`, lệnh `user_bot` bị hủy, lệnh `ui` mới vẫn đặt được                                |
| `BT-1`   | Nến có `low = P` không khớp lệnh mua giá `P`. Nến sau có `low < P` thì khớp tại `P`                                     |
| `BT-2`   | Quyết định tại nến `t` không đọc `high`/`low` của chính nến đó                                                          |
| `BT-3`   | JSON kết quả không có khóa khớp `apy`, `roi` hoặc `expected`                                                            |

Test bot 3 dùng faucet của `test-tools` trên sổ `internal`. Không thêm đường đúc số dư.

## 12. Chỗ sửa trong code

| Việc       | File                                                                  |
| ---------- | --------------------------------------------------------------------- |
| Bảng       | `apps/backend/src/db/pg/migrations/20261210180000_user_bots.sql`      |
| Khóa API   | `apps/backend/src/api/rest/apikeys.rs`, `auth.rs`, `api/ws/client.rs` |
| Trần       | `apps/backend/src/engine/gates.rs`, `api/rest/risk.rs`, `ops/`        |
| Bot        | `apps/backend/src/strategy/mod.rs`, `grid.rs`, `dca.rs`               |
| Backtest   | `apps/backend/src/strategy/backtest.rs`                               |
| Nguồn lệnh | `models/domain.rs` `OrderSource::UserBot`                             |
| Giao diện  | `apps/frontend/src/app/bots/page.tsx`, `bots/new/page.tsx`            |

`apps/bots/**` không nằm trong các lệnh của spec này.
