# Kiến trúc và sơ đồ kết nối container

Tài liệu này mô tả stack local: từng container làm gì, chúng nối với nhau thế nào, và cổng nào lộ ra máy host.

Local có hai stack Docker riêng. Khác nhau về sổ, feature và dữ liệu nằm ở [hai sổ](04-hai-so.md). Hai stack không dùng chung Postgres, ClickHouse, Vault hay kho KYC, và dùng cùng cổng host nên mỗi lúc chỉ chạy một stack.

Sơ đồ và bảng ghi tên ngắn `exchange-<vai trò>`, đúng với giá trị mặc định của `STACK_NAME` khi không có env. Tên thật trên máy là `${STACK_NAME}-<vai trò>`: `exchange-vn-backend` hoặc `exchange-internal-backend`.

Chỉ `just compose-vn-up` truyền `--profile mpc`. Signer, `mpc-keygen`, ba participant và coordinator không có trên stack `internal`. `frontend` còn bắt file `apps/frontend/.env` trên máy host (`env_file` bắt buộc).

## 1. Nhóm trách nhiệm

| Nhóm               | Container                                                  | Việc                                                                        |
| ------------------ | ---------------------------------------------------------- | --------------------------------------------------------------------------- |
| Giao diện khách    | `exchange-frontend`                                        | Next.js giao dịch, gọi REST và WebSocket của backend                        |
| Giao diện nhân sự  | `exchange-frontend-admin`                                  | Cổng vận hành, gọi API ops trên loopback host                               |
| Nghiệp vụ          | `exchange-backend`                                         | Vai `all`: REST, WebSocket, matching engine, ops, khóa số dư rút, vòng nến  |
| Cổng ops           | `exchange-ops-proxy`                                       | `socat` đưa cổng ops của backend ra `127.0.0.1:8002` trên host              |
| Thanh khoản thử    | `exchange-bots`                                            | Bot nhà cái gọi API như một khách nội bộ                                    |
| Dữ liệu nghiệp vụ  | `exchange-postgres`                                        | Tài khoản, lệnh, sổ cái, KYC metadata                                       |
| Dữ liệu thị trường | `exchange-clickhouse`                                      | Nến OHLCV và thống kê                                                       |
| Bí mật             | `exchange-vault`                                           | Vault local: token workload, mật khẩu DB, transit                           |
| Ký rút             | `exchange-signer`                                          | Chỉ gửi yêu cầu `approved` sang coordinator                                 |
| Điều phối ký       | `exchange-mpc-coordinator`                                 | Policy, whitelist, trần, ghép chữ ký ngưỡng                                 |
| Mảnh khóa          | `exchange-mpc-han`, `exchange-mpc-hcm`, `exchange-mpc-sgn` | Mỗi process giữ một mảnh, ngưỡng 2-of-3                                     |
| Tạo khóa một lần   | `exchange-mpc-keygen`                                      | Chỉ profile `mpc`. Job chạy xong rồi thoát `0`, không còn trong `docker ps` |

## 2. Sơ đồ kiến trúc tổng thể

Khối bên trái là máy host. Khối giữa là mạng Docker `exchange-network`. Cụm MPC không publish cổng ra host.

