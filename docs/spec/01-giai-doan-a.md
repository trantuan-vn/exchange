# Spec giai đoạn A: sổ lệnh đủ tin để giữ tiền nội bộ

Spec con của [00-khung-san-pham.md](00-khung-san-pham.md). Đây là thiết kế để làm, gồm schema, luồng lệnh, API và cách kiểm tra đầu ra. Giai đoạn B trở đi không được bắt đầu trên một nhánh còn cộng trừ `balances` trực tiếp.

Giai đoạn này làm cho số dư nội bộ và sổ lệnh sống sót khi tiến trình chết, và làm cho dữ liệu riêng của một khách không đọc được bằng danh tính của khách khác. Tiền ở đây là số dư đã ghi trong sổ cái của môi trường thử. Chưa có nạp rút, chưa có VND, chưa có hồ sơ định danh pháp lý.

## 1. Xong khi

Ba điều dưới đây cùng đúng thì giai đoạn đóng.

1. Bộ kiểm thử hiện có vẫn xanh sau khi chuyển sang sổ cái và danh tính mới. Xanh nghĩa là các hành vi đang được bảo vệ vẫn đúng: khớp giá–thời gian, khớp một phần, hủy, cấm tự khớp, phí maker/taker, số dư không âm. Chữ ký giả và cột `user_address` trong body không được giữ lại để cho bộ test cũ chạy nguyên trạng.
2. Có kịch bản giết tiến trình ở hai điểm trong mục 6. Sau khi khởi động lại, với mọi tài khoản và mọi token: số dư khả dụng và số dư khóa bằng sổ cái; số dư khóa bằng phần còn phải giữ của các lệnh mở; sổ lệnh trong bộ nhớ bằng các lệnh `pending` và `partially_filled` trong PostgreSQL.
3. Hai tài khoản đã xác thực không đọc được lệnh, số dư, giao dịch riêng hay kênh WebSocket riêng của nhau. Băng công khai không còn địa chỉ và `account_id` của hai bên khớp.

Thêm bốn cổng ra, vì khung đã ghi chúng vào việc của giai đoạn này:

- Bản biên dịch sản xuất không đăng ký `/api/drip` và `/api/admin`.
- Lệnh market không khớp quá trần lệch giá.
- Hủy của một tài khoản được xử lý trước đặt mới của chính tài khoản đó khi cả hai còn nằm trong hàng chờ.
- `GET /metrics` có độ trễ khớp và độ sâu sổ lệnh. Một lần `pg_dump` được phục hồi vào database trống và truy vấn bất biến trong mục 11 trả về không có hàng lệch.

## 2. Ngoài giai đoạn này

Chi tiết các việc chuyển sang giai đoạn B nằm ở [02-giai-doan-b.md](02-giai-doan-b.md).

| Việc                                                                         | Giai đoạn nhận                               |
| ---------------------------------------------------------------------------- | -------------------------------------------- |
| Hồ sơ định danh, trạng thái duyệt, `investor_scope`, cặp `*/VND`             | B                                            |
| Biểu phí có ngày hiệu lực, thông báo 30 ngày, `fee_schedule_id`              | B                                            |
| Khấu trừ thuế, sổ giá vốn, mã hóa dữ liệu nhạy cảm, nhật ký thiết bị         | B                                            |
| Nạp rút, ví, ngân hàng, `suspense`, `client_custody`, `withdrawal_broadcast` | C                                            |
| Cổng vận hành hai người, giám sát, báo cáo tháng, cấp độ 4                   | D                                            |
| Khách hàng nội bộ tự doanh, ưu tiên kênh tạo thanh khoản                     | E                                            |
| Khớp đồng thời nhiều thị trường, cam kết độ trễ với khách                    | Làm cứng, sau khi có số đo của giai đoạn này |
| Khóa API với quyền tách đọc, giao dịch, rút                                  | Sau giai đoạn này, khi có phiên ổn định      |

`venue_id` của giai đoạn này là `internal`. Dữ liệu thử không được mang sang sổ được cấp phép. Giai đoạn B tạo sổ Việt Nam bằng dữ liệu mới.

## 3. Chỗ đang hở trong code

Các việc dưới đây là đối tượng phải bị thay, không phải gợi ý.

| Việc hôm nay                                                                          | Chỗ                                                      | Hệ quả khi tiến trình chết giữa chừng                                             |
| ------------------------------------------------------------------------------------- | -------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Khóa số dư một câu lệnh riêng, rồi mới ghi lệnh                                       | `MatchingEngine::handle_place_order`                     | Số dư đã khóa, không có lệnh                                                      |
| Khớp và thu phí một giao dịch riêng, phần market còn lại mở khóa bằng câu lệnh sau đó | `engine/executor.rs`, nhánh market trong `engine/mod.rs` | Phí và khớp đã vào database, phần khóa còn lại thì chưa                           |
| Sửa sổ lệnh trong bộ nhớ sau khi đã ghi giao dịch                                     | `orderbook.apply_trades`                                 | Database và bộ nhớ lệch cho đến khi tiến trình chết; lúc chết thì bộ nhớ mất sạch |
| Khởi động với sổ lệnh rỗng                                                            | `MatchingEngine::new`                                    | Lệnh mở trong database không còn trên sổ                                          |
| `signature` bị bỏ qua                                                                 | `api/rest/trade.rs`, `user.rs`, `drip.rs`                | Body tự khai `user_address`                                                       |
| Kênh riêng đăng ký bằng `user_address`                                                | `api/ws/client.rs`                                       | Ai cũng nghe số dư của người khác                                                 |
| Market khớp mọi mức giá                                                               | `Matcher::can_match_price`                               | Một lệnh ăn hết độ sâu                                                            |
| Một hàng `mpsc` đến trước xử lý trước                                                 | `MatchingEngine::run`                                    | Hủy xếp sau đặt mới của cùng tài khoản                                            |
| `POST /api/drip` và `AdminRequest::Faucet` cộng `balances`                            | `drip.rs`, `admin.rs`                                    | Đúc số dư, và đúc ngoài sổ cái                                                    |
| Ảnh Docker build `--release` không có cờ tính năng                                    | `apps/backend/Dockerfile`                                | Giữ nguyên lệnh build. Cờ thử phải mặc định tắt để ảnh này không có faucet        |

