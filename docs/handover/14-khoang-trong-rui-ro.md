# 14. Khoảng trống và rủi ro

| Trường    | Giá trị    |
| --------- | ---------- |
| Mã        | HO-EX-GAP  |
| Phiên bản | 1.0        |
| Ngày      | 28/12/2026 |

Tài liệu này liệt kê việc **chưa đủ** để đội mới không nhầm “chạy được trên máy dev” với “được nhận tiền thật”. Phần mềm đã đi xa hơn mục “hiện trạng” cũ trong `docs/core` (đã có sổ cái, phiên, KYC, nạp rút trên API). Các khoảng trống dưới đây là phần còn lại tại ngày lập.

## 1. Không được nhận tiền thật khi còn các cổng này

Các mục sau là điều kiện vận hành, không phải ticket giao diện:

- Chưa có giấy phép. Hồ sơ theo Quyết định 96/QĐ-BTC.
- Chưa có vốn, sở hữu, nhân sự đúng Nghị quyết 05.
- Chưa có số văn bản thẩm định cấp độ 4.
- Chưa có phạm vi kiểm thử xâm nhập.
- Dữ liệu sổ Việt Nam, sao lưu và hàng đợi chưa nằm trên máy chủ tại Việt Nam.
- Tài khoản ngân hàng khách, phí, thuế, vốn nhà cái chưa tách trên hệ thống ngân hàng thật.
- HSM hoặc cụm khóa lạnh chưa có trên môi trường thật. Lab patch HSM không nhận tiền thật.
- Chưa diễn tập phục hồi PostgreSQL và mất ví nóng.
- `gaps.json` để các mục thẩm định là null. Phần mềm không tự điền.

Chi tiết pháp lý: [BRD](../core/01-brd-phap-ly.md). Chi tiết cấp độ 4: [docs/ops/cap-do-4.md](../ops/cap-do-4.md).

## 2. Khoảng trống phần mềm và môi trường

| Mã     | Việc                           | Hiện trạng                                                       | Rủi ro nếu bỏ qua                           |
| ------ | ------------------------------ | ---------------------------------------------------------------- | ------------------------------------------- |
| GAP-01 | `custodyd` trên Compose        | Có binary, Compose không chạy                                    | Nạp/rút local không đi hết vòng chain       |
| GAP-02 | `fiatd` trên Compose           | Có binary, Compose không chạy; feed `Scripted`                   | Nạp VND local không đối soát ngân hàng thật |
| GAP-03 | Adapter chain vận hành         | Không `test-tools` thì nguồn `Unconfigured` nếu chưa gắn adapter | Không ghi có nạp thật                       |
| GAP-04 | Policy MPC local               | `paused = true`                                                  | Duyệt rút không ra chữ ký                   |
| GAP-05 | Loại lệnh `ioc`, `fok`         | Chưa có trong `OrderType`                                        | Đừng viết client giả định các loại này      |
| GAP-06 | Lệnh stop / algo               | HTTP từ chối `stop_price`                                        | Ngoài phạm vi bản này                       |
| GAP-07 | Nhật ký tập trung ngoài stdout | Còn trống trước khai thác                                        | Khó điều tra sự cố                          |
| GAP-08 | Phân vùng mạng môi trường thật | Lab chưa phải mạng vận hành                                      | Lộ mặt ops, Vault, DB                       |
| GAP-09 | Cam kết độ trễ                 | Chỉ có bench                                                     | Không hứa SLA với khách                     |
| GAP-10 | Tài liệu cốt lõi lệch mã       | Một số mục “hiện trạng” còn API cũ                               | Đội mới đọc nhầm nếu không đối chiếu        |
| GAP-11 | Bot mirror                     | Chỉ sổ `internal`                                                | Bật trên `vn` là lệch luật sản phẩm         |
| GAP-12 | Ứng dụng di động               | Ngoài phạm vi                                                    | Web là kênh khách                           |

## 3. Rủi ro khi đội mới sửa mã

| Rủi ro               | Dấu hiệu                               | Cách tránh                               |
| -------------------- | -------------------------------------- | ---------------------------------------- |
| Lệch tiền            | Sửa projection ngoài sổ cái            | Mọi thay đổi số dư qua bút toán          |
| Lẫn sổ               | Một database cho hai `VENUE_ID`        | Một process một sổ                       |
| Lộ PII               | Log giấy tờ, đưa KYC vào URL           | Theo [bảo mật](09-bao-mat.md)            |
| Lộ ops               | Bind `OPS_ADDR` công khai trên sổ `vn` | Giữ loopback hoặc lớp bảo vệ tương đương |
| Faucet trên vận hành | Bật `test-tools` cho “tiện”            | Cửa khởi động `vn` phải giữ              |
| SDK lệch             | Sửa handler, quên `just types`         | Đưa vào cổng gộp                         |
| Tin tài liệu cũ      | Làm theo `user_address` không phiên    | Đối chiếu OpenAPI và mã                  |

## 4. Nợ tài liệu

- Cập nhật mục “hiện trạng” trong `docs/core/03`, `04`, `07`, `10` cho khớp as-built khi có thời gian. Bộ chuyển giao đã ghi chú chỗ lệch.
- Điền danh bạ trực, chủ Vault, chủ MPC vào checklist bàn giao. Repo cố ý không chứa các tên đó.
- Pháp chế chốt công thức thuế trước khi phát hành bản tính thuế ra khách thật. Spec đã chọn hướng khấu trừ; văn bản nội bộ phải khớp Thông tư 32/2026.

## 5. Việc đội mới nên làm trong 30 ngày đầu

1. Dựng được cả hai sổ local và đi hết checklist tay ở [kiểm thử](11-kiem-thu-va-chat-luong.md).
2. Đọc luồng đặt lệnh và luồng rút trong [kiến trúc](06-kien-truc-he-thong.md).
3. Chạy `just test` trên máy có database.
4. Lập danh sách GAP còn mở gắn người chịu trách nhiệm.
5. Không mở môi trường công khai cho đến khi các cổng mục 1 được chủ dự án xác nhận.
