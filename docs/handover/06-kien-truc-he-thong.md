# 06. Kiến trúc hệ thống

| Trường    | Giá trị                                                                                                                                          |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| Mã        | HO-EX-ARC                                                                                                                                        |
| Phiên bản | 1.0                                                                                                                                              |
| Ngày      | 28/12/2026                                                                                                                                       |
| Đọc thêm  | [container local](../explain/01-kien-truc-container.md), [tiến trình](../explain/06-tien-trinh.md), [Kubernetes](../explain/07-kien-truc-k8s.md) |

Tài liệu này mô tả kiến trúc **đang lắp**. Mục “hiện trạng” cũ trong [docs/core/04](../core/04-kien-truc-he-thong.md) còn nói `user_address` không xác thực; mã hiện tại đã có phiên, sổ cái và cửa engine.

## 1. Nhìn tổng thể

```mermaid
flowchart TB
  subgraph Khach["Mặt khách"]
    FE["frontend :3000"]
    API["backend REST/WS :8888"]
    FE --> API
  end
  subgraph Staff["Mặt nhân sự"]
    AD["frontend_admin :3001"]
    OPS["ops loopback :8002"]
    AD --> OPS
  end
  subgraph Data["Dữ liệu một sổ"]
    PG["PostgreSQL"]
    CH["ClickHouse"]
    VA["Vault"]
  end
  subgraph Sign["Mặt ký — sổ vn"]
    SG["signer"]
    MP["MPC 2-of-3"]
    SG --> MP
  end
  API --> PG
  API --> CH
  API --> VA
  OPS --> PG
  SG --> PG
```

Ba mặt phẳng tách nhau:

1. Khách: frontend → REST/WS `:8888` → Postgres/ClickHouse.
2. Nhân sự: admin → loopback `:8002` → router ops → Postgres.
3. Ký: signer → coordinator → participant. Không đi qua frontend.

Bot nhà cái nằm trên mặt khách vì lệnh đi `:8888`.

## 2. Hai sổ

Cùng mã nguồn. Khác `VENUE_ID`, database, khóa, thư mục dữ liệu.

|                    | `internal`             | `vn`                     |
| ------------------ | ---------------------- | ------------------------ |
| Mục đích           | Phát triển, thử        | Sổ Việt Nam              |
| Cặp local          | `BTC/USDC`, `ETH/USDC` | `BTC/VND`, `BP/VND`      |
| KYC                | Tắt                    | Bật                      |
| Faucet             | Có, sau `test-tools`   | Không                    |
| MPC                | Không                  | Profile `mpc`            |
| Bot mirror         | Chạy trên USDC         | Thoát `MIRROR_FORBIDDEN` |
| Thị trường lúc tạo | `trading`              | `pending_notice`         |

Không có API chuyển số dư giữa hai sổ. Muốn chuyển tài sản, khách rút sổ nguồn và nạp sổ đích.

## 3. Thành phần

| Thành phần        | Trách nhiệm                                       | Không làm                     |
| ----------------- | ------------------------------------------------- | ----------------------------- |
| Frontend khách    | UI, passkey trình duyệt, gọi API                  | Giữ secret server, gọi `/ops` |
| Frontend admin    | UI nhân sự                                        | Gọi API khách                 |
| Backend vai `all` | REST, WS, engine, ops, ingest, bot khách          | Ký chain, nhìn block          |
| Matching engine   | Khớp giá–thời gian trên sổ nhớ                    | KYC, ngân hàng, chain         |
| Sổ cái            | Bút toán kép, hình chiếu số dư                    | Khớp lệnh                     |
| `custodyd`        | Đọc chain, ghi có nạp, phát tx đã ký, đối soát ví | Ký, khớp                      |
| `fiatd`           | Sao kê VND, khớp mã tham chiếu                    | Ký chain                      |
| Signer            | Lấy yêu cầu `approved`, nhờ MPC ký                | Phát sóng, giữ mảnh           |
| MPC               | Ký ngưỡng 2-of-3                                  | Giữ số dư                     |
| Vault             | Secret workload                                   | Nghiệp vụ lệnh                |
| ClickHouse        | Nến OHLCV                                         | Số dư                         |
| `apps/bots`       | Thanh khoản nhà cái trên sổ được phép             | Đọc hàng rút                  |

## 4. Vai process backend

Compose local chạy vai `all`. Overlay prod tách vai.

| Vai            | Việc                                                          |
| -------------- | ------------------------------------------------------------- |
| `all`          | Khách `:8888` gồm REST và `/ws`. Ops loopback. Engine, ingest |
| `edge-api`     | REST khách. Chuyển đặt/hủy tới sequencer                      |
| `edge-ws`      | Chỉ `/ws` và health. Pool đọc                                 |
| `sequencer`    | Khớp và commit. Cổng lệnh TLS                                 |
| `ops`          | Router ops                                                    |
| `strategy`     | Bot lưới và DCA của khách                                     |
| `surveillance` | Giám sát ngoài vòng khớp                                      |
| `ingest`       | Kéo giao dịch sang ClickHouse                                 |
| `promote`      | Tăng epoch sequencer, chạy một lần                            |

Chi tiết cổng: [tiến trình](../explain/06-tien-trinh.md). Scale: [docs/spec/12-scale-k8s.md](../spec/12-scale-k8s.md).

## 5. Luồng đặt lệnh

1. Client gửi `POST /api/trade` kèm phiên hoặc khóa API, kèm `command_id`.
2. HTTP từ chối đòn bẩy, `venue_id` lệch, `source` nếu không phải nhà cái.
3. Cửa trước nhật ký kiểm phiên, trạng thái tài khoản, thị trường, tick, lot, hạn mức, IP trên sổ `vn`.
4. Engine ghi `received` và commit. Sổ nhớ chưa đổi.
5. Engine lập khớp trên bản sao sổ nhớ.
6. Từ chối: ghi `rejected`, không bút toán.
7. Chấp nhận: một transaction ghi lệnh, trade, bút toán, hình chiếu, `committed`.
8. Sau commit mới sửa sổ nhớ, phát sự kiện, trả JSON.
9. Ingest kéo trade đã commit sang ClickHouse. Lỗi nến không hoàn tác khớp.

Khóa số dư là bút toán `client_available` → `client_locked` trong cùng transaction với phí.

## 6. Luồng rút

```text
API khóa số dư, tạo yêu cầu
  → nhân sự duyệt trên /ops
    → Postgres trạng thái approved
      → signer nhờ MPC
        → custodyd phát thân đã ký
```

Trên Compose local, mũi tên cuối chưa có process. Policy MPC local đang paused.

## 7. Nguyên tắc biên

- Một process, một sổ.
- Sổ cái là sự thật về số dư.
- ClickHouse là bản sao nến.
- File KYC không nằm trong Postgres.
- Khóa ví không nằm trong API.
- Frontend không proxy.
- Cổng ops không phục vụ WebSocket khách.

## 8. Công nghệ

| Lớp            | Công nghệ                            |
| -------------- | ------------------------------------ |
| API            | Rust, Axum, Tokio                    |
| Web            | Next.js, TypeScript, Bun             |
| Sổ lệnh / tiền | PostgreSQL, SQLx                     |
| Nến            | ClickHouse                           |
| Bí mật         | HashiCorp Vault                      |
| Hợp đồng       | utoipa OpenAPI, schemars JSON Schema |
| Đóng gói       | Docker, Compose, Kubernetes, Railway |