Phí hôm nay cộng vào user `system`. Giai đoạn này chuyển số đó sang sổ `fee`. User `system` hết vai trò số dư.

Công thức khối lượng báo giá giữ nguyên, làm tròn về không:

```text
quote_amount = price_atoms * size_atoms / 10^base_decimals
```

`price`, `size`, phí và số dư tiếp tục là `u128` trong Rust và `NUMERIC(39,0)` trong PostgreSQL. Phí = `amount * bps / 10000`, làm tròn về không. Không đưa số thực vào đường này.

## 4. Quyết định đã chốt

1. **PostgreSQL là nhật ký lệnh.** Không thêm file write-ahead log riêng. Một file ngoài database sẽ không nằm trong lần phục hồi `pg_dump` của giai đoạn này. Bảng `engine_events` chỉ chèn, là nhật ký. Bộ nhớ chỉ sửa sau khi giao dịch sổ cái đã commit.
2. **Một lệnh API là một giao dịch sổ cái.** Khóa, khớp, phí, mở phần còn lại và cập nhật lệnh nằm trong cùng một commit. Hết cửa sổ “đã khóa nhưng chưa có lệnh”.
3. **Dựng lại sổ lệnh từ lệnh mở, rồi mới chạy các nhật ký chưa chốt.** Ảnh chụp sổ lệnh mỗi giây hiện dùng để phát WebSocket. Nó không phải nguồn phục hồi.
4. **Danh tính là `accounts.id`.** Địa chỉ ví là `signing_address`, dùng để kiểm chữ ký. `orders.user_address` và `trades.buyer_address` / `seller_address` bỏ trong migration của giai đoạn này.
5. **Chữ ký EIP-191 `personal_sign`.** Khóa ký do khách giữ trên thiết bị; không dùng Turnkey hay SaaS ví ngoài lãnh thổ. Địa chỉ recover được so sánh không phân biệt hoa thường với `signing_address`. Đích sổ Việt Nam: đăng nhập WebAuthn/passkey + phiên máy chủ (xem `docs/spec/kien-truc-vault-kms-hsm-mpc-cex.md` mục 7.6); đường Bearer session thay cho mở phiên bằng ví nhúng SaaS khi frontend đã gỡ Turnkey.
6. **Faucet là cờ biên dịch `test-tools`, mặc định tắt.** Biến môi trường không được bật lại route trên bản đã dịch. Khi cờ bật, faucet vẫn ghi sổ cái: nợ `opening`, có `client_available`.
7. **Phí giai đoạn này vẫn lấy `markets.maker_fee_bps` và `taker_fee_bps`.** Mỗi giao dịch lưu số phí đã thu và hai suất đã dùng. Đổi cột trên `markets` không sửa giao dịch cũ. Bảng `fee_schedules` chưa tạo.
8. **Engine vẫn một luồng cho mọi thị trường.**

## 5. Sổ cái

### 5.1 Sổ được ghi trong giai đoạn này

| Mã                 | Chủ                           | Chiều tăng | Việc                                    |
| ------------------ | ----------------------------- | ---------- | --------------------------------------- |
| `client_available` | một `account_id`              | có         | Đặt được lệnh                           |
| `client_locked`    | một `account_id`              | có         | Đang giữ cho lệnh mở                    |
| `fee`              | không có chủ, theo `venue_id` | có         | Phí đã thu                              |
| `opening`          | không có chủ, theo `venue_id` | nợ         | Đối ứng của số dư đầu và của faucet thử |

`opening` chỉ để sổ cân. Nó không phải tiền khách và không có API đọc cho khách.

Các mã `client_custody`, `suspense`, `house`, `tax`, `withdrawal_broadcast` chưa có trong enum. Giai đoạn nào bắt đầu ghi mã đó thì migration của giai đoạn đó thêm giá trị enum.

### 5.2 Bút toán

Mỗi lệnh API đã chấp nhận sinh một `tx_id`. Trong một `tx_id`, với từng token, tổng nợ bằng tổng có. Mỗi dòng chỉ có một phía khác không.

Ràng buộc hoãn đến cuối giao dịch kiểm tra cân. Ứng dụng không tự coi là xong nếu trigger từ chối.

**Đặt lệnh được nhận vào sổ**

Mua, khóa báo giá. Bán, khóa cơ sở. `reserve` tính theo mục 5.3.

| Nợ                           | Có                        | Số lượng  |
| ---------------------------- | ------------------------- | --------- |
| `client_available` của khách | `client_locked` của khách | `reserve` |

**Khớp một phần**

Gọi `pay = floor(match_price * fill_size / 10^base_decimals)`. Phí người mua tính trên `fill_size` của token cơ sở. Phí người bán tính trên `pay` của token báo giá. Suất nào thuộc maker hay taker giữ đúng quy tắc `executor.rs` hiện tại: bên taker chịu `taker_fee_bps`, bên maker chịu `maker_fee_bps`.

`release` là phần khóa của lát cắt này, theo mục 5.3. Với lệnh mua, `release` là báo giá và `release >= pay`. Với lệnh bán, `release = fill_size`.

Token cơ sở:

| Nợ                            | Có                               | Số lượng                |
| ----------------------------- | -------------------------------- | ----------------------- |
| `client_locked` của người bán | `client_available` của người mua | `fill_size - buyer_fee` |
| `client_locked` của người bán | `fee`                            | `buyer_fee`             |

