# 01. URD — Tài liệu yêu cầu người dùng

| Trường    | Giá trị                                                                                                    |
| --------- | ---------------------------------------------------------------------------------------------------------- |
| Mã        | HO-EX-URD                                                                                                  |
| Phiên bản | 1.0                                                                                                        |
| Ngày      | 28/12/2026                                                                                                 |
| Liên quan | [SRS](02-srs.md), [BRD pháp lý](../core/01-brd-phap-ly.md), [khung sản phẩm](../spec/00-khung-san-pham.md) |

URD mô tả **ai** dùng hệ thống và **họ cần làm gì**. Cách phần mềm đáp ứng nằm ở [SRS](02-srs.md).

## 1. Bối cảnh

Sản phẩm là sàn giao dịch tài sản mã hóa tập trung, giao ngay, có sổ lệnh trung tâm. Một mã nguồn phục vụ nhiều sổ. Sổ Việt Nam thanh toán bằng VND. Sổ thử `internal` dùng cặp `*/USDC` để phát triển.

Khách muốn: mở một tài khoản, được định danh, nạp tiền, đặt lệnh, rút tài sản, xem phí và thuế, gửi khiếu nại.

Sàn muốn: khớp lệnh đúng giá–thời gian, giữ số dư đúng, tách tài sản khách, giám sát, báo cáo, dừng được từng phần khi sự cố.

Cơ quan quản lý muốn: định danh, lưu trữ, báo cáo, công bố, tách sổ, không đòn bẩy trên thí điểm Việt Nam.

## 2. Các bên liên quan

| Bên                                | Mục tiêu                                                          | Kênh                                           |
| ---------------------------------- | ----------------------------------------------------------------- | ---------------------------------------------- |
| Khách cá nhân / tổ chức            | Giao dịch, lưu ký, nạp rút                                        | Web `apps/frontend`, REST, WebSocket, khóa API |
| Nhà đầu tư nước ngoài trên sổ `vn` | Giao dịch trong diện được phép, nạp rút qua tài khoản chuyên dùng | Cùng kênh khách, thêm ràng buộc ngân hàng      |
| Nhân sự KYC                        | Duyệt hồ sơ mở tài khoản                                          | Cổng `apps/frontend_admin`                     |
| Nhân sự rút / đối soát             | Duyệt rút, đối soát ví và ngân hàng                               | Cổng nhân sự                                   |
| Nhân sự thị trường                 | Niêm yết, trạng thái thị trường, biểu phí                         | Cổng nhân sự                                   |
| Tuân thủ                           | Giám sát, hạn chế tài khoản                                       | Cổng nhân sự                                   |
| Pháp chế                           | Công bố, báo cáo, nhân sự, quy trình                              | Cổng nhân sự                                   |
| Hỗ trợ                             | Khiếu nại                                                         | Cổng nhân sự và trang `/support`               |
| Kỹ thuật                           | Sức khỏe hệ thống, ngắt, xuất gói                                 | Cổng nhân sự, metric loopback                  |
| Bot nhà cái                        | Tạo thanh khoản trên sổ được phép                                 | `apps/bots`, gọi REST như một khách            |
| Bot của khách                      | Lưới và DCA trên tài khoản khách                                  | Trang `/bots`                                  |
| Đội phát triển                     | Hiểu, sửa, kiểm thử, triển khai                                   | Repo, bộ tài liệu này                          |

## 3. Phạm vi sản phẩm

### 3.1 Trong phạm vi

- Sổ lệnh giao ngay, khớp liên tục, ưu tiên giá rồi thời gian.
- Tài khoản, phiên passkey, khóa API.
- Định danh khách trên sổ `vn`.
- Sổ cái kép, phí, thuế theo sổ.
- Nạp rút tài sản mã hóa và VND (đường phần mềm; process chain/ngân hàng tùy môi trường).
- Cổng vận hành tách khỏi ứng dụng khách.
- Công bố phí, quy trình, sự cố; khiếu nại.
- Bot nhà cái trên sổ thử; bot lưới/DCA của khách.
- Hai sổ tách database, tách khóa, tách số dư.

