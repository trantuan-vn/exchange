# Trần một process — S1

Ngày đo: 13 tháng 12 năm 2026.

Một process `backend`, bản release (rustc 1.90.0, thin LTO), Postgres và ClickHouse chạy trong Docker qua testcontainers. Máy lập trình, macOS. Tệp này không ghi chuỗi kết nối, token, hay khóa.

Bản đo ghi trần hiện tại để các bước sau so. Cổng mục 18 (50.000 socket, 5.000 yêu cầu đọc mỗi giây, 500 lệnh mỗi giây, p99 đặt hoặc hủy 50 ms) chạy trên cụm trong vùng của sổ. Lần này là một process trên Docker.

Lệnh chạy, test bị `ignore` nên không nằm trong `just test`:

```bash
RUSTUP_TOOLCHAIN=1.90.0 cargo test -p backend --test scale_s1_measure --release -- --ignored --nocapture
```

JSON thô nằm ở `target/scale-s1.json`, trong thư mục build.

## Tải

- Đọc: 16 worker trong 5 giây. Xen kẽ `GET /api/health`, `GET /api/venue`, `GET /api/fees`, và `POST /api/info` với `market_details` của một thị trường.
- Lệnh: 4 worker trong 5 giây, một thị trường BTC/USDC. Mỗi vòng một `place_order` limit rồi `cancel_order`. Mỗi lệnh thành công tính một lần.
- Socket: các bước 200, 800, 2000. Mỗi socket xác thực, subscribe sổ lệnh công khai của thị trường và kênh `user_orders`. Nửa ghi được giữ để kết nối không đóng. Harness dừng ở bước cuối.

## Số

| Trục       |    Thành công |       Lỗi | Thời gian |          Thông lượng |     p99 |
| ---------- | ------------: | --------: | --------: | -------------------: | ------: |
| Đọc        |        12.629 |         0 |    5,02 s | 2.515,8 yêu cầu/giây | 29,2 ms |
| Đặt và hủy |           138 |         0 |    5,26 s |       26,2 lệnh/giây |  379 ms |
| WebSocket  | 2.000 đang mở | 0 lỗi nối |         — |  dừng tại bước 2.000 |       — |

Socket: `failed_at` rỗng, `held_without_failure` đúng, `stopped_at` là 2.000. Harness dừng tại 2.000 kết nối và chưa gặp lỗi nối, nên điểm gãy chưa được đo. Cổng 50.000 socket là bài trên cụm trong vùng.

Ngân sách mục 3 cho mốc 1 triệu, đo trên cụm: 5.000 yêu cầu đọc mỗi giây, 500 lệnh mỗi giây bền, p99 đặt hoặc hủy 50 ms, 50.000 socket. Trần một process lần này: 2.515,8 yêu cầu đọc mỗi giây, 26,2 lệnh mỗi giây, p99 lệnh 379 ms, 2.000 socket giữ được trong harness.
