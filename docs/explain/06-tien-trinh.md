# Tiến trình

Compose local chạy hầu hết việc khách và nhân sự trong một process `backend` vai `all`. Ký rút là image khác. Nhìn chain, đọc sao kê và gia hạn token Vault là các binary có trong image API. Compose không khởi động chúng. Overlay `deploy/k8s/vn/overlays/prod` mới có Deployment cho từng vai và cho ba daemon đó. Sơ đồ pod nằm ở [kiến trúc Kubernetes](07-kien-truc-k8s.md).

## 1. Cái Compose đang chạy

| Process                                                      | Image                                | Khi nào có                                                         |
| ------------------------------------------------------------ | ------------------------------------ | ------------------------------------------------------------------ |
| `backend`                                                    | `apps/backend/Dockerfile`            | Cả hai stack. Lệnh là `backend` không đối số, vai `all`            |
| `ops-proxy`                                                  | `alpine/socat`                       | Cả hai. Chung network namespace với backend                        |
| `frontend`, `frontend-admin`                                 | Dockerfile từng app                  | Cả hai                                                             |
| `bots`                                                       | `apps/bots/Dockerfile`               | Cả hai. Trên `vn` thoát `MIRROR_FORBIDDEN`                         |
| `postgres`, `clickhouse`, `vault`                            | Image upstream                       | Cả hai                                                             |
| `mpc-keygen`                                                 | `apps/backend/Dockerfile.mpc`        | Chỉ `just compose-vn-up`. Chạy một lần, `restart: "no"`, thoát `0` |
| `mpc-han`, `mpc-hcm`, `mpc-sgn`, `mpc-coordinator`, `signer` | Cùng image MPC, feature `hot-signer` | Chỉ stack `vn`                                                     |

Image API chứa `backend`, `init_exchange`, `vault_token_renewer`, `custodyd`, `fiatd`. Image đó không bật `hot-signer`. Image MPC không phải process nhận lệnh. Thứ tự phụ thuộc và cổng nằm ở [kiến trúc container](01-kien-truc-container.md).

`init_exchange` có trong image API để nạp token và thị trường từ file config của đúng sổ. Không phải daemon. Lab Kubernetes gọi nó bằng Job.

Mọi vai của `backend`, kể cả `all`, mở metric ở `METRICS_ADDR`, mặc định `127.0.0.1:9090`. Compose không publish cổng đó. Overlay prod đặt `0.0.0.0:9090`.

## 2. Vai của binary `backend`

`process::run` đọc đối số đầu. Lab `deploy/k8s/vn` và `deploy/k8s/internal` cũng không truyền đối số. Overlay prod đặt `SCALE_OVERLAY=prod` và truyền vai.

| Vai            | Lắng nghe                                                                     | Việc                                                                                                          |
| -------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `all`          | Khách `8888` gồm REST và `/ws`. Ops `127.0.0.1:8002`                          | Engine, bot khách, giám sát trên sổ đã niêm, vòng ingest                                                      |
| `edge-api`     | Khách `8888` chỉ REST. Cửa strategy `0.0.0.0:9102`                            | Xác thực, đọc, chuyển đặt và hủy tới `SEQUENCER_URL`. Hết 2 giây chưa có kết cục đã lưu thì `OUTCOME_UNKNOWN` |
| `edge-ws`      | Khách `8888` chỉ `/ws` và `/api/health`. `POST /internal/drain` trên loopback | Chỉ pool đọc `replica_reader`. Không chạy migration, không nối ClickHouse                                     |
| `sequencer`    | Sẵn sàng `0.0.0.0:9100`. Cổng lệnh TLS `0.0.0.0:9101`                         | Khớp và commit. Thiếu chứng chỉ TLS thì thoát trước khi nhận lệnh. Chỉ nhận `spiffe://<sổ>/sa/edge-api`       |
| `ops`          | `OPS_ADDR`                                                                    | Router ops. Trên overlay prod, địa chỉ này không phải loopback và khác cổng khách                             |
| `strategy`     | không                                                                         | Bot lưới và DCA. Lệnh đi `EDGE_DOOR_URL`, mặc định `http://edge-api:9102/internal/strategy/commands`          |
| `surveillance` | không                                                                         | Đọc bus và sổ công khai, ngoài vòng khớp                                                                      |
| `ingest`       | không                                                                         | Một vòng kéo nến. Khóa advisory để chỉ một process giữ con trỏ                                                |
| `promote`      | không                                                                         | Một lần. Cần `PROMOTE_HOLDER` và `PROMOTE_SEEN`, tăng epoch rồi thoát                                         |