Token báo giá, lệnh mua đã khóa ở giá giới hạn nên có thể dư so với giá khớp:

| Nợ                            | Có                               | Số lượng           |
| ----------------------------- | -------------------------------- | ------------------ |
| `client_locked` của người mua | `client_available` của người mua | `release - pay`    |
| `client_locked` của người mua | `client_available` của người bán | `pay - seller_fee` |
| `client_locked` của người mua | `fee`                            | `seller_fee`       |

Dòng nào có số lượng bằng không thì không ghi. `buyer_fee` và `seller_fee` không vượt quá số chúng được trừ vào.

**Phần còn lại của lệnh market, hoặc hủy**

| Nợ                        | Có                           | Số lượng                        |
| ------------------------- | ---------------------------- | ------------------------------- |
| `client_locked` của khách | `client_available` của khách | phần `reserve` còn lại của lệnh |

**Faucet của bản `test-tools`, và số dư chuyển từ bảng `balances`**

| Nợ        | Có                 | Số lượng                            |
| --------- | ------------------ | ----------------------------------- |
| `opening` | `client_available` | phần khả dụng                       |
| `opening` | `client_locked`    | phần đang khóa cho lệnh mở còn sống |

### 5.3 Cách tính phần khóa

Khóa của một lệnh mua khi vào sổ:

```text
lock = floor(price * size / 10^base_decimals)
```

Khóa của một lệnh bán là `size`.

Khi một lệnh mua khớp nhiều lát, lát không phải lát cuối giải phóng `floor(price * fill_size / 10^base_decimals)`. Lát cuối giải phóng đúng phần `client_locked` còn lại của lệnh đó. Quy tắc này để tổng các lần làm tròn không để lại bụi trong số dư khóa sau khi lệnh đã xong.

`pay` của mỗi lát vẫn là `floor(match_price * fill_size / 10^base_decimals)`, kể cả lát cuối. Phần `release - pay` về `client_available` của người mua. Với giá khớp không cao hơn giá giới hạn, `release >= pay`. Nếu phép trừ này âm, giao dịch rollback và lệnh bị từ chối. Đó là lỗi lập trình, không phải đơn khách gửi.

Bất biến, kiểm sau mỗi commit và sau mỗi lần phục hồi:

```text
client_locked(account, token)
  = tổng reserve còn lại của lệnh pending và partially_filled của account với token đó

client_available và client_locked
  = số dư suy ra từ ledger_entries của đúng mã sổ, đúng chủ, đúng token
```

`balance_projections` được cập nhật trong cùng giao dịch với các dòng sổ cái. Engine đọc bảng này. Không hàm nào khác được `INSERT` hay `UPDATE` bảng này. `Db::add_balance`, `subtract_balance`, `lock_balance`, `unlock_balance` và các biến thể `_tx` bị xóa khỏi crate. `update_balance` cũng xóa.

### 5.4 Schema

Migration mới nằm trong `apps/backend/src/db/pg/migrations/`, timestamp sau `20251020040857_init.sql`.

```sql
CREATE TABLE venues (
    id TEXT PRIMARY KEY,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

INSERT INTO venues (id) VALUES ('internal');

CREATE TABLE accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    signing_address TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, signing_address)
);

CREATE TYPE ledger_account AS ENUM (
    'client_available',
    'client_locked',
    'fee',
    'opening'
);

CREATE TABLE ledger_entries (
    id BIGSERIAL PRIMARY KEY,
    venue_id TEXT NOT NULL REFERENCES venues (id),
    tx_id UUID NOT NULL,
    account ledger_account NOT NULL,
    owner_account_id UUID REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    debit NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (debit >= 0),
    credit NUMERIC(39, 0) NOT NULL DEFAULT 0 CHECK (credit >= 0),
    business_code TEXT NOT NULL,
    command_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK ((debit > 0) <> (credit > 0)),
    CHECK (
        (account IN ('client_available', 'client_locked') AND owner_account_id IS NOT NULL)
        OR (account IN ('fee', 'opening') AND owner_account_id IS NULL)
    )
);

CREATE INDEX ledger_entries_tx ON ledger_entries (tx_id);
CREATE INDEX ledger_entries_owner ON ledger_entries (owner_account_id, token_ticker);
CREATE INDEX ledger_entries_command ON ledger_entries (command_id);

CREATE TABLE balance_projections (
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    available NUMERIC(39, 0) NOT NULL CHECK (available >= 0),
    locked NUMERIC(39, 0) NOT NULL CHECK (locked >= 0),
    updated_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (account_id, token_ticker)
);

CREATE TABLE engine_events (
    seq BIGSERIAL PRIMARY KEY,
    command_id UUID NOT NULL,
    account_id UUID NOT NULL REFERENCES accounts (id),
    market_id TEXT REFERENCES markets (id),
    kind TEXT NOT NULL CHECK (kind IN ('place', 'cancel', 'cancel_all')),
    state TEXT NOT NULL CHECK (state IN ('received', 'committed', 'rejected')),
    request JSONB NOT NULL,
    result JSONB,
    ip TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (command_id, state)
);

CREATE INDEX engine_events_open ON engine_events (state, seq);

-- Một command_id chỉ có một kết cục.
CREATE UNIQUE INDEX engine_events_terminal
    ON engine_events (command_id)
    WHERE state IN ('committed', 'rejected');

CREATE TABLE sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_hash BYTEA NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    expires_at TIMESTAMPTZ NOT NULL,
    ip TEXT,
    user_agent TEXT
);

CREATE TABLE auth_nonces (
    nonce TEXT PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE audit_log (
    id BIGSERIAL PRIMARY KEY,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    actor_account_id UUID REFERENCES accounts (id),
    action TEXT NOT NULL,
    ip TEXT,
    detail JSONB NOT NULL
);
```