### 3.2 Ngoài phạm vi sổ Việt Nam

- Phái sinh, đòn bẩy, ký quỹ, staking, sản phẩm cấu trúc.
- Cặp thanh toán không phải VND.
- Chuyển số dư nội bộ giữa hai sổ.
- Đúc số dư trên bản vận hành.
- Ứng dụng di động riêng.
- Cam kết độ trễ với khách.

HTTP từ chối các trường `leverage`, `margin`, `reduce_only`, `stop_price`.

## 4. Yêu cầu người dùng — khách

| Mã      | Yêu cầu                                                                              | Sổ                        |
| ------- | ------------------------------------------------------------------------------------ | ------------------------- |
| URD-C01 | Khách tạo passkey và đăng nhập trên origin đã cấu hình                               | Cả hai                    |
| URD-C02 | Khách xem danh sách thị trường, sổ lệnh, giao dịch gần, nến                          | Cả hai                    |
| URD-C03 | Khách đặt lệnh mua/bán, loại limit hoặc market, theo tick, lot, khối lượng tối thiểu | Cả hai                    |
| URD-C04 | Khách xem phí và thuế ước tính trước khi gửi lệnh                                    | Cả hai; thuế theo sổ `vn` |
| URD-C05 | Khách hủy một lệnh hoặc hủy hết lệnh của chính mình                                  | Cả hai                    |
| URD-C06 | Khách xem số dư khả dụng, số dư khóa, lệnh mở, lịch sử khớp                          | Cả hai                    |
| URD-C07 | Trên sổ thử, khách cấp số thử khi faucet được bật                                    | `internal`                |
| URD-C08 | Trên sổ `vn`, khách nộp hồ sơ định danh và theo dõi trạng thái                       | `vn`                      |
| URD-C09 | Chỉ tài khoản được phép mới đặt lệnh mới                                             | Cả hai; sổ `vn` gắn KYC   |
| URD-C10 | Khách lấy địa chỉ nạp, xem lịch sử nạp, tạo và hủy yêu cầu rút                       | Cả hai                    |
| URD-C11 | Khách liên kết tài khoản ngân hàng và lấy mã tham chiếu nạp VND                      | `vn`                      |
| URD-C12 | Khách tạo, tạm dừng, tiếp tục, dừng bot lưới hoặc DCA; chạy backtest                 | Cả hai                    |
| URD-C13 | Khách đặt hạn mức rủi ro của chính mình                                              | Cả hai                    |
| URD-C14 | Khách tạo và thu hồi khóa API với quyền tách                                         | Cả hai                    |
| URD-C15 | Khách xem phí đã công bố, công bố, quy trình, kiến thức                              | Cả hai                    |
| URD-C16 | Khách gửi khiếu nại và nhận mã theo dõi                                              | Cả hai                    |
| URD-C17 | Khách xem thống kê tài khoản                                                         | Cả hai                    |
| URD-C18 | Giao diện có tiếng Việt và tiếng Anh, giao diện tối và sáng                          | Cả hai                    |

## 5. Yêu cầu người dùng — nhân sự