Không có `NATS_URL` thì sự kiện chỉ đi broadcast trong process. Có biến đó thì process gửi `PUB` và `SUB` NATS thô. Phát bus lỗi không hoàn tác commit.

## 3. Daemon có trong image, không có service Compose

| Binary                | Việc                                                                             | Không làm                                      |
| --------------------- | -------------------------------------------------------------------------------- | ---------------------------------------------- |
| `custodyd`            | Đọc khối, ghi có nạp, phát thân giao dịch đã ký, đối soát ví                     | Ký, khớp lệnh                                  |
| `fiatd`               | Đọc sao kê, khớp mã tham chiếu VND, đối soát tiền đồng                           | Ký chain. Thoát nếu không phải sổ `vn`         |
| `vault_token_renewer` | Trên Kubernetes, đăng nhập Vault bằng ServiceAccount và gia hạn token dùng chung | Giữ unseal. Compose local không gọi binary này |

`custodyd` chọn adapter theo họ chain khai trên chính sách của từng token (`sim`, `bitcoin`, `evm`) và đọc RPC của từng nguồn. Token `sim` trên build không feature dùng nguồn `Unconfigured`. `CUSTODY_CHAIN=sim` ép chain sim cho mọi token và chỉ nhận khi build có `test-tools`. `fiatd` trong mã đang đọc feed `Scripted`.

Compose sổ `vn` chạy `custodyd`; `just compose-vn-chains` thêm node thử Bitcoin regtest và EVM. Compose không chạy `fiatd`, nên luồng tiền VND trên stack local dừng ở hàng PostgreSQL do API tạo. Overlay prod có Deployment cho cả hai.

Metric của chúng, khi được chạy, bind loopback: `custodyd` cổng `9091`, `fiatd` cổng `9092`.

## 4. Ba việc của một lần rút

```mermaid
flowchart LR
  API["backend<br/>khóa số dư, tạo yêu cầu"] --> Staff["/ops duyệt"]
  Staff --> PG["PostgreSQL trạng thái approved"]
  PG --> Signer["signer nhờ cụm MPC"]
  Signer --> Chain["custodyd phát thân đã ký"]
```

API không ký. Signer không phát sóng. `custodyd` không giữ mảnh. Trên Compose local, mũi tên cuối chỉ có process ở sổ `vn`.

## 5. Binary một lần

Các file trong `apps/backend/src/bin/` còn lại là công cụ, không phải service:

| Nhóm                                   | Binary                                                                                                                                                                                                                            |
| -------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Sinh schema                            | `generate_openapi`, `generate_websocket_schema`                                                                                                                                                                                   |
| Việc vận hành cũng có trên HTTP `/ops` | `kyc_decide`, `kyc_view`, `withdrawal_approve`, `withdrawal_rebroadcast`, `halt_clear`, `fiat_release`, `fee_schedule_insert`, `asset_policy_insert`, `price_mark_insert`, `fx_rate_insert`, `address_screen`, `screening_record` |
| Gói xuất                               | `procedures_check`, `regulatory_report_build`, `retention_export`, `licensing_pack`                                                                                                                                               |
| Chỉ test                               | `fault_child`, cần feature `test-tools`                                                                                                                                                                                           |

Cổng nhân sự gọi router ops trong process backend. Binary cùng tên là đường tay cho script và kiểm thử, không phải process thứ hai đang listen trong Compose.

## 6. Bot nào là bot nào

`apps/bots` là thanh khoản của sổ: phản chiếu sổ, LMSR, trader giả trên cặp USDC. Process đó chỉ chạy thật trên sổ `internal`.

Bot lưới và DCA của khách nằm trong `apps/backend/src/strategy` và API `/api/bots`. Chúng đặt lệnh bằng tài khoản khách, cùng cửa với lệnh tay. Chúng không nằm trong container `exchange-*-bots`.
