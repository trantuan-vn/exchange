# 06. Matching engine

Quy tắc bền của bộ khớp lệnh. Schema, thứ tự commit và kiểm thử giết tiến trình của giai đoạn A nằm ở [spec giai đoạn A](../spec/01-giai-doan-a.md).

Code hiện tại: `apps/backend/src/engine/`. Sổ lệnh trong bộ nhớ, một luồng xử lý mọi thị trường, ưu tiên giá rồi thời gian.

## 1. Trách nhiệm

Engine nhận lệnh đã qua cổng vào. Engine không gọi KYC, ngân hàng hay chain.

Việc của engine:

- Kiểm tra lại tick, lot, kích thước tối thiểu và giá.
- Tính phần phải khóa và từ chối nếu số dư khả dụng không đủ.
- Khớp với lệnh đang nằm trên sổ.
- Lập bút toán khóa, khớp, phí và mở khóa phần còn.
- Phát sự kiện sau khi commit.

Việc không của engine: tự mở tài khoản, tính thuế theo loại hình pháp nhân, ký giao dịch chain, quyết định ngắt thị trường. Ngắt là trạng thái thị trường do vận hành đặt. Engine chỉ từ chối lệnh mới khi trạng thái không cho nhận.

## 2. Sổ lệnh

Mỗi thị trường có một sổ. Giá mua nằm trong `BTreeMap` giảm dần khi khớp. Giá bán tăng dần khi khớp. Trong một mức giá, lệnh xếp hàng theo thời gian đến, rồi theo định danh khi nạp lại.

Ảnh chụp mỗi giây phục vụ WebSocket. Ảnh đó không dùng để khôi phục.

Độ phức tạp của thao tác theo mức giá là theo cây đã triển khai, cỡ logarit theo số mức giá. Đây là mô tả cấu trúc hiện tại, không phải cam kết độ trễ với khách.

## 3. Thuật toán khớp

`Matcher::match_order` chỉ đọc sổ, không sửa sổ.

1. Lấy phần còn lại của lệnh đến, bằng `size - filled_size`.
2. Đi các mức giá phía đối diện từ mức tốt nhất.
3. Dừng khi hết phần còn lại, hoặc khi mức giá không còn khớp được.
4. Trong một mức giá, bỏ qua maker cùng tài khoản, lấy phần khớp bằng min của phần còn lại hai bên, giá khớp là giá của maker.
5. Sau khi thực thi đã commit, `apply_trades` mới sửa sổ nhớ: tăng `filled_size`, gỡ lệnh đã đầy, đưa phần còn của lệnh limit lên sổ.

Giá được coi là khớp được:

| Lệnh đến                     | Điều kiện với giá maker                              |
| ---------------------------- | ---------------------------------------------------- |
| Mua limit                    | Giá giới hạn lớn hơn hoặc bằng giá maker             |
| Bán limit                    | Giá giới hạn nhỏ hơn hoặc bằng giá maker             |
| Mua market, hiện tại         | Khớp mọi giá đang có                                 |
| Bán market, hiện tại         | Khớp mọi giá đang có                                 |
| Mua market, đích giai đoạn A | Giá maker không vượt `min(giá bảo vệ, trần mua)`     |
| Bán market, đích giai đoạn A | Giá maker không thấp hơn `max(giá bảo vệ, trần bán)` |

Trần giai đoạn A, số nguyên:

```text
buy_cap  = floor(best_ask * (10000 + max_slippage_bps) / 10000)
sell_cap = ceil(best_bid * (10000 - max_slippage_bps) / 10000)
```

`ceil(n / d)` là `(n + d - 1) / d`. Tràn số thì từ chối lệnh. Làm tròn tick sau đó không được nới trần: trần mua hạ xuống tick, trần bán nâng lên tick.

Sổ phía đối diện trống, hoặc mức tốt nhất đã ngoài vùng được phép: từ chối, mã `MARKET_PROTECTION`, không khóa số dư.

Cột `markets.max_slippage_bps` mặc định 500 trên sổ thử. Mỗi thị trường thật đặt lại trước khi mở.

## 4. Loại lệnh

| Loại        | Hiện tại                                                                | Đích                                                                                                  |
| ----------- | ----------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| `limit`     | Vào sổ phần chưa khớp                                                   | Giữ                                                                                                   |
| `market`    | Khớp hết mức có thể, không nằm lại trên sổ, phần chưa khớp được mở khóa | Thêm giá bảo vệ và trần                                                                               |
| `ioc`       | Chưa có                                                                 | Khớp phần có thể, hủy phần còn, không nằm lại trên sổ                                                 |
| `fok`       | Chưa có                                                                 | Chỉ khớp nếu toàn bộ kích thước nằm trong các mức được phép. Không đủ thì từ chối cả lệnh, không khóa |
| `post_only` | Chưa có                                                                 | Nếu ăn được thanh khoản thì từ chối. Không ăn thì vào sổ như maker                                    |

Lệnh dừng chưa có trong engine. Chúng cần một tín hiệu giá bên ngoài vòng khớp và chỉ được xét sau giai đoạn E.

Mỗi lệnh đích lưu `time_in_force`, `account_id`, `command_id`, nguồn (`ui`, `api`, `house_bot`), và từ giai đoạn B thì thêm `fee_schedule_id`, thiết bị và IP.

## 5. Khóa và phí khi khớp

