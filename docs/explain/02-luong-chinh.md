# Các luồng chính

Mỗi mục gồm: danh sách bước, giải thích, rồi sơ đồ Mermaid. Các luồng bám container của stack local, process vai `all`. Khác nhau giữa sổ `internal` và sổ `vn` nằm ở [hai sổ](04-hai-so.md). Vai tách và process không có trong Compose nằm ở [tiến trình](06-tien-trinh.md).

Mục lục:

1. [Khách mở sàn và đăng nhập passkey](#1-khách-mở-sàn-và-đăng-nhập-passkey)
2. [Đặt lệnh và khớp](#2-đặt-lệnh-và-khớp)
3. [WebSocket đẩy sổ lệnh, lệnh và số dư](#3-websocket-đẩy-sổ-lệnh-lệnh-và-số-dư)
4. [Đọc nến cho biểu đồ](#4-đọc-nến-cho-biểu-đồ)
5. [Nhân sự vào cổng vận hành](#5-nhân-sự-vào-cổng-vận-hành)
6. [Khách tạo yêu cầu rút](#6-khách-tạo-yêu-cầu-rút)
7. [Nhân sự duyệt rút](#7-nhân-sự-duyệt-rút)
8. [Signer nhờ cụm MPC ký](#8-signer-nhờ-cụm-mpc-ký)
9. [Bot nhà cái lấy sổ ngoài rồi đặt lệnh](#9-bot-nhà-cái-lấy-sổ-ngoài-rồi-đặt-lệnh)
10. [Workload lấy secret từ Vault](#10-workload-lấy-secret-từ-vault)
11. [Khách nộp hồ sơ định danh](#11-khách-nộp-hồ-sơ-định-danh)

## 1. Khách mở sàn và đăng nhập passkey

### Các bước

1. Trình duyệt mở `http://localhost:3000`.
2. `exchange-frontend` trả HTML/JS.
3. JS gọi `POST /api/passkey/login/options` trên `http://localhost:8888`.
4. `exchange-backend` đọc credential đã lưu trong Postgres, trả challenge WebAuthn.
5. Trình duyệt ký challenge bằng passkey trên máy khách.
6. JS gửi `POST /api/passkey/login`.
7. Backend xác minh, tạo phiên, ghi Postgres, trả token phiên.
8. Các request sau gửi `Authorization: Bearer …`.

### Giải thích

Khóa đăng nhập của khách là passkey trên thiết bị. Backend chỉ giữ public key và phiên. Frontend không gọi Vault hay MPC. Origin local được cấu hình `PASSKEY_ORIGIN=http://localhost:3000` và `PASSKEY_RP_ID=localhost`.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant FE as exchange-frontend
  participant BE as exchange-backend
  participant PG as exchange-postgres

  Khach->>FE: GET http://localhost:3000
  FE-->>Khach: HTML/JS
  Khach->>BE: POST /api/passkey/login/options
  BE->>PG: Đọc credential passkey
  PG-->>BE: Public key đã đăng ký
  BE-->>Khach: Challenge WebAuthn
  Khach->>Khach: Ký challenge bằng passkey
  Khach->>BE: POST /api/passkey/login
  BE->>BE: Xác minh assertion
  BE->>PG: Ghi phiên
  BE-->>Khach: Token phiên
```

## 2. Đặt lệnh và khớp

### Các bước

1. UI khách gửi `POST /api/trade` tới backend `:8888`, kèm phiên hoặc khóa API.
2. HTTP từ chối đòn bẩy, `venue_id` lệch process, và trường `source` nếu người gửi không phải tài khoản nhà cái.
3. Cửa trước nhật ký kiểm phiên, trạng thái tài khoản, thị trường, tick, lot, hạn mức, IP trên sổ `vn`. Sai thì trả lỗi, không ghi `received`.
4. Engine ghi một dòng `received` và commit. Sổ nhớ chưa đổi.
5. Engine đọc sổ nhớ, lập danh sách khớp và các dòng bút toán. Bước này chưa ghi.
6. Không đủ số dư hoặc vướng cửa nghiệp vụ: ghi `rejected`, không bút toán, không sửa sổ nhớ.
7. Một transaction PostgreSQL ghi lệnh, giao dịch, bút toán, hình chiếu số dư và dòng `committed`, rồi commit.
8. Sau commit, engine mới sửa sổ nhớ, phát `EngineEvent`, trả JSON cho UI.
9. Vòng `ingest` trong cùng process đọc `ingest_cursor`, chèn từng giao dịch đã commit vào ClickHouse, rồi mới nhích con trỏ. Lỗi chèn không hoàn tác khớp và không nhích con trỏ.

### Giải thích

Khóa số dư là bút toán trong transaction ở bước 7, từ `client_available` sang `client_locked`, cùng lúc với phí. Không có bước khóa rồi mới khớp rồi mới ghi.

Sổ `vn` tạo `BTC/VND` và `ETH/VND` ở `pending_notice`. Lệnh mới bị `MarketNotTrading` cho đến khi nhân sự chuyển thị trường sang `trading`. Sổ `internal` mở thị trường `*/USDC` ở `trading` ngay. Engine chạy một luồng trong process backend. Bot nhà cái cũng đi đúng cửa `POST /api/trade`.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant BE as exchange-backend
  participant Eng as Matching engine<br/>trong backend
  participant PG as exchange-postgres
  participant Mem as Sổ nhớ

  Khach->>BE: POST /api/trade
  BE->>BE: Cửa HTTP
  alt Cửa từ chối trước nhật ký
    BE-->>Khach: Lỗi, không ghi received
  else Cửa cho qua
    BE->>Eng: EngineRequest đặt lệnh
    Eng->>PG: Commit received
    Eng->>Eng: Lập khớp trên bản sao sổ nhớ
    alt Không đủ số dư hoặc bị từ chối
      Eng->>PG: Ghi rejected
      Eng-->>Khach: Lỗi, sổ nhớ giữ nguyên
    else Khớp lập được
      Eng->>PG: Một transaction lệnh, trade, sổ cái, committed
      Eng->>Mem: Sửa sổ nhớ sau commit
      Eng-->>BE: Kết quả + EngineEvent
      BE-->>Khach: JSON lệnh / khớp
    end
  end
```

## 3. WebSocket đẩy sổ lệnh, lệnh và số dư

### Các bước

1. Sau khi tải trang, JS mở `ws://localhost:8888/ws`.
2. Client gửi bản tin subscribe: sổ lệnh, giao dịch, số dư, lệnh của user.
3. Backend gắn kết nối với broadcast nội bộ của engine.
4. Mỗi lần khớp, hủy lệnh hoặc đổi số dư, engine phát `EngineEvent`.
5. Handler WebSocket lọc sự kiện theo subscription và đẩy xuống đúng socket.
6. UI cập nhật order book, danh sách lệnh, số dư, chart trade.

### Giải thích

REST lấy ảnh chụp ban đầu. WebSocket giữ UI sống. Kết nối khách đi cổng `8888`, cùng process với REST. Cổng ops `8002` không phục vụ WebSocket khách.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant BE as exchange-backend
  participant Eng as Matching engine
  participant WS as Handler /ws

  Khach->>BE: WS ws://localhost:8888/ws
  Khach->>WS: Subscribe orderbook / trades / balances
  Eng->>WS: EngineEvent khớp hoặc hủy
  WS-->>Khach: Bản tin sổ lệnh / trade / số dư
  Khach->>Khach: Cập nhật UI
```

## 4. Đọc nến cho biểu đồ

### Các bước

1. TradingView datafeed trên frontend gọi API nến của backend.
2. Backend đọc OHLCV từ ClickHouse (`clickhouse:8123` trong mạng Docker).
3. ClickHouse trả nến đã lưu.
4. Backend trả JSON cho frontend.
5. Trade mới từ WebSocket được datafeed dùng để cập nhật nến đang chạy trên UI.

### Giải thích

ClickHouse là kho nến. Vòng `ingest` kéo giao dịch đã commit từ PostgreSQL theo `ingest_cursor`. Lỗi chèn thành cảnh báo, khớp trên PostgreSQL giữ nguyên. Số dư và trạng thái lệnh vẫn lấy từ Postgres. Host cũng mở `localhost:8123` và `localhost:9000` để debug, còn frontend chỉ nói chuyện với backend.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant FE as exchange-frontend
  participant BE as exchange-backend
  participant CH as exchange-clickhouse

  Khach->>FE: Mở chart
  FE->>BE: GET nến / POST /api/candles
  BE->>CH: Query OHLCV
  CH-->>BE: Các cây nến
  BE-->>FE: JSON nến
  FE-->>Khach: Vẽ chart
  BE-->>FE: WS trade mới
  FE-->>Khach: Cập nhật nến hiện tại
```

## 5. Nhân sự vào cổng vận hành

### Các bước

1. Nhân sự mở `http://127.0.0.1:3001`.
2. `exchange-frontend-admin` trả UI staff.
3. Form đăng nhập gọi `POST http://127.0.0.1:8002/ops/session`.
4. Gói tin vào host cổng `8002`, Docker chuyển vào `exchange-ops-proxy` cổng `18002`.
5. Socat chuyển tiếp sang `127.0.0.1:8002` trong network namespace của backend.
6. Router ops của backend xác thực nhân sự, tạo phiên staff, đọc/ghi Postgres.
7. Các màn KYC, rút, thị trường, giám sát tiếp tục gọi `/ops/*` trên cùng origin loopback.

### Giải thích

Cổng ops tách khỏi API khách. Sổ `vn` bắt `OPS_ADDR` là loopback. Proxy tồn tại để process backend vẫn bind `127.0.0.1:8002` bên trong container, trong khi host vẫn vào được qua mapping loopback. Phiên staff lưu `sessionStorage` khóa `ops.session`, tách với phiên khách.

```mermaid
sequenceDiagram
  actor Staff as Trình duyệt nhân sự
  participant Admin as exchange-frontend-admin
  participant Host as Host 127.0.0.1:8002
  participant Proxy as exchange-ops-proxy<br/>:18002
  participant BE as exchange-backend<br/>ops 127.0.0.1:8002
  participant PG as exchange-postgres

  Staff->>Admin: GET http://127.0.0.1:3001
  Admin-->>Staff: UI cổng vận hành
  Staff->>Host: POST /ops/session
  Host->>Proxy: map 8002 → 18002
  Proxy->>BE: TCP 127.0.0.1:8002
  BE->>PG: Kiểm nhân sự, ghi phiên staff
  BE-->>Proxy: Token staff
  Proxy-->>Host: Phản hồi
  Host-->>Staff: Phiên ops
  Staff->>Host: GET /ops/kyc/queue, /ops/withdrawals, ...
  Host->>Proxy: chuyển tiếp
  Proxy->>BE: /ops/*
  BE->>PG: Đọc hàng đợi vận hành
  BE-->>Staff: JSON ops
```

## 6. Khách tạo yêu cầu rút

### Các bước

1. Khách đã đăng nhập gửi `POST /api/withdrawals/preview` rồi `POST /api/withdrawals`.
2. Backend kiểm tra phiên chủ tài khoản, chính sách tài sản, hạn mức, thông tin người thụ hưởng khi bắt buộc.
3. Backend khóa số dư rút trên Postgres và tạo hàng yêu cầu.
4. Yêu cầu nóng có thể vào hàng chờ ký; yêu cầu ấm chờ hai nhân sự duyệt.
5. Backend trả trạng thái yêu cầu cho UI.
6. Signer và cụm MPC chưa được frontend gọi ở bước này.

### Giải thích

Biên đã chốt: backend khóa rút, signer ký, tiến trình phát sóng nằm ngoài API. Matching engine không tham gia rút. `custodyd` có trong image API. Compose sổ `vn` chạy nó. Overlay prod có Deployment cho binary đó.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant BE as exchange-backend
  participant PG as exchange-postgres

  Khach->>BE: POST /api/withdrawals/preview
  BE->>PG: Đọc số dư, policy tài sản
  BE-->>Khach: Phí, hạn mức, số nhận
  Khach->>BE: POST /api/withdrawals
  BE->>BE: Kiểm chủ tài khoản và cửa rút
  alt Từ chối
    BE-->>Khach: Lỗi, số dư giữ nguyên
  else Chấp nhận
    BE->>PG: Khóa số dư, tạo withdrawal
    BE-->>Khach: Yêu cầu đã nhận / chờ duyệt
  end
```

## 7. Nhân sự duyệt rút

### Các bước

1. Nhân sự mở màn rút trên cổng admin.
2. UI gọi `GET /ops/withdrawals` qua loopback `8002` và `ops-proxy`.
3. Backend đọc hàng chờ từ Postgres.
4. Người duyệt gửi `POST /ops/withdrawals/approve`.
5. Với tầng ấm, cần đủ hai nhân sự khác nhau.
6. Khi đủ điều kiện, hàng chuyển `approved`.
7. `exchange-signer` là process sẽ thấy hàng `approved` ở vòng sau.

### Giải thích

Cổng vận hành chỉ đổi trạng thái duyệt. Nó không ký, không giữ mảnh MPC, không gọi coordinator. Dual control nằm ở backend + Postgres trước khi signer được phép nhờ cụm.

```mermaid
sequenceDiagram
  actor Staff as Nhân sự
  participant Admin as exchange-frontend-admin
  participant Proxy as ops-proxy + backend ops
  participant PG as exchange-postgres
  participant Signer as exchange-signer

  Staff->>Admin: Mở /withdrawals
  Admin->>Proxy: GET /ops/withdrawals
  Proxy->>PG: Đọc hàng chờ
  PG-->>Staff: Danh sách yêu cầu
  Staff->>Proxy: POST /ops/withdrawals/approve
  Proxy->>PG: Ghi phiếu duyệt
  alt Chưa đủ hai người với lệnh ấm
    PG-->>Staff: Vẫn chờ duyệt
  else Đủ điều kiện
    PG->>PG: Trạng thái approved
    PG-->>Staff: Đã duyệt
    Note over Signer,PG: Signer đọc hàng approved ở luồng 8
  end
```

## 8. Signer nhờ cụm MPC ký

### Các bước

1. `exchange-signer` đọc Postgres, lấy yêu cầu `approved`.
2. Signer đọc token client từ volume `mpc_client` và điểm công khai từ `mpc_public`.
3. Signer gọi `http://mpc-coordinator:8090`.
4. Coordinator kiểm tra policy: sổ `vn`, tạm dừng, whitelist, trần, tạm dừng file.
5. Nếu policy cho phép, coordinator gọi ít nhất hai participant: `mpc-han`, `mpc-hcm`, `mpc-sgn`.
6. Mỗi participant dùng đúng một mảnh trên volume riêng, trả phần chữ ký.
7. Coordinator ghép chữ ký ngưỡng, ghi state/audit, trả chữ ký cho signer.
8. Signer ghi kết quả. Frontend, backend API và bot không thấy mảnh khóa.

### Giải thích

Ngưỡng là 2-of-3. Một participant chết vẫn ký được nếu còn hai. Dưới hai thì cụm trả không đủ, không có đường rơi về file khóa nóng. Coordinator không dựng lại secret. Policy local đang `paused = true`, nên trên máy này bước 4 dừng và không có chữ ký thật. Đó là trạng thái cố ý của compose local.

```mermaid
sequenceDiagram
  participant Signer as exchange-signer
  participant PG as exchange-postgres
  participant Coord as exchange-mpc-coordinator
  participant Han as exchange-mpc-han
  participant Hcm as exchange-mpc-hcm
  participant Sgn as exchange-mpc-sgn

  Signer->>PG: Đọc withdrawal approved
  Signer->>Coord: Yêu cầu ký + token client
  Coord->>Coord: Kiểm paused, whitelist, trần, venue
  alt Policy từ chối hoặc đang paused
    Coord-->>Signer: Từ chối, không có chữ ký
  else Policy cho phép
    Coord->>Han: Partial sign với mảnh 1
    Coord->>Hcm: Partial sign với mảnh 2
    Coord->>Sgn: Partial sign với mảnh 3
    Han-->>Coord: Phần chữ ký
    Hcm-->>Coord: Phần chữ ký
    Sgn-->>Coord: Phần chữ ký
    Coord->>Coord: Ghép khi đủ 2 phần
    Coord->>Coord: Ghi state và audit
    Coord-->>Signer: Chữ ký ngưỡng
    Signer->>PG: Ghi kết quả ký
  end
```

Sơ đồ đủ ba participant để thấy coordinator luôn nói được với cả cụm. Chữ ký chỉ cần hai phần hợp lệ.

## 9. Bot nhà cái lấy sổ ngoài rồi đặt lệnh

### Các bước

1. `exchange-bots` khởi động, đọc `apps/bots/config.toml`, lấy `EXCHANGE_URL=http://backend:8888` và `VENUE_ID`.
2. `VENUE_ID=vn` mà mục mirror trong config đang bật: process in `MIRROR_FORBIDDEN` rồi thoát. Chưa gọi API sàn, chưa mở socket ra ngoài.
3. `VENUE_ID=internal`: bot gọi `POST /api/info`, giữ các cặp quote `USDC`, bỏ `BP`.
4. Với mỗi cặp, `orderbook_mirror` mở `wss://api.hyperliquid.xyz/ws` và subscribe kênh `l2Book` của perpetual cùng ticker cơ sở (`BTC` cho `BTC/USDC`).
5. Mỗi bản tin thay ảnh bid/ask trong bộ nhớ bot. Cách `update_interval_ms` (2500), bot lấy `depth_levels` mức đầu mỗi phía, làm tròn giá theo tick, cắt khối lượng theo lot và trần quote, rồi đặt lệnh limit hoặc hủy mức không còn trên sổ ngoài.
6. `trade_mirror` mở socket riêng, subscribe kênh `trades` của cùng perpetual. Mỗi giao dịch (`px`, `sz`, phía `B` là mua, `A` là bán) thành một lệnh market trên sàn, giá bảo vệ theo `max_slippage_bps`.
7. Backend đưa lệnh vào cùng matching engine với lệnh khách, cửa `POST /api/trade`.
8. `lmsr` và `synthetic_trader` trên `BP/USDC` không đọc nguồn ngoài. LMSR tính giá từ công thức và `spread_bps` trong config. Trader giả chờ quote đó rồi mua hoặc bán ngẫu nhiên.

### Giải thích

Căn cứ giá và khối lượng của cặp spot USDC là sổ và giao dịch perpetual trên Hyperliquid, không phải sổ của sàn này. Client nối cứng `wss://api.hyperliquid.xyz/ws`. Mục `ws_url` trong `config.toml` không được đọc. Bot không publish cổng host. Mất stream thì nối lại sau 2 giây. Lệnh đi dưới `maker_bot` và `taker_bot`; cặp không phải BTC dùng `maker_<ticker>` và `taker_<ticker>`. Sổ `vn` không có đường này: config đang bật mirror nên cửa khởi động chặn trước socket.

```mermaid
sequenceDiagram
  participant HL as Hyperliquid<br/>wss://api.hyperliquid.xyz/ws
  participant Bots as exchange-bots
  participant BE as exchange-backend
  participant Eng as Matching engine
  participant PG as exchange-postgres

  alt VENUE_ID=vn và mirror đang bật
    Bots->>Bots: Thoát MIRROR_FORBIDDEN, không gọi API, không mở socket
  else Sổ nội bộ, cặp USDC tồn tại
    Bots->>BE: POST /api/info danh sách market
    Bots->>HL: Subscribe l2Book và trades của perpetual
    HL-->>Bots: Sổ L2 / từng giao dịch
    Note over Bots: Giá và khối lượng ngoài<br/>thành lệnh limit hoặc market
    Bots->>BE: POST /api/trade đặt hoặc hủy
    BE->>Eng: Lệnh bot
    Eng->>PG: Khóa số dư, khớp, ghi sổ
    BE-->>Bots: Kết quả lệnh
  end
```

## 10. Workload lấy secret từ Vault

### Các bước

1. `exchange-vault` khởi động, unseal bằng material trong `./data/vault`, ghi token workload vào `./data/vault/tokens`.
2. Healthcheck Vault đạt khi có file `ready` và `vault status` thành công.
3. Postgres đọc mật khẩu từ `./data/vault/pg_password`. ClickHouse đọc `./data/vault/clickhouse.env`.
4. Backend mount token chỉ đọc, gọi `http://vault:8200`, lấy secret DB và material PII/KMS tùy policy.
5. Signer mount cùng thư mục token, lấy credential role `signer` và nói chuyện Vault; không lấy path PII.
6. Process backend gọi `secrets::scrub` để xóa secret khỏi môi trường sau khi nạp.

### Giải thích

Vault local là giả lập file storage, một unseal key, TLS tắt. Workload không nhận root token hay unseal key. Máy host chỉ vào Vault qua `127.0.0.1:8200`. Postgres và ClickHouse đợi Vault healthy trước khi nhận traffic ứng dụng.

```mermaid
sequenceDiagram
  participant Vault as exchange-vault
  participant Disk as ./data/vault
  participant PG as exchange-postgres
  participant CH as exchange-clickhouse
  participant BE as exchange-backend
  participant Signer as exchange-signer

  Vault->>Disk: Unseal, ghi token, tạo file ready
  Vault-->>Vault: healthcheck ready + vault status
  PG->>Disk: Đọc pg_password
  CH->>Disk: Đọc clickhouse.env
  BE->>Disk: Đọc /vault/tokens
  BE->>Vault: Login / đọc secret theo policy backend
  Vault-->>BE: URL DB, material cần thiết
  BE->>PG: Kết nối
  BE->>CH: Kết nối
  Signer->>Disk: Đọc token signer
  Signer->>Vault: Secret role signer
  Signer->>PG: Kết nối bằng cred signer
```

## 11. Khách nộp hồ sơ định danh

### Các bước

1. Khách đã có phiên gửi `POST /api/kyc/documents`, rồi `POST /api/kyc/applications`, trên cổng `8888`.
2. Byte hồ sơ ghi vào `KYC_STORE` (`data/<stack>/kyc`). PostgreSQL giữ metadata, không giữ file.
3. Nhân sự đọc `GET /ops/kyc/queue` và quyết định bằng `POST /ops/kyc/decide` qua loopback `8002`.
4. Tài khoản chuyển trạng thái. Lệnh mới cần `approved`. Tài khoản `restricted` có cờ đóng thì chỉ được bán.

### Giải thích

Sổ `internal` không cài khóa PII. Route KYC trên sổ đó trả `KycDisabled`. Sổ `vn` bắt `KYC_STORE` và hai khóa PII khác nhau, lấy qua Vault lúc process lên. Cổng nhân sự không tải file hồ sơ về trình duyệt khách.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant BE as exchange-backend
  participant Disk as KYC_STORE
  participant PG as exchange-postgres
  actor Staff as Nhân sự
  participant Ops as ops qua loopback 8002

  Khach->>BE: POST /api/kyc/documents
  BE->>Disk: Ghi byte hồ sơ
  BE->>PG: Metadata
  Khach->>BE: POST /api/kyc/applications
  BE->>PG: Đơn in_review
  Staff->>Ops: GET /ops/kyc/queue
  Ops->>PG: Hàng chờ
  Staff->>Ops: POST /ops/kyc/decide
  Ops->>PG: approved hoặc từ chối
```

## 12. Cách đọc các sơ đồ cùng lúc

Ba mặt phẳng tách nhau:

1. **Mặt khách:** frontend `:3000` → backend `:8888` REST/WS → Postgres/ClickHouse.
2. **Mặt nhân sự:** admin `:3001` → loopback `:8002` → ops-proxy → router ops của backend → Postgres.
3. **Mặt ký:** signer → coordinator → hai hoặc ba participant. Mặt này không publish cổng host và không đi qua frontend.

Bot nằm trên mặt khách vì lệnh của nó đi API `:8888`. Trên sổ `internal` process còn mở WebSocket ra Hyperliquid; sổ và giao dịch perpetual đó là căn cứ lệnh. Sổ `vn` thoát `MIRROR_FORBIDDEN` trước khi mở socket đó. Vault nằm dưới cả ba mặt: mọi process cần secret đều đọc token local rồi hỏi Vault, không nhét mật khẩu dài hạn vào image. Nhìn chain và đọc sao kê VND không thuộc ba mặt này. `custodyd` và `fiatd` có trong image API. Compose chỉ chạy `custodyd`, trên sổ `vn`. Overlay prod có Deployment cho chúng.