```mermaid
flowchart LR
  subgraph Host["Máy host"]
    Khach["Trình duyệt khách<br/>localhost:3000"]
    Staff["Trình duyệt nhân sự<br/>127.0.0.1:3001"]
    Dev["Máy phát triển<br/>psql / clickhouse / vault CLI"]
  end

  subgraph Docker["Docker: exchange-network"]
    FE["exchange-frontend<br/>:3000"]
    Admin["exchange-frontend-admin<br/>:3001"]
    BE["exchange-backend<br/>API :8888<br/>ops 127.0.0.1:8002"]
    Proxy["exchange-ops-proxy<br/>socat :18002"]
    Bots["exchange-bots"]
    PG["exchange-postgres<br/>:5432"]
    CH["exchange-clickhouse<br/>:8123 / :9000"]
    Vault["exchange-vault<br/>:8200"]
    Signer["exchange-signer"]
    Coord["exchange-mpc-coordinator<br/>:8090"]
    Han["exchange-mpc-han<br/>:8091"]
    Hcm["exchange-mpc-hcm<br/>:8091"]
    Sgn["exchange-mpc-sgn<br/>:8091"]
  end

  Khach -->|"HTTP :3000"| FE
  Khach -->|"REST/WS localhost:8888"| BE
  Staff -->|"HTTP loopback :3001"| Admin
  Staff -->|"ops loopback :8002"| Proxy
  Proxy -->|"cùng network namespace backend<br/>18002 → 127.0.0.1:8002"| BE
  Admin -.->|"trình duyệt gọi ops, không gọi backend nội bộ"| Staff

  FE -.->|"chỉ phục vụ HTML/JS"| Khach
  Bots -->|"http://backend:8888"| BE

  BE -->|"SQL"| PG
  BE -->|"HTTP nến"| CH
  BE -->|"đọc token / transit"| Vault
  Signer -->|"SQL yêu cầu rút"| PG
  Signer -->|"token workload"| Vault
  Signer -->|"MPC_COORDINATOR_URL"| Coord
  Coord --> Han
  Coord --> Hcm
  Coord --> Sgn

  Dev -->|"localhost:5433"| PG
  Dev -->|"localhost:8123 / 9000"| CH
  Dev -->|"127.0.0.1:8200"| Vault
```

Giải thích sơ đồ:

1. Trình duyệt khách tải UI từ `exchange-frontend`, rồi tự gọi backend trên `localhost:8888`. Frontend không proxy API.
2. Trình duyệt nhân sự tải UI từ `exchange-frontend-admin`. Các lệnh ops đi thẳng tới `http://127.0.0.1:8002`.
3. `exchange-ops-proxy` dùng `network_mode: service:backend`, nên nó nhìn thấy loopback của backend. Host map `8002 → 18002`; socat chuyển `18002` sang `127.0.0.1:8002` bên trong backend.
4. Bot, signer, coordinator và participant nói chuyện bằng tên DNS Docker (`backend`, `postgres`, `vault`, `mpc-coordinator`, `mpc-han`…).
5. Cụm MPC cố ý không có `ports:` trong compose. Máy host không gọi thẳng coordinator hay participant.

## 3. Cổng host và cổng nội bộ

| Container                                 | Cổng host                      | Cổng trong container                   | Ai được gọi                                      |
| ----------------------------------------- | ------------------------------ | -------------------------------------- | ------------------------------------------------ |
| `exchange-frontend`                       | `0.0.0.0:3000`                 | `3000`                                 | Trình duyệt khách                                |
| `exchange-frontend-admin`                 | `127.0.0.1:3001`               | `3001`                                 | Trình duyệt nhân sự trên máy này                 |
| `exchange-backend`                        | `0.0.0.0:8888`                 | `8888`                                 | Frontend, bot, curl, SDK                         |
| `exchange-backend` + `exchange-ops-proxy` | `127.0.0.1:8002`               | backend `8002`, proxy `18002`          | Cổng ops                                         |
| `exchange-postgres`                       | `0.0.0.0:5433`                 | `5432`                                 | Backend, signer, máy phát triển                  |
| `exchange-clickhouse`                     | `0.0.0.0:8123`, `0.0.0.0:9000` | `8123` HTTP, `9000` native             | Backend, máy phát triển                          |
| `exchange-vault`                          | `127.0.0.1:8200`               | `8200`                                 | Máy phát triển; workload gọi `http://vault:8200` |
| `exchange-bots`                           | không publish                  | —                                      | Chỉ ra ngoài qua backend                         |
| `exchange-backend`                        | không publish                  | `127.0.0.1:9090`                       | Metric của process. Compose không map cổng này   |
| `exchange-signer`                         | không publish                  | —                                      | Postgres, Vault, coordinator                     |
| `exchange-mpc-*`                          | không publish                  | coordinator `8090`, participant `8091` | Chỉ trong `exchange-network`                     |