Trigger hoãn `ledger_entries_balanced`: sau khi giao dịch ghi xong, từng cặp `(tx_id, token_ticker)` có tổng `debit` bằng tổng `credit`.

`markets` thêm:

```sql
ALTER TABLE markets
    ADD COLUMN max_slippage_bps INT NOT NULL DEFAULT 500
    CHECK (max_slippage_bps >= 0 AND max_slippage_bps <= 10000);
```

Năm trăm điểm cơ bản là trần khởi điểm cho sổ thử còn mỏng. `config.toml` và `init_exchange` đặt lại được theo từng thị trường. Trần này là tham số rủi ro nội bộ, chưa phải biểu phí công bố.

`orders` đổi chủ:

```sql
ALTER TABLE orders ADD COLUMN account_id UUID REFERENCES accounts (id);
ALTER TABLE orders ADD COLUMN command_id UUID;
-- backfill, rồi:
ALTER TABLE orders ALTER COLUMN account_id SET NOT NULL;
ALTER TABLE orders DROP COLUMN user_address;
CREATE INDEX orders_account_status ON orders (account_id, status);
```

`trades` đổi chủ và lưu phí đã thu:

```sql
ALTER TABLE trades ADD COLUMN buyer_account_id UUID REFERENCES accounts (id);
ALTER TABLE trades ADD COLUMN seller_account_id UUID REFERENCES accounts (id);
ALTER TABLE trades ADD COLUMN quote_amount NUMERIC(39, 0);
ALTER TABLE trades ADD COLUMN buyer_fee NUMERIC(39, 0);
ALTER TABLE trades ADD COLUMN seller_fee NUMERIC(39, 0);
ALTER TABLE trades ADD COLUMN maker_fee_bps_applied INT;
ALTER TABLE trades ADD COLUMN taker_fee_bps_applied INT;
-- backfill từ lệnh, rồi NOT NULL và bỏ buyer_address, seller_address.
-- CHECK (buyer_account_id <> seller_account_id)
```

`users` bị bỏ sau khi mỗi `address` đã có một `accounts` và mọi khóa ngoại đã chuyển. Địa chỉ `system` không thành tài khoản khách. Số dư của nó, nếu có, ghi vào `fee` với bút toán đối ứng `opening`.

Bảng `balances` bị bỏ trong cùng migration, sau khi đã sinh bút toán mở sổ và `balance_projections`. Không để view ghi được mang tên cũ.

### 5.5 Quyền database

Role `exchange_app` dùng lúc chạy server:

- `INSERT`, `SELECT` trên `ledger_entries`, `engine_events`, `audit_log`.
- Không `UPDATE`, không `DELETE` trên ba bảng đó.
- `SELECT`, `INSERT`, `UPDATE` trên `balance_projections`, `orders`, `sessions`.
- `DELETE` trên `sessions` và `auth_nonces` để đăng xuất và quên nonce hết hạn.

Vì `engine_events` không sửa, trạng thái lệnh là hàng mới. Một `command_id` có một hàng `received`, rồi một hàng `committed` hoặc `rejected`. Hàng `received` không bị cập nhật tại chỗ.

Môi trường thử một role superuser vẫn chạy được migration. Bản chạy thử nghiệm phục hồi dùng `exchange_app` cho tiến trình server.

### 5.6 Chuyển dữ liệu đang có

Với mỗi hàng `balances` của user khác `system`:

1. Tạo `accounts` cho `users.address` nếu chưa có, `venue_id = internal`.
2. Ghi bút toán mở sổ như mục 5.2. `available = amount - open_interest`, `locked = open_interest`.
3. Gắn `orders.account_id` và hai phía của `trades`.

Lệnh đang `pending` hoặc `partially_filled` phải thỏa bất biến khóa sau backfill. Nếu hàng `balances` không đủ khóa so với lệnh mở, migration dừng và in từng `(address, token)` lệch. Không tự bịa bút toán cho khớp.

Database thử có thể tạo lại từ đầu thay vì backfill. Migration vẫn phải có đường backfill, vì môi trường đang chạy không được giả định là rỗng.

## 6. Nhật ký lệnh và phục hồi

### 6.1 Thứ tự một lệnh đặt

`Matcher::match_order` đã đọc sổ mà không sửa sổ. Giữ tính chất đó.

```text
HTTP đã xác thực
  │
  ▼
Sai bước giá, lô, kích thước, thiếu giá bảo vệ
  → trả lỗi, không ghi engine_events
  │
  ▼
Ghi engine_events state = received, commit     ← nhật ký bền, sổ nhớ chưa đổi
  │
  ▼
Đọc sổ nhớ, lập danh sách khớp và bút toán     ← thuần, chưa ghi
  │
  ├─ không đủ số dư hoặc ngoài trần
  │    ghi rejected, không bút toán, không sửa sổ nhớ
  │
  ▼
Một giao dịch: ledger_entries, projections,
orders, trades, engine_events state = committed
  │
  ▼
Sửa sổ nhớ theo kết quả đã commit
  │
  ▼
Phát sự kiện WebSocket và trả lời khách
```

Sai bước giá, sai lô, sai kích thước, hoặc lệnh market không có giá bảo vệ: trả lỗi ngay, không ghi `engine_events`.

Không đủ số dư, hoặc mức giá nằm ngoài trần market: quyết định ở bước lập kế hoạch, sau khi `received` đã commit. Ghi `rejected` cùng lý do, không bút toán, không sửa sổ nhớ. Gửi lại cùng `command_id` trả lại đúng từ chối đó.

Phát lại một hàng `received` phải tính lại trần trên sổ vừa nạp. Sổ lúc phát lại không còn mức giá hợp lệ thì ghi `rejected`, không khớp bằng được.

