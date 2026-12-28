# 11. Kế hoạch kiểm thử

Mục tiêu là chứng minh ba việc: tiền không lệch vì làm tròn, sổ lệnh sống sau khi tiến trình chết, và một khách không đọc được dữ liệu của khách khác. Kiểm thử tải chỉ để có số đo, chưa phải điều kiện cam kết độ trễ.

## 1. Đang có trong repo

| Chỗ                                               | Việc đang bảo vệ    |
| ------------------------------------------------- | ------------------- |
| `apps/backend/tests/engine_integration_tests.rs`  | Khớp và sổ lệnh     |
| `apps/backend/tests/balance_edge_cases_tests.rs`  | Biên số dư          |
| `apps/backend/tests/balance_events_tests.rs`      | Sự kiện số dư       |
| `apps/backend/tests/rest_integration_tests.rs`    | REST                |
| `apps/backend/tests/ws_integration_tests.rs`      | WebSocket           |
| `apps/backend/tests/db_integration_tests.rs`      | Database            |
| `apps/backend/tests/candles_integration_tests.rs` | Nến                 |
| `apps/backend/benches/matching_benchmarks.rs`     | Khớp                |
| `apps/backend/benches/latency_benchmarks.rs`      | Độ trễ              |
| `apps/backend/benches/balance_benchmarks.rs`      | Số dư               |
| `packages/sdk-rust/tests/`                        | Client              |
| `apps/bots/tests/integration_tests.rs`            | Bot trên server thử |

Các test này phải được sửa theo API mới chứ không được giữ `user_address` và chữ ký giả cho qua. Xanh nghĩa là hành vi được bảo vệ vẫn đúng sau khi đổi sổ cái và danh tính.

Lệnh chạy giai đoạn A:

```text
cargo test -p backend --features test-tools
cargo test -p backend
```

Bản không cờ phải có một test router không chứa `/api/drip` và `/api/admin`, và faucet nhận 404.

## 2. Tiền và độ chính xác

Mọi kỳ vọng là số nguyên. Không so sánh số thực.

| Mã     | Kỳ vọng                                                                                                               |
| ------ | --------------------------------------------------------------------------------------------------------------------- |
| MON-1  | `quote_amount = floor(price * size / 10^base_decimals)`. Một phép tràn `u128` từ chối lệnh, không ghi một phần        |
| MON-2  | Phí = `floor(amount * bps / 10000)`. Phí không vượt số bị trừ                                                         |
| MON-3  | Phí người mua trừ trên token cơ sở. Phí người bán trừ trên token báo giá. Maker và taker đúng phía                    |
| MON-4  | Lệnh mua khớp giá tốt hơn giá giới hạn trả phần chênh về khả dụng. Khớp hết thì khóa của lệnh về không                |
| MON-5  | Nhiều lát của một lệnh mua: lát cuối giải phóng đúng phần khóa còn lại, không để bụi trong `client_locked`            |
| MON-6  | Mỗi `tx_id` và mỗi token có tổng nợ bằng tổng có. Xóa một dòng trong test thì trigger hoặc truy vấn bất biến thất bại |
| MON-7  | Projection bằng sổ cái. Khóa bằng tổng reserve còn lại của lệnh `pending` và `partially_filled`                       |
| MON-8  | Số dư không âm. Thiếu số dư thì không khóa và không có lệnh                                                           |
| MON-9  | VND `decimals = 0` khi có cặp VND. Thuế làm tròn theo quy tắc pháp chế đã chốt, kiểm bằng ví dụ viết sẵn trong test   |
| MON-10 | Faucet bản có cờ tăng `client_available` và cân với `opening`. Bản không cờ trả 404                                   |

MON-9 chỉ bắt đầu ở giai đoạn B. Các mã còn lại của nhóm này là cổng đóng giai đoạn A, trừ phần thuế.

## 3. Khớp lệnh

| Mã     | Kỳ vọng                                                                                                                                                |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| MAT-1  | Giá tốt hơn khớp trước. Cùng giá thì lệnh đến trước khớp trước. Khi nạp lại, hòa thời gian thì định danh quyết định                                    |
| MAT-2  | Khớp một phần để lại đúng phần còn trên sổ và đúng khóa                                                                                                |
| MAT-3  | Cùng tài khoản không khớp với nhau. Database vẫn chặn nếu matcher sai                                                                                  |
| MAT-4  | Market không nằm lại trên sổ. Phần không khớp được mở khóa                                                                                             |
| MAT-5  | Sổ bán có hai mức, mức sau ngoài `max_slippage_bps`. Market mua chỉ khớp mức trong trần                                                                |
| MAT-6  | Market khi sổ đối diện trống, hoặc mức tốt nhất ngoài trần: `MARKET_PROTECTION`, không khóa                                                            |
| MAT-7  | `ioc` khớp phần có thể và hủy phần còn                                                                                                                 |
| MAT-8  | `fok` không đủ thanh khoản trong trần thì không khóa và không có giao dịch                                                                             |
| MAT-9  | `post_only` bị từ chối nếu ăn được thanh khoản, vào sổ nếu không ăn                                                                                    |
| MAT-10 | Hai thứ tự ưu tiên hủy trong spec engine: hủy của A chạy trước đặt mới của A khi cả hai đã vào hàng; đặt của B đã vào trước hủy của A thì B chạy trước |

