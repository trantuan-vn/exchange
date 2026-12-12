# Các luồng chính

Mỗi mục gồm: danh sách bước, giải thích, rồi sơ đồ Mermaid. Các luồng bám container đang chạy trên stack local.

Mục lục:

1. [Khách mở sàn và đăng nhập passkey](#1-khách-mở-sàn-và-đăng-nhập-passkey)
2. [Đặt lệnh và khớp](#2-đặt-lệnh-và-khớp)
3. [WebSocket đẩy sổ lệnh, lệnh và số dư](#3-websocket-đẩy-sổ-lệnh-lệnh-và-số-dư)
4. [Đọc nến cho biểu đồ](#4-đọc-nến-cho-biểu-đồ)
5. [Nhân sự vào cổng vận hành](#5-nhân-sự-vào-cổng-vận-hành)
6. [Khách tạo yêu cầu rút](#6-khách-tạo-yêu-cầu-rút)
7. [Nhân sự duyệt rút](#7-nhân-sự-duyệt-rút)
8. [Signer nhờ cụm MPC ký](#8-signer-nhờ-cụm-mpc-ký)
9. [Bot nhà cái gọi API](#9-bot-nhà-cái-gọi-api)
10. [Workload lấy secret từ Vault](#10-workload-lấy-secret-từ-vault)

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
2. Cổng vào kiểm tra phiên, trạng thái tài khoản, thị trường, tick, lot, hạn mức.
3. Backend đưa lệnh vào hàng của matching engine trong cùng process.
4. Engine khóa số dư trên Postgres, ghi lệnh, khớp trên sổ nhớ.
5. Engine ghi giao dịch, phí và cập nhật số dư trên Postgres.
6. Backend trả kết quả REST cho UI.
7. Sự kiện khớp được phát nội bộ để WebSocket và bộ đệm sổ lệnh dùng tiếp.

### Giải thích

Trên stack local, backend là sổ `vn`: cặp đang cấu hình là `BTC/VND` và `BP/VND`. Engine chạy một luồng trong `exchange-backend`. ClickHouse không tham gia bước khớp. Bot nhà cái cũng đi đúng cửa `POST /api/trade`, không có socket riêng vào engine.

```mermaid
sequenceDiagram
  actor Khach as Trình duyệt khách
  participant BE as exchange-backend
  participant Eng as Matching engine<br/>trong backend
  participant PG as exchange-postgres

  Khach->>BE: POST /api/trade
  BE->>BE: Kiểm phiên, tick, lot, hạn mức
  alt Cổng vào từ chối
    BE-->>Khach: Lỗi, không ghi lệnh
  else Cổng vào chấp nhận
    BE->>Eng: EngineRequest đặt lệnh
    Eng->>PG: Khóa số dư, ghi lệnh
    Eng->>Eng: Khớp trên sổ nhớ
    Eng->>PG: Ghi trade, phí, số dư
    Eng-->>BE: Kết quả + EngineEvent
    BE-->>Khach: JSON lệnh / khớp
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

ClickHouse là kho nến và thống kê. Số dư và trạng thái lệnh vẫn lấy từ Postgres. Host cũng mở `localhost:8123` và `localhost:9000` để debug, còn frontend chỉ nói chuyện với backend.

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

Biên đã chốt: backend khóa rút, signer ký, tiến trình phát sóng nằm ngoài API. Matching engine không tham gia rút. Trên compose hiện tại chưa có container `custodyd`; việc quan sát chain và phát giao dịch thuộc binary đó khi được chạy riêng.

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

## 9. Bot nhà cái gọi API

### Các bước

1. `exchange-bots` khởi động, đọc `apps/bots/config.toml`, lấy `EXCHANGE_URL=http://backend:8888`.
2. Bot mirror sổ `BTC/USDC` hỏi backend xem market có tồn tại không.
3. Nếu market có, bot đặt/hủy lệnh qua REST như một user nội bộ (`maker_bot`, `taker_bot`, …).
4. Backend đưa lệnh bot vào cùng matching engine với lệnh khách.
5. Bot LMSR và synthetic trader cho `BP/USDC` cũng đi cửa API đó.

### Giải thích

Bot không mở cổng host. Nó chỉ là client HTTP trong `exchange-network`. Trên stack local hiện tại backend chạy sổ `vn` (`BTC/VND`, `BP/VND`). `exchange-bots` đọc `VENUE_ID=vn`, không khởi động bot `BTC/USDC` / `BP/USDC`, và giữ process idle. Luồng đặt lệnh ở sơ đồ dưới là đường thiết kế khi bot được phép chạy trên sổ nội bộ.

```mermaid
sequenceDiagram
  participant Bots as exchange-bots
  participant BE as exchange-backend
  participant Eng as Matching engine
  participant PG as exchange-postgres

  Bots->>BE: HTTP http://backend:8888
  alt VENUE_ID=vn
    Bots->>Bots: Không khởi động bot USDC, giữ process idle
  else Sổ nội bộ và market tồn tại
    Bots->>BE: Đọc market / orderbook
    Bots->>BE: POST /api/trade đặt hoặc hủy
    BE->>Eng: Lệnh house bot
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

## 11. Cách đọc các sơ đồ cùng lúc

Ba mặt phẳng tách nhau:

1. **Mặt khách:** frontend `:3000` → backend `:8888` REST/WS → Postgres/ClickHouse.
2. **Mặt nhân sự:** admin `:3001` → loopback `:8002` → ops-proxy → router ops của backend → Postgres.
3. **Mặt ký:** signer → coordinator → hai hoặc ba participant. Mặt này không publish cổng host và không đi qua frontend.

Bot nằm trên mặt khách vì nó chỉ là một client API. Vault nằm dưới cả ba mặt: mọi process cần secret đều đọc token local rồi hỏi Vault, không nhét mật khẩu dài hạn vào image.