Chi tiết bút toán nằm ở [sổ cái](07-ledger.md). Engine chỉ cần các số sau, tất cả là số nguyên.

Khóa khi mua:

```text
lock = floor(price * size / 10^base_decimals)
```

Khóa khi bán là `size`.

Giá trị một lát khớp:

```text
pay = floor(match_price * fill_size / 10^base_decimals)
```

Phí người mua tính trên khối lượng cơ sở. Phí người bán tính trên `pay`. Bên ăn thanh khoản chịu `taker_fee_bps`. Bên đã nằm trên sổ chịu `maker_fee_bps`. Phí = `amount * bps / 10000`, làm tròn về không.

Lệnh mua có thể khóa ở giá giới hạn cao hơn giá khớp. Phần `release - pay` trả về khả dụng của người mua trong cùng commit. Nếu phép này âm, rollback cả giao dịch. Đó là lỗi lập trình.

Lệnh market không nằm lại trên sổ. Phần khóa chưa tiêu được mở trong cùng commit.

## 6. Tự khớp

Matcher bỏ qua maker cùng chủ và đi tiếp mức sau. Ràng buộc database vẫn chặn nếu matcher sai: hôm nay là `buyer_address != seller_address`, đích là `buyer_account_id <> seller_account_id`.

Từ khi có chủ sở hữu hưởng lợi, hai tài khoản cùng chủ cũng bị bỏ qua theo cách đó. Bot tự doanh là một tài khoản nội bộ, không được một đường khớp riêng.

## 7. Hủy

Hủy một lệnh và hủy hết chỉ tác động lên lệnh của chính chủ. Không tìm thấy, hoặc của người khác, cùng một lỗi không tiết lộ sự tồn tại.

Hủy bỏ lệnh khỏi sổ và mở khóa phần reserve còn lại. Một lệnh đang chạy không bị ngắt giữa chừng.

Ưu tiên hủy chỉ áp lên hàng đã nhận mà chưa chạy, trong cùng một tài khoản: nếu tài khoản còn lệnh hủy trong hàng của mình, các lệnh hủy đó đứng trước các lệnh đặt của chính tài khoản đó. Thứ tự tương đối từng nhóm giữ nguyên. Hủy của tài khoản này không nhảy qua đầu hàng của tài khoản khác.

Kênh bot tự doanh có hạn mức tốc độ riêng, không có quyền đứng trước khách của tài khoản khác.

## 8. Idempotency

Mọi đặt, hủy và hủy hết mang `command_id` do khách sinh. Cùng mã, cùng nội dung nghiệp vụ: trả lại đúng kết quả đã lưu, kể cả lần đã từ chối. Cùng mã, nội dung khác: HTTP 409, `COMMAND_CONFLICT`.

## 9. Phục hồi

PostgreSQL là nhật ký. Không thêm file write-ahead log riêng, để một lần `pg_dump` chứa đủ trạng thái cần phục hồi.

Thứ tự một lệnh hợp lệ về mặt cú pháp:

1. Commit hàng `received`.
2. Lập kế hoạch khớp trên sổ nhớ, chưa ghi.
3. Commit sổ cái và hàng `committed`, hoặc commit hàng `rejected`.
4. Sửa sổ nhớ.
5. Trả lời khách.

| Chết ở                              | Khi khởi động lại                                                     |
| ----------------------------------- | --------------------------------------------------------------------- |
| Trước commit `received`             | Không có tác dụng phụ. Khách gửi lại                                  |
| Sau `received`, trước commit sổ cái | Phát lại đúng lệnh đó trên sổ vừa nạp                                 |
| Sau commit sổ cái                   | Nạp lệnh mở. Không phát lại. Gửi lại cùng `command_id` trả kết quả cũ |

Nạp sổ:

1. Đọc lệnh `pending` và `partially_filled` của đúng sổ.
2. Đưa vào đúng thị trường, đúng phía, đúng giá. Trong một giá, sắp theo `created_at` rồi định danh.
3. Phát lại `received` chưa có kết cục, theo thứ tự tăng dần.
4. Chạy truy vấn bất biến. Lệch thì tiến trình thoát, không nhận lệnh.

Lệnh `filled` và `cancelled` không vào sổ. Lệnh có trong database mà không có trên sổ sau khi nạp, hoặc ngược lại, là vỡ bất biến. Engine thoát. Không tự mở khóa để chữa.

Phát lại mà không ghi được kết cục thì engine không mở cổng nhận lệnh mới.

## 10. Trạng thái lệnh

| Trạng thái         | Trên sổ nhớ | Số dư khóa           |
| ------------------ | ----------- | -------------------- |
| `pending`          | Có          | Toàn bộ reserve      |
| `partially_filled` | Có          | Reserve của phần còn |
| `filled`           | Không       | Không, của lệnh này  |
| `cancelled`        | Không       | Không, của lệnh này  |

## 11. Việc engine chưa làm

- Nhật ký `engine_events` và phát lại.
- Trần market.
- `ioc`, `fok`, `post_only`.
- Ưu tiên hủy trong hàng chờ.
- Khớp đồng thời nhiều thị trường.
- Biết diện nhà đầu tư. Cổng vào sẽ chặn trước; engine từ chối lần nữa khi cột này có trên thị trường.

Thứ tự làm giai đoạn A: sổ cái trước, rồi nhật ký và phục hồi, rồi trần và ưu tiên hủy, rồi danh tính.
