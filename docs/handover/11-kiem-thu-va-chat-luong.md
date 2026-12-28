# 11. Kiểm thử và chất lượng

| Trường    | Giá trị                                              |
| --------- | ---------------------------------------------------- |
| Mã        | HO-EX-QA                                             |
| Phiên bản | 1.0                                                  |
| Ngày      | 28/12/2026                                           |
| Đọc thêm  | [kế hoạch kiểm thử](../core/11-ke-hoach-kiem-thu.md) |

Mục tiêu kiểm thử: tiền không lệch vì làm tròn, sổ lệnh sống sau khi process chết, một khách không đọc được dữ liệu khách khác, hai sổ không lẫn.

## 1. Lệnh

```bash
just test        # cargo test --workspace
just fmt
just lint
just types       # sau khi đổi hợp đồng
```

Backend:

```bash
cargo test -p backend --features test-tools
cargo test -p backend
```

Integration test cần Postgres và ClickHouse. Chạy `just db` hoặc Compose trước.

Bản không `test-tools` phải không đăng ký `/api/drip` và `/api/admin`.

## 2. Bộ test đang có

| Chỗ                                                          | Việc bảo vệ                                  |
| ------------------------------------------------------------ | -------------------------------------------- |
| `engine_integration_tests.rs`                                | Khớp, sổ lệnh                                |
| `balance_edge_cases_tests.rs`, `balance_events_tests.rs`     | Số dư                                        |
| `rest_integration_tests.rs`                                  | REST                                         |
| `ws_integration_tests.rs`                                    | WebSocket                                    |
| `db_integration_tests.rs`                                    | Database                                     |
| `candles_integration_tests.rs`, `clickhouse_schema_tests.rs` | Nến                                          |
| `passkey_tests.rs`                                           | Passkey                                      |
| `phase_a_tests.rs` … `phase_f_tests.rs`                      | Sổ cái, KYC, lưu ký, vận hành, nhà cái, niêm |
| `ops_wave*_tests.rs`                                         | Cổng vận hành                                |
| `user_bot_tests.rs`                                          | Bot khách                                    |
| `scale_s*_tests.rs`                                          | Tách vai, fence, mặt đọc                     |
| `security_audit_tests.rs`                                    | Nhật ký bảo mật                              |
| `packages/sdk-rust/tests/`                                   | Client Rust                                  |
| `apps/bots/tests/`                                           | Bot nhà cái                                  |
| `apps/backend/benches/`                                      | Khớp, độ trễ, số dư                          |

Kế hoạch cốt lõi còn ghi “sửa test theo API mới, không giữ `user_address`”. Khi thêm test, bám API phiên hiện tại.

## 3. Bất biến tiền

Mọi kỳ vọng là số nguyên.

| Mã    | Kỳ vọng                                                                           |
| ----- | --------------------------------------------------------------------------------- |
| MON-1 | `quote_amount = floor(price * size / 10^base_decimals)`. Tràn thì từ chối cả lệnh |
| MON-2 | Phí = `floor(amount * bps / 10000)`                                               |
| MON-3 | Số dư không âm                                                                    |
| MON-4 | Mỗi `tx_id` cân theo từng token                                                   |
| MON-5 | ClickHouse không đổi số dư                                                        |
| MON-6 | Faucet không có trên bản không `test-tools`                                       |

## 4. Bất biến danh tính và sổ

- Không phiên thì không đọc lệnh riêng, số dư, sao kê.
- Hủy lệnh người khác trả cùng kiểu không tìm thấy với lệnh không tồn tại.
- `command_id` lặp lại cùng nội dung không đặt lệnh thứ hai.
- Sổ `vn` từ chối cặp không báo giá VND.
- Sổ `internal` không chạy KYC.
- Hai sổ không dùng chung database trong Compose.

## 5. Kiểm thử tay tối thiểu sau khi dựng local

Sổ thử:

1. Mở `http://localhost:3000`, tạo passkey.
2. Cấp số thử.
3. Đặt lệnh limit `BTC/USDC`, thấy lệnh mở, hủy.
4. Mở cổng nhân sự, bootstrap staff, ký vào.

Sổ `vn`:

1. Passkey, nộp hồ sơ.
2. Nhân sự duyệt KYC.
3. Chuyển thị trường `BTC/VND` sang `trading`.
4. Đặt lệnh. Xác nhận không có faucet.
5. Xác nhận bot container thoát hoặc không mirror.

## 6. Kiểm thử giao diện

Khi đổi UI: đi hết luồng trên trình duyệt, không chỉ chụp một màn. Kiểm trang liên quan, trạng thái trống, trạng thái lỗi. Đổi layout thì xem desktop và bề ngang hẹp.

Không có công cụ trình duyệt trong một phiên làm việc thì ghi rõ phần chưa kiểm được.

## 7. Cổng chất lượng trước khi gộp

- `just fmt` và `just lint` sạch trên phần đã sửa.
- Test liên quan xanh.
- `just types` nếu đổi API.
- Không commit secret, `data/`, hồ sơ KYC.
- Không nới luật sổ `vn` để “cho chạy thử”.

## 8. Những gì chưa phải cổng chất lượng

- Cam kết độ trễ với khách. Bench chỉ để có số đo.
- Kiểm thử xâm nhập bên ngoài. Chưa có số văn bản trong repo.
- Diễn tập mất ví nóng trên môi trường thật.