`9009/tcp` trên ClickHouse là cổng nội bộ của image; compose không map cổng đó ra host.

## 4. Mạng, volume và bí mật

```mermaid
flowchart TB
  subgraph Net["exchange-network"]
    direction LR
    Vault
    PG
    CH
    BE
    FE
    Admin
    Bots
    Signer
    Coord
    P1["mpc-han"]
    P2["mpc-hcm"]
    P3["mpc-sgn"]
  end

  Proxy["ops-proxy<br/>network_mode = service:backend"] --- BE

  subgraph HostFiles["File trên host"]
    KYC["./data/kyc"]
    Tokens["./data/vault/tokens"]
    VaultData["./data/vault"]
    PgPass["./data/vault/pg_password"]
    ChEnv["./data/vault/clickhouse.env"]
    Policy["./deploy/mpc/policy.toml"]
    White["./deploy/mpc/whitelist"]
    Cfg["./apps/backend/config.vn.toml"]
  end

  subgraph Volumes["Named volumes"]
    PgVol["postgres_data"]
    ChVol["clickhouse_data"]
    Share1["mpc_share_han"]
    Share2["mpc_share_hcm"]
    Share3["mpc_share_sgn"]
    Pub["mpc_public"]
    Client["mpc_client"]
    Peer["mpc_peer"]
    State["mpc_state"]
  end

  Vault --- VaultData
  PG --- PgVol
  PG --- PgPass
  CH --- ChVol
  CH --- ChEnv
  BE --- KYC
  BE --- Tokens
  BE --- Cfg
  Signer --- Tokens
  Signer --- Pub
  Signer --- Client
  Coord --- Pub
  Coord --- Client
  Coord --- Peer
  Coord --- State
  Coord --- Policy
  Coord --- White
  P1 --- Share1
  P2 --- Share2
  P3 --- Share3
  P1 --- Pub
  P2 --- Pub
  P3 --- Pub
  P1 --- Peer
  P2 --- Peer
  P3 --- Peer
```

Giải thích:

1. `ops-proxy` không nằm trên `exchange-network` riêng. Nó chia sẻ network namespace với backend, nên cổng host của ops được khai báo trên service `backend`.
2. Unseal Vault nằm trong `./data/vault`. Backend và signer chỉ mount `./data/vault/tokens`, không mount thư mục unseal.
3. Mỗi participant chỉ mount volume mảnh của mình, chế độ đọc. Coordinator không mount mảnh.
4. Policy local đang `paused = true`, trần `1` atom, whitelist rỗng. Cụm trả lời health và từ chối ký thật.

## 5. Thứ tự phụ thuộc khi khởi động

```mermaid
flowchart TD
  Vault["vault healthy"] --> PG["postgres healthy"]
  Vault --> CH["clickhouse healthy"]
  PG --> BE["backend healthy"]
  CH --> BE
  Vault --> BE
  BE --> FE["frontend"]
  BE --> Admin["frontend-admin"]
  BE --> Bots["bots"]
  BE --> Proxy["ops-proxy"]

  Keygen["mpc-keygen completed"] --> Han["mpc-han healthy"]
  Keygen --> Hcm["mpc-hcm healthy"]
  Keygen --> Sgn["mpc-sgn healthy"]
  Han --> Coord["mpc-coordinator healthy"]
  Hcm --> Coord
  Sgn --> Coord
  Vault --> Signer["signer"]
  PG --> Signer
  Coord --> Signer
```

Giải thích:

1. Vault lên trước vì Postgres đọc mật khẩu từ file do Vault/entrypoint ghi, và backend lấy secret qua token trong `VAULT_TOKEN_DIR`.
2. Backend đợi ba healthcheck: Vault, Postgres, ClickHouse. Frontend và admin chỉ đợi backend started. Bot đợi backend healthy.
3. Profile `mpc` chạy `mpc-keygen` một lần. Ba participant đợi job đó thành công. Coordinator đợi ba participant healthy. Signer đợi Vault, Postgres và coordinator.

## 6. Biên trách nhiệm

| Container                  | Được làm                                       | Việc ngoài biên                                  |
| -------------------------- | ---------------------------------------------- | ------------------------------------------------ |
| `exchange-frontend`        | UI khách, gọi API/WS công khai                 | Gọi ops, gọi MPC, giữ khóa ký rút                |
| `exchange-frontend-admin`  | UI nhân sự, gọi `/ops/*` trên loopback         | Dùng phiên khách, gọi coordinator                |
| `exchange-backend`         | Nhận lệnh, khớp, khóa số dư rút, phục vụ ops   | Ký giao dịch chain, giữ mảnh MPC                 |
| `exchange-ops-proxy`       | Chuyển TCP ops                                 | Hiểu nghiệp vụ                                   |
| `exchange-bots`            | Đặt/hủy lệnh qua API                           | Đi tắt vào bộ nhớ sổ lệnh                        |
| `exchange-postgres`        | Nguồn sự thật số dư và lệnh                    | Nến                                              |
| `exchange-clickhouse`      | Nến và thống kê                                | Số dư, phục hồi lệnh                             |
| `exchange-vault`           | Cấp secret cho workload                        | Logic sàn                                        |
| `exchange-signer`          | Lấy yêu cầu `approved`, nhờ coordinator ký     | Giữ mảnh, gọi participant, phát chain            |
| `exchange-mpc-coordinator` | Kiểm policy, điều phối 2-of-3, ghi state/audit | Dựng lại secret, tin lời signer mà bỏ qua policy |
| Participant                | Giữ một mảnh, trả phần chữ ký                  | Nắm đủ khóa, publish cổng ra host                |

Matching engine nằm trong process `exchange-backend`. Engine không gọi cụm MPC.

## 7. Container Docker không thuộc sàn

`buildx_buildkit_netbuilder0` chạy `buildkitd`. Docker dùng process này khi build image (`docker compose build`, Buildx). Nó không nối `exchange-network` và không phục vụ giao dịch.

## 8. Việc Compose cố định, không phải trạng thái một lần `docker ps`

- Stack `vn` dùng project `exchange-vn` và `data/vn`. Stack `internal` dùng `exchange-internal` và `data/internal`.
- Container backend chạy `backend` không đối số, tức vai `all`. Image còn `init_exchange`, `vault_token_renewer`, `custodyd` và `fiatd`. Trong số đó Compose chỉ chạy `custodyd`, trên sổ `vn`. `just db-*` gọi `init_exchange` trên máy host. Job lab gọi bản trong image.
- Backend stack `vn` nạp `config.vn.toml`: `BTC/VND` và `ETH/VND`. Thị trường mới ở `pending_notice`.
- Trên stack `vn`, `bots` nhận `VENUE_ID=vn`. Config đang bật mirror, LMSR và trader giả, nên process in `MIRROR_FORBIDDEN` rồi thoát, trước khi gọi API. Overlay đặt `restart: "no"` để lần thoát đó không bị kéo lên lại.
- `mpc-keygen` là job một lần. Participant và coordinator chỉ healthy sau khi job đó thoát `0` và đã ghi mảnh. Lần `up` sau không chạy lại keygen nếu container đã hoàn thành.
- File `deploy/mpc/policy.toml` trong repo đang `paused = true`. Luồng ký trong [các luồng chính](02-luong-chinh.md) là đường đi của mã. Coordinator local từ chối ký cho đến khi file policy đó đổi.
