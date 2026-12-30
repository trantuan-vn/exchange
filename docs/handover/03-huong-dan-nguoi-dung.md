# 03. Hướng dẫn người dùng — khách

| Trường        | Giá trị               |
| ------------- | --------------------- |
| Mã            | HO-EX-UG-KHACH        |
| Phiên bản     | 1.0                   |
| Ngày          | 28/12/2026            |
| Ứng dụng      | `apps/frontend`       |
| Địa chỉ local | http://localhost:3000 |

Hướng dẫn này dành cho khách dùng web và cho nhân sự hỗ trợ. Hợp đồng lập trình nằm ở trang `/developers` và [API](08-api-va-tich-hop.md).

Mở đúng **http://localhost:3000**. Passkey gắn origin này. Mở `127.0.0.1` sẽ không đăng nhập được.

## 1. Trước khi bắt đầu

1. Đội kỹ thuật đã chạy một stack: `just compose-internal-up` (sổ thử) hoặc `just compose-vn-up` (sổ Việt Nam).
2. Trình duyệt hỗ trợ passkey (khóa thiết bị, Touch ID, Windows Hello, hoặc khóa bảo mật).
3. Sổ thử không bật KYC. Sổ Việt Nam bắt buộc hồ sơ được duyệt trước khi đặt lệnh mới.

Hai sổ không dùng chung tài khoản và không chuyển số dư cho nhau.

## 2. Tạo tài khoản và đăng nhập

1. Bấm **Đăng nhập**.
2. Chọn **Tạo passkey mới** nếu chưa có khóa trên máy này.
3. Trình duyệt hỏi tạo khóa. Xác nhận.
4. Lần sau chọn **Đăng nhập bằng passkey**.

Backend chỉ giữ public key và phiên. Không có mật khẩu sàn.

Thoát: menu tài khoản → **Thoát**.

## 3. Trạng thái tài khoản

| Trạng thái trên giao diện        | Việc khách làm được                |
| -------------------------------- | ---------------------------------- |
| Đã duyệt / vào được sàn (sổ thử) | Đặt lệnh, nạp, rút theo chính sách |
| Hồ sơ / đang xét duyệt           | Nộp hoặc chờ. Không đặt lệnh mới   |
| Bị hạn chế                       | Có thể chỉ được bán, tùy cờ đóng   |
| Bị tạm ngưng                     | Không giao dịch                    |
| Đã đóng                          | Không giao dịch                    |

Trên sổ `vn`, vào **Tài khoản** để nộp hồ sơ định danh: loại giấy tờ, ảnh, thông tin bên liên quan nếu là tổ chức. Chờ nhân sự duyệt. Không gửi ảnh giấy tờ qua kênh khác.

## 4. Cấp số thử (chỉ sổ thử)

Sổ `internal` có mục **Cấp số thử** cuối menu tài khoản. Mỗi lần nhận 1000 đơn vị của một tài sản. Mục này ghi **Không có trên bản vận hành**. Sổ `vn` không có mục này.

## 5. Xem thị trường

- **Thị trường**: danh sách cặp, giá, bước giá, lô, khối lượng tối thiểu, trạng thái.
- **Giao dịch**: sổ lệnh, đồ thị nến, phiếu đặt lệnh, lệnh mở, số dư.

Cặp sổ thử local: `BTC/USDC`, `ETH/USDC`. Cặp sổ `vn` local: `BTC/VND`, `ETH/VND`.

Sổ `vn` tạo thị trường ở trạng thái chờ báo cáo. Nếu đặt lệnh bị từ chối vì thị trường chưa giao dịch, đó là cửa vận hành, không phải lỗi số dư.

Một số cặp ghi **Nhà đầu tư nước ngoài**. Chỉ tài khoản đúng diện mới đặt lệnh trên cặp đó.

## 6. Đặt lệnh

1. Mở cặp trên màn giao dịch.
2. Chọn **Mua** hoặc **Bán**.
3. Chọn **Limit** hoặc **Market**.
4. Nhập giá (limit) và khối lượng. Khối lượng phải đúng lô và không dưới mức tối thiểu. Giá phải đúng bước giá.
5. Đọc phí ước tính. Lệnh bán trên sổ `vn` còn hiện thuế ước tính.
6. Gửi lệnh.

Lệnh market có giá bảo vệ. Nếu sổ không đủ độ sâu trong trần lệch, lệnh bị từ chối, không ăn hết sổ.

Sàn từ chối tự khớp: lệnh của bạn không khớp với lệnh còn lại của chính bạn.

Hủy: trên danh sách lệnh mở, hủy một lệnh hoặc hủy hết.

Số dư **khả dụng** dùng để đặt lệnh mới hoặc rút. Số dư **khóa** đang giữ cho lệnh mở hoặc yêu cầu rút.

## 7. Lệnh và lịch sử

Trang **Lệnh** liệt kê lệnh mở, lịch sử lệnh và khớp của bạn. Trang **Thống kê** tóm tắt hoạt động tài khoản.