MAT-7 đến MAT-9 gắn với lúc loại lệnh đó được làm. MAT-5, MAT-6 và MAT-10 là cổng giai đoạn A.

## 4. Phát lại và giết tiến trình

Dùng database thật của Testcontainers. Không mock sổ cái. `ENGINE_FAULT` chỉ tồn tại trong bản `test-tools`.

| Mã    | Cách làm                                                                                  | Kỳ vọng                                                                                                            |
| ----- | ----------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| REC-1 | `ENGINE_FAULT=after_commit` khi đang khớp một phần                                        | Tiến trình mới thấy `filled_size`, phí, projection và sổ nhớ trùng nhau. Gửi lại cùng `command_id` không đổi số dư |
| REC-2 | `ENGINE_FAULT=after_received` trên một lệnh còn lại trên sổ                               | Phát lại đúng một lần. Khóa bằng reserve. Gửi lại không tạo thêm dòng sổ cái                                       |
| REC-3 | Khởi động với lệnh mở trong database và sổ nhớ rỗng                                       | Sổ nhớ bằng các lệnh `pending` và `partially_filled`                                                               |
| REC-4 | Cố tình làm projection lệch rồi khởi động                                                 | Tiến trình thoát, không nhận lệnh                                                                                  |
| REC-5 | `pg_dump` lúc server đã tắt sạch, `pg_restore` vào database trống, chạy truy vấn bất biến | Không có hàng lệch. Không còn `received` treo                                                                      |

ClickHouse không nằm trong REC-5. Nến không phải nguồn số dư.

## 5. Cô lập

| Mã    | Kỳ vọng                                                                                             |
| ----- | --------------------------------------------------------------------------------------------------- |
| ISO-1 | Token của B gọi dữ liệu riêng của A và bị từ chối, cả REST lẫn WebSocket                            |
| ISO-2 | Băng giao dịch công khai của một khớp giữa A và B không chứa `account_id`                           |
| ISO-3 | Chữ ký `personal_sign` đúng mở được phiên. Sai một byte thì 401                                     |
| ISO-4 | Cùng `command_id`, body nghiệp vụ khác: 409. Cùng body: trả kết quả cũ                              |
| ISO-5 | Từ giai đoạn B, khách trong nước đặt trên thị trường `foreign_only` bị từ chối và không có bút toán |
| ISO-6 | Từ giai đoạn F, phiên và khóa của sổ này bị sổ kia từ chối                                          |

## 6. Lưu ký và ngân hàng, từ giai đoạn C

Các kịch bản này là diễn tập có kiểm tra số, không chỉ là mô tả.

| Mã    | Kỳ vọng                                                                      |
| ----- | ---------------------------------------------------------------------------- |
| WAL-1 | Nạp đủ xác nhận thì `suspense` về không và `client_available` tăng đúng số   |
| WAL-2 | Nạp chưa đủ xác nhận không đặt được lệnh bằng số đó                          |
| WAL-3 | Nạp sai nội dung chuyển khoản hoặc sai memo nằm ở tra soát, không ghi có     |
| WAL-4 | Reorg làm nạp đã ghi có mất xác nhận thì có bút toán đảo, số dư không âm     |
| WAL-5 | Rút khi đối soát lệch bị từ chối ký                                          |
| WAL-6 | Phát lại một yêu cầu rút đã có hash thì không tạo hash thứ hai               |
| WAL-7 | Tổng sổ cái, tổng ví và số dư ngân hàng tiền khách khớp trong biên độ đã đặt |

## 7. Tải

Chạy benchmark hiện có sau khi giai đoạn A đóng, trên phần cứng ghi lại trong kết quả, với số thị trường và số mức giá ghi lại cùng kết quả.

Cần đo:

- `engine_match_duration_seconds` từ lúc engine lấy lệnh đã xác thực đến lúc commit hoặc đến lúc `rejected`.
- Độ sâu hàng chờ.
- Độ sâu sổ: mức tốt nhất, số mức, tổng khối lượng một, năm và mười mức.

Chưa đặt ngưỡng đạt. Bản báo cáo đầu tiên chỉ để giai đoạn làm cứng có chỗ so. Không đưa số benchmark local vào cam kết với khách.

Một lần tải không được làm MON-6 và MON-7 sai sau khi tải dừng. Dừng tải, chạy truy vấn bất biến, tập kết quả phải rỗng.

## 8. Cổng đóng theo giai đoạn

Giai đoạn A đóng khi bộ test hiện có đã sửa vẫn xanh, REC-1 đến REC-5 xanh, ISO-1 đến ISO-4 xanh, MON-1 đến MON-8 và MON-10 xanh, MAT-1 đến MAT-6 và MAT-10 xanh.

Giai đoạn B thêm MON-9 và ISO-5, cùng các kịch bản trong [spec giai đoạn B](../spec/02-giai-doan-b.md). Giai đoạn C thêm WAL-1 đến WAL-7. Giai đoạn D thêm DAY-1 và các kịch bản trong [spec giai đoạn D](../spec/04-giai-doan-d.md). Giai đoạn F thêm ISO-6, cùng các kịch bản trong [spec giai đoạn F](../spec/06-giai-doan-f.md).