Hủy và hủy hết đi cùng thứ tự. Chúng không gọi matcher.

Điểm hỏng và cách xử lý:

| Chết ở                                                         | Database                                                             | Khởi động lại                                                                                              |
| -------------------------------------------------------------- | -------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Trước commit của `received`                                    | Không có lệnh                                                        | Khách gửi lại. Chưa có tác dụng phụ                                                                        |
| Sau `received`, trước commit sổ cái                            | Có `received`, sổ cái chưa đổi, sổ nhớ của tiến trình chết không còn | Phát lại lệnh này                                                                                          |
| Sau commit sổ cái, trước khi sửa sổ nhớ hoặc trước khi trả lời | Sổ cái và `committed` đã đủ                                          | Nạp lệnh mở từ database. Không phát lại. Gửi lại cùng `command_id` trả `result` đã lưu, không khớp lần hai |

Phát lại chỉ chạy với `received` chưa có hàng `committed` hoặc `rejected`, theo `seq` tăng dần. Phát lại dùng chính bộ lập khớp, trên sổ vừa nạp từ lệnh mở. Vì lần chạy trước chưa sửa sổ nhớ và chưa commit sổ cái, kết quả phát lại là kết quả của một lần chạy sạch.

Sau phát lại, không còn `received` treo. Nếu phát lại không ghi được `committed` hoặc `rejected`, engine không mở cổng nhận lệnh mới.

### 6.2 Nạp sổ lúc khởi động

1. Đọc `orders` của `venue_id = internal` với `status IN ('pending', 'partially_filled')`.
2. Đưa từng lệnh vào sổ đúng thị trường, đúng phía, đúng giá. Trong một mức giá, sắp theo `created_at` rồi `id`.
3. Phát lại `received` còn treo.
4. Chạy truy vấn bất biến mục 11. Lệch thì tiến trình thoát, không nhận lệnh.

Lệnh `filled` và `cancelled` không vào sổ.

Hủy một lệnh thấy trong database mà không có trên sổ, hoặc ngược lại, là vỡ bất biến. Engine từ chối mọi lệnh mới và thoát. Không tự mở khóa để “chữa”.

### 6.3 Idempotency

Mọi `place`, `cancel` và `cancel_all` mang `command_id` do khách sinh, kiểu UUID. Unique theo `(command_id, state)` như schema.

Cùng `command_id`, cùng body: trả lại đúng trạng thái HTTP và body đã lưu, gồm cả lần đã `rejected`.

Cùng `command_id`, body khác: HTTP 409, mã `COMMAND_CONFLICT`. So sánh body đã lưu với body mới trên các trường nghiệp vụ, không so từng byte JSON.

`command_id` chưa từng thấy đi qua mục 6.1.

## 7. Khớp, trần market, ưu tiên hủy

### 7.1 Trần lệnh market

`order.price` của lệnh market là giá bảo vệ do khách gửi, bắt buộc, lớn hơn không, trúng `tick_size`. Hết nghĩa “bỏ qua giá”.

Giá tham chiếu lấy tại lúc lập khớp, sau khi các lệnh hủy đứng trước trong lịch đã áp vào sổ:

- Mua: `best_ask` đang có.
- Bán: `best_bid` đang có.

Trần lệch, số nguyên:

```text
buy_cap  = floor(best_ask * (10000 + max_slippage_bps) / 10000)
sell_cap = ceil(best_bid * (10000 - max_slippage_bps) / 10000)
```

Phép chia là số nguyên. `floor` là phép chia nguyên. `ceil(n / d)` là `(n + d - 1) / d`. Tràn `u128` thì từ chối lệnh, mã `INVALID_PARAMETER`, không ghi `received`.

Nếu `sell_cap` không trúng tick thì nâng lên tick kế. Nếu `buy_cap` không trúng tick thì hạ xuống tick kế. Bước làm tròn này không được nới trần.

Giá được phép khớp:

- Mua market: giá maker `<= min(order.price, buy_cap)`.
- Bán market: giá maker `>= max(order.price, sell_cap)`.

Sổ phía đối diện trống, hoặc mức tốt nhất đã nằm ngoài giá được phép: ghi `rejected`, mã `MARKET_PROTECTION`. Không khóa số dư.

Phần còn lại sau khi các mức trong trần đã cạn giữ hành vi hiện tại: lệnh market không nằm lại trên sổ, phần chưa khớp được mở khóa, trạng thái `filled` nếu có khớp và `cancelled` nếu không khớp gì. Phần “không khớp gì” sau khi đã qua kiểm tra mức tốt nhất chỉ xảy ra nếu sổ đổi giữa kiểm tra và lập khớp trong cùng một luồng. Trong thiết kế một luồng, trường hợp đó không phát sinh từ lệnh của người khác. Vẫn xử lý đúng nếu phát lại gặp sổ đã khác đi vì một lệnh `received` đứng trước.

Khóa của lệnh mua market dùng giá hiệu lực `min(order.price, buy_cap)`, không dùng cả phần giá khách gửi nằm phía trên trần. Khách không bị khóa nhiều hơn mức lệnh này có thể tiêu. Phần không tiêu thì về `client_available` trong cùng giao dịch.

### 7.2 Tự khớp

Matcher bỏ qua maker cùng `account_id` và đi tiếp mức sau, đúng cách đang bỏ qua cùng `user_address`. Ràng buộc database `buyer_account_id <> seller_account_id` vẫn chặn nếu matcher sai. Cùng chủ hưởng lợi là việc của giai đoạn có `beneficial_owners`.

### 7.3 Ưu tiên hủy trong một tài khoản

Một lệnh đang chạy không bị ngắt. Ưu tiên chỉ áp lên hàng đã nhận mà chưa chạy.

