# Tiến trình

Hầu hết việc khách và nhân sự nằm trong một process `backend`. Ký rút là image khác. Nhìn chain và đọc sao kê ngân hàng là hai binary có mã nguồn, chưa có service trong Compose và chưa được copy vào image API.

## 1. Cái Compose đang chạy

| Process | Image | Khi nào có |
| --- | --- | --- |
| `backend` | `apps/backend/Dockerfile` | Cả hai stack. Image chỉ chứa `backend` và `init_exchange` |
| `ops-proxy` | `alpine/socat` | Cả hai. Chung network namespace với backend |
| `frontend`, `frontend-admin` | Dockerfile từng app | Cả hai |
| `bots` | `apps/bots/Dockerfile` | Cả hai. Trên `vn` đứng idle |
| `postgres`, `clickhouse`, `vault` | Image upstream | Cả hai |
| `mpc-keygen` | `apps/backend/Dockerfile.mpc` | Chỉ `just compose-vn-up`. Chạy một lần, `restart: "no"`, thoát `0` |
| `mpc-han`, `mpc-hcm`, `mpc-sgn`, `mpc-coordinator`, `signer` | Cùng image MPC, feature `hot-signer` | Chỉ stack `vn` |

Image API không bật `hot-signer`. Image MPC không phải process nhận lệnh. Thứ tự phụ thuộc và cổng nằm ở [kiến trúc container](01-kien-truc-container.md).

`init_exchange` có trong image API để nạp token và thị trường từ file config của đúng sổ. Không phải daemon.

## 2. Daemon có mã, chưa có container

| Binary | Việc | Không làm |
| --- | --- | --- |
| `custodyd` | Đọc khối, ghi có nạp, phát thân giao dịch đã ký, đối soát ví | Ký, khớp lệnh |
| `fiatd` | Đọc sao kê, khớp mã tham chiếu VND, đối soát tiền đồng | Ký chain. Thoát nếu không phải sổ `vn` |

`custodyd` nhận `CUSTODY_CHAIN=sim` chỉ khi build có `test-tools`. Build không feature mà không có adapter chain thì dùng nguồn `Unconfigured`. `fiatd` trong mã đang đọc feed `Scripted`.

Vì hai process này không có trong Compose, luồng nạp on-chain và luồng tiền VND dừng ở hàng PostgreSQL do API tạo. Không có vòng quan sát chain hay sao kê trên stack local trừ khi ai đó chạy binary riêng.

Metric của chúng, khi được chạy, bind loopback: `custodyd` cổng `9091`, `fiatd` cổng `9092`.

## 3. Ba việc của một lần rút

```mermaid
flowchart LR
  API["backend<br/>khóa số dư, tạo yêu cầu"] --> Staff["/ops duyệt"]
  Staff --> PG["PostgreSQL trạng thái approved"]
  PG --> Signer["signer nhờ cụm MPC"]
  Signer --> Chain["custodyd phát thân đã ký"]
```

API không ký. Signer không phát sóng. `custodyd` không giữ mảnh. Trên Compose local, mũi tên cuối chưa có process.

## 4. Binary một lần

Các file trong `apps/backend/src/bin/` còn lại là công cụ, không phải service:

| Nhóm | Binary |
| --- | --- |
| Sinh schema | `generate_openapi`, `generate_websocket_schema` |
| Việc vận hành cũng có trên HTTP `/ops` | `kyc_decide`, `kyc_view`, `withdrawal_approve`, `withdrawal_rebroadcast`, `halt_clear`, `fiat_release`, `fee_schedule_insert`, `asset_policy_insert`, `price_mark_insert`, `fx_rate_insert`, `address_screen`, `screening_record` |
| Gói xuất | `procedures_check`, `regulatory_report_build`, `retention_export`, `licensing_pack` |
| Chỉ test | `fault_child`, cần feature `test-tools` |

Cổng nhân sự gọi router ops trong process backend. Binary cùng tên là đường tay cho script và kiểm thử, không phải process thứ hai đang listen trong Compose.

## 5. Bot nào là bot nào

`apps/bots` là thanh khoản của sổ: phản chiếu sổ, LMSR, trader giả trên cặp USDC. Process đó chỉ chạy thật trên sổ `internal`.

Bot lưới và DCA của khách nằm trong `apps/backend/src/strategy` và API `/api/bots`. Chúng đặt lệnh bằng tài khoản khách, cùng cửa với lệnh tay. Chúng không nằm trong container `exchange-*-bots`.