| Mã      | Yêu cầu                                                                               | Vai trò chính            |
| ------- | ------------------------------------------------------------------------------------- | ------------------------ |
| URD-S01 | Nhân sự đăng nhập cổng riêng bằng chữ ký địa chỉ đã bootstrap, không dùng phiên khách | Mọi vai                  |
| URD-S02 | Nhân sự thấy hàng chờ theo vai trò trên màn Hôm nay                                   | Mọi vai                  |
| URD-S03 | Nhân sự KYC xem hàng chờ, xem hồ sơ, duyệt hoặc từ chối                               | `kyc`                    |
| URD-S04 | Nhân sự rút xem hàng chờ và duyệt; rút ấm cần hai người khác nhau                     | `withdrawals`            |
| URD-S05 | Nhân sự thị trường tạo tài sản, tạo thị trường, đổi trạng thái, đề xuất biểu phí      | `market`                 |
| URD-S06 | Đổi biểu phí cần người thứ hai duyệt; báo trước theo quy trình công bố                | `market`, `legal`        |
| URD-S07 | Nhân sự đối soát xem lệch sổ, ví, ngân hàng                                           | `reconciliation`         |
| URD-S08 | Tuân thủ xem cảnh báo giám sát và ghi kết luận                                        | `compliance`             |
| URD-S09 | Hỗ trợ nhận, gán, xử lý khiếu nại                                                     | `support`                |
| URD-S10 | Pháp chế công bố, quản lý nhân sự, xuất báo cáo                                       | `legal`                  |
| URD-S11 | Kỹ thuật xem sức khỏe, ngắt sổ, xuất gói kỹ thuật                                     | `engineering`            |
| URD-S12 | Hai người mở hoặc đóng thí điểm, niêm phong sổ, arm sổ nước ngoài                     | `legal` kết hợp vai khác |
| URD-S13 | Nhân sự không sửa số dư tay trên cổng                                                 | Mọi vai                  |
| URD-S14 | `engineering` không vào trang tài khoản khách                                         | `engineering`            |

## 6. Yêu cầu người dùng — hệ thống và vận hành

| Mã      | Yêu cầu                                                                                    |
| ------- | ------------------------------------------------------------------------------------------ |
| URD-O01 | Một process gắn một `VENUE_ID`. Sổ này không đọc số dư sổ kia                              |
| URD-O02 | Mọi thay đổi số dư là bút toán kép. Không component nào cộng trừ số dư ngoài sổ cái        |
| URD-O03 | Lệnh được ghi nhật ký bền trước khi sửa sổ nhớ. Phục hồi được lệnh mở sau khi process chết |
| URD-O04 | Bản vận hành không đăng ký faucet                                                          |
| URD-O05 | Cổng nhân sự không phục vụ trên cùng mặt với API khách                                     |
| URD-O06 | Khóa ví không nằm trong process API. Ký rút đi signer và cụm MPC                           |
| URD-O07 | Lệch đối soát quá ngưỡng thì ngắt rút của tài sản đó                                       |
| URD-O08 | Người trực ngắt được một tài sản, một chiều rút, hoặc cả sổ mà không xóa lệnh mở           |
| URD-O09 | Dữ liệu sổ Việt Nam, gồm sao lưu, nằm trên máy chủ tại Việt Nam khi vận hành thật          |
| URD-O10 | Đội mới dựng được sổ thử và sổ `vn` trên máy local bằng một lệnh Compose                   |

## 7. Ràng buộc người dùng phải thấy

- Giá tài sản mã hóa biến động. Sàn không cam kết lợi nhuận. Câu này nằm ở footer giao diện khách.
- Passkey gắn origin. Local phải mở `http://localhost:3000`, không mở `127.0.0.1`.
- Sổ `vn` tạo thị trường ở `pending_notice`. Khách chưa đặt lệnh mới cho đến khi nhân sự chuyển sang `trading`.
- Trên Compose local sổ `vn`, `custodyd` chạy nạp on-chain theo chain khai cho từng token. Khớp sao kê VND dừng ở hàng PostgreSQL vì `fiatd` không chạy trong Compose. Overlay prod có cả hai process.
- Policy MPC local đang `paused = true`. Cụm trả lời health và từ chối ký cho đến khi file policy đổi.

## 8. Tiêu chí chấp nhận phía người dùng

Một bản được đội mới coi là hiểu đúng khi:

1. Khách sổ thử đăng nhập passkey, cấp số thử, đặt và hủy lệnh trên `BTC/USDC`.
2. Khách sổ `vn` nộp hồ sơ; nhân sự duyệt; thị trường được chuyển `trading`; khách đặt lệnh `BTC/VND`.
3. Nhân sự vào `http://127.0.0.1:3001`, không gọi được API khách bằng phiên staff.
4. Không có đường chuyển số dư từ `internal` sang `vn`.
5. Faucet không xuất hiện trên bản `vn`.

Chi tiết bước nằm ở [hướng dẫn khách](03-huong-dan-nguoi-dung.md) và [hướng dẫn nhân sự](04-huong-dan-nhan-su.md).