Mỗi tài khoản có một hàng riêng, giữ đúng thứ tự đến. Lịch toàn cục chỉ nhìn đầu hàng của từng tài khoản.

Khi một tài khoản có ít nhất một lệnh hủy còn trong hàng của mình, mọi lệnh hủy đó được đưa lên trước mọi lệnh đặt của chính tài khoản đó. Thứ tự tương đối giữa các lệnh hủy giữ nguyên. Thứ tự tương đối giữa các lệnh đặt giữ nguyên.

Đầu hàng mang đi xử lý là đầu hàng có `seq` đến sớm nhất. Hủy của tài khoản này không nhảy qua đầu hàng của tài khoản khác.

Ví dụ đến theo thứ tự: đặt của A, đặt của B, hủy của A.

1. Hàng A được xoay thành hủy rồi mới đặt.
2. Đầu hàng B vẫn là đặt của B, đến trước hủy của A.
3. Chạy: đặt của B, hủy của A, đặt của A.

Kiểm thử then chốt: A đang khóa gần hết một token trong một lệnh mở. A gửi đặt mới cần số đó, rồi gửi hủy lệnh cũ, cả hai đã vào hàng trước khi engine kịp chạy đặt mới. Hủy chạy trước, đặt mới hết lỗi thiếu số dư. Đảo lại, nếu đặt của B đã vào trước hủy của A, đặt của B chạy trước hủy của A.

## 8. Danh tính, HTTP, WebSocket

### 8.1 Tài khoản

`POST /api/session` với chữ ký hợp lệ của một `signing_address` chưa có thì tạo `accounts` và tạo phiên. Đây là tài khoản nội bộ để giữ số dư thử. Giai đoạn B đóng đường tự tạo này và đặt bước duyệt phía trước. Giai đoạn A ghi điều đó trong `audit_log`, action `account_opened`.

Một địa chỉ chỉ có một tài khoản trong venue `internal`.

### 8.2 Phiên

Thông điệp ký, UTF-8, xuống dòng `\n`:

```text
exchange.session.v1
{signing_address viết thường}
{nonce}
{issued_at_unix_ms}
```

`issued_at` lệch quá 60 giây so với giờ server thì từ chối. `nonce` chưa dùng và được ghi vào `auth_nonces` đến khi hết hạn 10 phút. Hết hạn thì xóa khi gặp lại, không cần tiến trình dọn riêng.

Chữ ký là `personal_sign` của đúng thông điệp đó. Sai chữ ký: HTTP 401, mã `BAD_SIGNATURE`.

Token phiên là 32 byte ngẫu nhiên, trả một lần trong JSON, lưu `sha256` vào `sessions.token_hash`. Hết hạn tuyệt đối sau 12 giờ. Không gia hạn ngầm. Đăng nhập lại tạo phiên mới. Phiên cũ còn hạn vẫn dùng được đến khi hết hạn hoặc `DELETE /api/session`.

Mọi request đọc và ghi sau đó gửi `Authorization: Bearer {token}`. Hết hạn hoặc không có: HTTP 401, mã `UNAUTHENTICATED`.

### 8.3 Chữ ký từng lệnh

Khách không giữ phiên có thể ký từng lệnh giao dịch và từng lệnh đọc. Cùng thuật toán, thông điệp:

```text
exchange.command.v1
{signing_address viết thường}
{command_id}
{issued_at_unix_ms}
{nonce}
{sha256 hex của payload chuẩn}
```

Payload chuẩn là JSON không khoảng trắng, khóa sắp xếp theo byte, bỏ trường `signature`. Số và UUID giữ dạng chuỗi như trên dây. Cùng cửa sổ 60 giây và cùng bảng nonce.

Có cả Bearer lẫn chữ ký thì cả hai phải ra cùng một `account_id`. Lệch: HTTP 403, mã `FORBIDDEN`.

### 8.4 Quyền trên dữ liệu

Chủ của request là tài khoản của phiên hoặc của chữ ký. Body không được quyền chọn chủ.

`account_id` trong body, nếu gửi, phải trùng chủ đã xác thực. Khác: HTTP 403, mã `FORBIDDEN`. Không trả dữ liệu.

Hủy lệnh của người khác, hoặc hủy lệnh không tồn tại, cùng một mã `ORDER_NOT_FOUND`. Không cho dò sự tồn tại của lệnh.

Lệnh đọc số dư, lệnh và giao dịch chỉ trả hàng của chủ đã xác thực. Bỏ `user_address` khỏi `UserRequest`.

### 8.5 HTTP giữ và HTTP đổi

Giữ nguyên, không xác thực: `GET /api/health`, `POST /api/info`, `POST /api/candles`, tài liệu OpenAPI.

Đổi:

| Route                 | Việc                                                                                                                                                                  |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `POST /api/session`   | Mở phiên. Body: `signing_address`, `nonce`, `issued_at`, `signature`. Trả `token`, `account_id`, `expires_at`                                                         |
| `DELETE /api/session` | Thu hồi phiên của Bearer đang gửi                                                                                                                                     |
| `POST /api/trade`     | Như enum hiện tại, bỏ `user_address` và `signature` ở đường Bearer. Thêm `command_id`. Đường ký từng lệnh vẫn có `signature`, `signing_address`, `nonce`, `issued_at` |
| `POST /api/user`      | `orders`, `balances`, `trades` của chính chủ. Bỏ `user_address`                                                                                                       |

`ApiOrder.user_address` thành `account_id`. `ApiBalance` trả `available` và `locked`, bỏ `amount` và `open_interest`. `ApiTrade` trên đường riêng của khách trả `buyer_account_id` và `seller_account_id` vì người gọi là một bên của giao dịch. Băng công khai không trả hai trường này.

Mã lỗi mới, cùng kiểu `ErrorResponse` hiện có:

| Mã                  | HTTP |
| ------------------- | ---- |
| `UNAUTHENTICATED`   | 401  |
| `BAD_SIGNATURE`     | 401  |
| `FORBIDDEN`         | 403  |
| `COMMAND_CONFLICT`  | 409  |
| `MARKET_PROTECTION` | 400  |
| `ORDER_NOT_FOUND`   | 404  |

`InsufficientBalance` giữ, và chỉ nói về tài khoản đã xác thực.

`just types` sinh lại OpenAPI và schema WebSocket từ bản mặc định, tức là bản không có `test-tools`. SDK Rust, TypeScript và Python cập nhật theo schema đó. Phương thức faucet biến khỏi SDK công khai. Test gọi faucet bằng HTTP thô tới server dịch với `test-tools`, không bằng client công khai.

### 8.6 WebSocket

Thông điệp mới của khách:

```json
{ "type": "auth", "token": "<bearer>" }
```

Server trả `{ "type": "authed", "account_id": "..." }` hoặc `{ "type": "error", "code": "UNAUTHENTICATED" }`.

`trades`, `orderbook`, `candles` vẫn đăng ký không cần xác thực. `ServerMessage::Trade` bỏ `buyer_address` và `seller_address`.

`user_fills`, `user_orders`, `user_balances` chỉ đăng ký sau `auth`. Bỏ `user_address` khỏi thông điệp đăng ký. Server gắn kênh với tài khoản của phiên. Gửi `user_address` của tài khoản khác: trả lỗi `FORBIDDEN` và không thêm kênh.

Sự kiện số dư riêng chỉ đi tới phiên của `account_id` đó. Payload dùng `account_id`, `available`, `locked`.

### 8.7 Frontend tối thiểu

Để ứng dụng hiện tại còn đặt được lệnh sau khi API đổi:

- `useTradeFormSubmit.ts` và `useCancelOrder.ts` hết gửi chữ ký giả. Chúng mở phiên bằng chữ ký ví, rồi gửi Bearer và `command_id`.
- Đăng ký WebSocket riêng gửi `auth` trước.
- `FaucetDialog` chỉ hiện khi build frontend được đặt `NEXT_PUBLIC_TEST_TOOLS=1`. Bản trỏ vào server không có route thì nút không gọi `/api/drip`.
- Số dư trên `store.ts` đọc `available` và `locked`.

Chưa làm màn hình hồ sơ, KYC, nạp rút.

Bot trong `apps/bots` chỉ được trỏ vào server `test-tools`. Chúng không nằm trong tiêu chí đóng giai đoạn. Khi nào chạy lại thì ký lệnh như mục 8.3 và hết gọi faucet trên bản sản xuất.

## 9. Cờ `test-tools`

```toml
# apps/backend/Cargo.toml
[features]
default = []
test-tools = []
```

`create_rest` chỉ gắn `/api/drip` và `/api/admin` trong `#[cfg(feature = "test-tools")]`. OpenAPI và `ApiDoc` cùng điều kiện đó, để schema công khai không còn tag drip và admin.

Trong cờ này, admin giữ tạo token, tạo thị trường, faucet, và thêm `issue_session` để test lấy Bearer mà không phải ký. `issue_session` không bỏ qua kiểm tra chủ sở hữu: token chỉ đọc và ghi đúng tài khoản được cấp.

Faucet ghi bút toán `opening` → `client_available` và từ chối nếu token chưa tồn tại. Không gọi hàm cộng số dư trực tiếp, vì các hàm đó đã xóa.

`just backend` chạy `cargo run --features test-tools`. `apps/backend/Dockerfile` giữ `cargo build --release` không bật cờ.

`ENGINE_FAULT` chỉ được đọc trong bản `test-tools`. Giá trị `after_received` thoát tiến trình sau commit hàng `received` và trước giao dịch sổ cái. Giá trị `after_commit` thoát sau commit sổ cái và trước khi sửa sổ nhớ. Bản sản xuất không có nhánh đọc biến này.

Kiểm thử:

- `cargo test -p backend --features test-tools` cho bộ hiện có và bộ mới.
- `cargo test -p backend` cho các test gắn `#[cfg(not(feature = "test-tools"))]`, trong đó có test router không có `/api/drip` và `/api/admin`, và một request faucet nhận 404.

Test nào cần faucet hoặc `issue_session` gắn `#[cfg(feature = "test-tools")]`.

## 10. Chỉ số

`GET /metrics` trên địa chỉ `METRICS_ADDR`, mặc định `127.0.0.1:9090`. Không gắn vào router công khai, không đưa vào OpenAPI, không nhãn `account_id`.

Đồng hồ bắt đầu khi engine lấy ra một lệnh đã xác thực. Đồng hồ dừng khi commit sổ cái thành công, hoặc khi hàng `rejected` đã commit.

| Chỉ số                           | Kiểu      | Nhãn                                                                            |
| -------------------------------- | --------- | ------------------------------------------------------------------------------- |
| `engine_match_duration_seconds`  | histogram | `command` = `place`, `cancel`, `cancel_all`; `result` = `committed`, `rejected` |
| `engine_queue_depth`             | gauge     | không nhãn. Số lệnh đã vào lịch, chưa chạy                                      |
| `orderbook_best_size`            | gauge     | `market`, `side`                                                                |
| `orderbook_level_count`          | gauge     | `market`, `side`                                                                |
| `orderbook_cum_size`             | gauge     | `market`, `side`, `levels` = `1`, `5`, `10`                                     |
| `engine_commands_replayed_total` | counter   | không nhãn                                                                      |

Bucket của histogram, đơn vị giây: `0.0001, 0.0005, 0.001, 0.002, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 1`.

Gauge độ sâu cập nhật sau mỗi lệnh commit và trong vòng phát sổ lệnh một giây đã có. `cum_size` là tổng khối lượng cơ sở của một, năm hoặc mười mức giá tốt nhất. Sổ cụt thì lấy hết mức đang có.