## 8. Ví: nạp và rút

Trang **Ví** hiện số dư từng tài sản.

### 8.1 Nạp tài sản mã hóa

1. Chọn tài sản, mở phần nạp.
2. Sao chép địa chỉ nạp do sàn cấp.
3. Chuyển đúng mạng và đúng tài sản.
4. Theo dõi trạng thái nạp trên cùng trang.

Trên máy local Compose, process nhìn chain không chạy. Yêu cầu có thể dừng ở hàng chờ. Đó là giới hạn môi trường, không phải số dư đã ghi có.

### 8.2 Nạp VND (sổ `vn`)

1. Liên kết tài khoản ngân hàng đúng tên chủ tài khoản đã định danh.
2. Lấy mã tham chiếu.
3. Chuyển khoản đúng số tiền, đúng nội dung mã tham chiếu.
4. Chờ đối soát. Sai tên, sai số tài khoản hoặc sai mã thì không ghi có.

Nhà đầu tư nước ngoài dùng đúng một tài khoản chuyên dùng theo quy định. Mọi lệnh chuyển tiền ghi mục đích.

### 8.3 Rút

1. Chọn tài sản, nhập số lượng và địa chỉ hoặc tài khoản nhận.
2. Xem trước phí, hạn mức, số nhận.
3. Xác nhận. Số dư bị khóa ngay khi yêu cầu được nhận.
4. Rút dưới ngưỡng nóng có thể vào hàng ký. Rút ấm chờ hai nhân sự duyệt.
5. Hủy được khi yêu cầu còn cho phép hủy.

Không rút về địa chỉ không kiểm soát được. Sàn có thể từ chối địa chỉ không qua sàng lọc.

## 9. Bot của khách

Trang **Bot** tạo bot lưới hoặc DCA trên tài khoản của bạn. Bot đặt lệnh cùng cửa với lệnh tay, dùng số dư của bạn.

1. Tạo bot, chọn cặp và tham số.
2. Chạy backtest nếu cần xem cửa sổ quá khứ.
3. Arm để bot được đặt lệnh.
4. Tạm dừng, tiếp tục, hoặc dừng hẳn.

Bot nhà cái của sàn không nằm trên trang này.

## 10. Tài khoản, hạn mức, khóa API

- **Tài khoản**: phiên, passkey, hồ sơ, khóa API.
- **Tham số**: hạn mức rủi ro của chính bạn.
- Khóa API: tạo với quyền đọc, giao dịch, và rút nếu được mở. Secret chỉ hiện một lần. Rút qua API tắt mặc định.
- Trang **API** (`/developers`) có mẫu ký request.

Không dán secret vào ticket hỗ trợ, ảnh chụp, hay URL.

## 11. Phí, công bố, kiến thức

- **Phí**: biểu maker/taker đã công bố.
- **Công bố**: niêm yết, sự cố, báo cáo.
- **Quy trình**: phát hành, lưu ký, khớp lệnh.
- **Kiến thức**: sổ lệnh, phí, rủi ro.

Đổi biểu phí được báo trước theo quy trình đã công bố. Sàn không thu khoản ngoài biểu.

## 12. Khiếu nại

1. Mở **Hỗ trợ**.
2. Gửi nội dung. Giữ mã theo dõi.
3. Mở lại vụ bằng mã đó để xem tiến độ.

Không gửi seed phrase, mật khẩu, hay ảnh giấy tờ qua khiếu nại trừ khi quy trình hỗ trợ yêu cầu đúng kênh hồ sơ.

## 13. Lỗi thường gặp

| Hiện tượng                             | Việc cần làm                                                                       |
| -------------------------------------- | ---------------------------------------------------------------------------------- |
| Không tạo được passkey                 | Mở đúng `localhost:3000`, bật khóa thiết bị                                        |
| Đặt lệnh báo chưa duyệt                | Hoàn tất KYC trên sổ `vn`, chờ duyệt                                               |
| Đặt lệnh báo thị trường chưa giao dịch | Chờ nhân sự mở thị trường                                                          |
| Không đủ số dư                         | Kiểm tra available, lệnh mở, yêu cầu rút đang khóa                                 |
| Sai tick hoặc lot                      | Làm tròn theo thông số cặp trên trang Thị trường                                   |
| Nạp chưa thấy số dư                    | Chờ xác nhận mạng hoặc đối soát ngân hàng; trên local có thể process nạp chưa chạy |
| Rút đứng ở chờ duyệt                   | Rút ấm cần hai nhân sự; local MPC có thể đang tạm dừng ký                          |

## 14. An toàn phía khách

- Chỉ đăng nhập trên origin chính thức.
- Không chia sẻ phiên, secret API, hay thiết bị đã lưu passkey.
- Kiểm tra địa chỉ rút trước khi xác nhận.
- Sàn không hỏi seed phrase.

Giá tài sản mã hóa có thể biến động mạnh. Sàn không cam kết lợi nhuận.