Chưa có luật cảnh báo. Giai đoạn này chỉ cần số đo để giai đoạn làm cứng có chỗ đọc.

## 11. Sao lưu PostgreSQL

`scripts/postgres/backup.sh` chạy `pg_dump --format=custom` vào đường dẫn nhận từ đối số. Script không ghi vào git.

`scripts/postgres/restore_drill.sh` tạo database trống, `pg_restore` vào đó, rồi chạy `scripts/postgres/ledger_invariants.sql`. Lệch thì script thoát khác không.

`just drill-restore` gọi hai script trên một database có ít nhất một giao dịch và một lệnh mở.

`ledger_invariants.sql` trả các hàng lệch. Rỗng là đạt. Bốn kiểm tra:

1. Từng `(tx_id, token_ticker)` có tổng nợ khác tổng có.
2. `balance_projections` khác tổng có trừ tổng nợ của `client_available` và `client_locked`.
3. `locked` khác tổng reserve còn lại của lệnh `pending` và `partially_filled`, tính bằng công thức mục 5.3.
4. `engine_events` còn `received` mà không có `committed` hoặc `rejected` của cùng `command_id` sau khi engine đã báo sẵn sàng. Trong lần dump lúc server đang tắt, hàng `received` treo là hợp lệ chỉ khi đó là lần chết chủ đích của mục 6. Script diễn tập phục hồi chạy trên bản dump lấy lúc server đã tắt sạch, nên tập này phải rỗng.

ClickHouse không nằm trong lần diễn tập này. Nến không phải nguồn số dư.

Lưu giữ mười năm và lưu trú tại Việt Nam là điều kiện của sổ vận hành, chưa phải của database thử giai đoạn A.

## 12. Kiểm thử phải có

Giữ các file test hiện có và sửa chúng theo API mới. Thêm các kịch bản sau trong `apps/backend/tests/`.

**Giết sau commit.** Hai tài khoản, một lệnh limit nằm trên sổ, một lệnh đối ứng khớp một phần. `ENGINE_FAULT=after_commit`. Tiến trình con chết. Tiến trình mới, cùng database, không đặt biến fault. Kỳ vọng: `filled_size`, phí, projections và sổ nhớ trùng nhau; gửi lại đúng `command_id` không đổi số dư.

**Giết sau `received`.** `ENGINE_FAULT=after_received` trên một lệnh đặt còn lại trên sổ. Tiến trình mới phát lại đúng một lần. Số dư khóa bằng reserve của lệnh. Gửi lại `command_id` không tạo thêm dòng sổ cái.

**Cô lập.** Token của A gọi `POST /api/user` và đăng ký kênh số dư. Token của B làm cùng việc với body chứa `account_id` của A, và với kênh riêng. Cả hai bị từ chối. Băng `trades` của một khớp giữa A và B không chứa `account_id` nào.

**Trần market.** Sổ bán có hai mức, mức sau nằm ngoài `max_slippage_bps`. Lệnh mua market chỉ khớp mức trong trần, phần còn lại về khả dụng, không có lệnh market nằm trên sổ.

**Ưu tiên hủy.** Đúng hai thứ tự trong mục 7.3.

**Sổ cái.** Một giao dịch khớp có tổng nợ bằng tổng có từng token. Xóa một dòng trong test sẽ làm trigger hoặc truy vấn bất biến thất bại. Lệnh mua khớp giá tốt hơn giá giới hạn trả phần chênh về `available` và để `locked` bằng không khi khớp hết.

**Faucet.** Bản không cờ trả 404. Bản có cờ tăng `client_available` và sinh cặp bút toán cân với `opening`.

**Chữ ký.** Một test ký `personal_sign` thật với khóa secp256k1 đã biết, mở được phiên. Sai một byte thì 401.

**Độ sâu.** Sau một lệnh limit nằm trên sổ, `orderbook_best_size` của đúng thị trường và đúng phía bằng khối lượng còn lại.

Kiểm thử giết tiến trình dùng database Testcontainers đang có, vì dữ liệu phải còn sau khi tiến trình chết. Đây là kiểm thử tích hợp, không mock sổ cái.

## 13. Thứ tự làm

Làm theo thứ tự này. Bước sau giả định bước trước đã hết đường ghi số dư cũ.

1. Migration, trigger cân, backfill, xóa `balances` và các hàm cộng trừ. Engine chuyển sang một giao dịch sổ cái cho đặt, hủy và khớp. Fee vào sổ `fee`. Bộ test số dư chuyển sang projections.
2. `engine_events`, idempotency, nạp lệnh mở lúc khởi động, hai kịch bản giết tiến trình.
3. Lịch ưu tiên hủy và trần market.
4. `accounts`, phiên, chữ ký, siết HTTP và WebSocket, sinh lại SDK, sửa frontend tối thiểu.
5. Cờ `test-tools`, Dockerfile giữ build không cờ, OpenAPI công khai hết faucet.
6. `/metrics` và `just drill-restore`.

Mỗi bước xong vẫn dịch được và test của bước đó xanh. Không gộp bước 4 vào bước 1: sổ cái cần ổn định trước khi đổi bề mặt xác thực mà frontend đang gọi.

## 14. Việc cố ý chưa chốt

- Thời điểm tắt hẳn đường tự mở tài khoản bằng chữ ký. Giai đoạn B chốt cùng lúc với trạng thái duyệt.
- `max_slippage_bps` của từng thị trường thật. Cột có mặc định 500. `init_exchange` ghi đè khi vận hành thử muốn trần khác.
- Role `exchange_app` trên máy phát triển. Migration tạo role nếu chưa có và được phép bỏ qua trên database local một user. Bản diễn tập phục hồi thì dùng role này.
