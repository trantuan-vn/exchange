# 02. Chính sách KYC/AML

Chính sách này là điều kiện để sổ Việt Nam được đặt lệnh, nạp và rút. Nó mô tả việc sàn phải làm với khách hàng và với giao dịch. Không mô tả cách lách sàng lọc.

Không phải tư vấn pháp lý. Ngưỡng, mẫu báo cáo và danh sách áp dụng do pháp chế chốt theo Luật Phòng, chống rửa tiền 14/2022/QH15, Luật Bảo vệ dữ liệu cá nhân 91/2025/QH15, Nghị định 356/2025/NĐ-CP và Nghị quyết 05/2025/NQ-CP. Hệ thống nhận các ngưỡng đó làm tham số.

## 1. Nguyên tắc

1. Không có tài khoản `approved` thì không đặt lệnh, không nạp được ghi có, không rút.
2. Một khách hàng, một tài khoản trên một sổ. Nhiều địa chỉ nạp, nhiều khóa API và nhiều thiết bị đều truy về một chủ.
3. Danh tính là hồ sơ `Account`, không phải địa chỉ ví. Địa chỉ ví là khóa ký hoặc địa chỉ nạp.
4. Sàng lọc là bản ghi mới. Không ghi đè kết quả cũ.
5. Thiếu dữ liệu người thụ hưởng trên ngưỡng thì không phát giao dịch rút.
6. Bên cung cấp KYC không gỡ trách nhiệm của sàn. Dữ liệu gốc của sổ Việt Nam lưu tại Việt Nam.
7. Nhân sự chỉ xem số định danh và ảnh giấy tờ khi vai trò cần. Mỗi lần xem ghi nhật ký.
8. Giao dịch đáng ngờ được báo theo luật. Khách không được thông báo rằng mình đang bị báo cáo theo cách làm lộ việc báo cáo.

## 2. Trạng thái tài khoản

| Trạng thái   | Đặt lệnh                                                                    | Nạp ghi có                            | Rút                                             |
| ------------ | --------------------------------------------------------------------------- | ------------------------------------- | ----------------------------------------------- |
| `draft`      | Không                                                                       | Không ghi có; tiền đến nằm ở tra soát | Không                                           |
| `in_review`  | Không                                                                       | Không ghi có                          | Không                                           |
| `approved`   | Có, đúng diện nhà đầu tư của thị trường                                     | Có                                    | Có, trong hạn mức và sau sàng lọc địa chỉ đích  |
| `restricted` | Không, trừ khi hồ sơ giám sát cho phép đóng vị thế theo quyết định tuân thủ | Không ghi có mới                      | Có thể bị chặn                                  |
| `suspended`  | Không                                                                       | Không ghi có                          | Không                                           |
| `closed`     | Không                                                                       | Không                                 | Chỉ phần còn lại theo quyết định đóng tài khoản |

Giai đoạn A còn đường tự mở tài khoản nội bộ bằng chữ ký ví, chỉ để giữ số dư thử, `venue_id = internal`. Giai đoạn B đóng đường đó. Dữ liệu thử không mang sang sổ được cấp phép.

## 3. Nhận biết khách hàng

### 3.1 Cá nhân Việt Nam

Thu thập: họ tên, ngày sinh, quốc tịch, địa chỉ, số định danh, điện thoại, ảnh thẻ căn cước, đối chiếu khuôn mặt. Ảnh thẻ và sinh trắc là dữ liệu nhạy cảm. Kho ảnh tách khỏi cơ sở giao dịch; bảng giao dịch chỉ giữ tham chiếu và hash.

### 3.2 Cá nhân nước ngoài

Thu thập: hộ chiếu, quốc tịch, địa chỉ, khai báo cư trú thuế, và đúng một tài khoản chuyên dùng VND. Tiền vào ra của khách này chỉ khớp tài khoản chuyên dùng đó.

### 3.3 Tổ chức

Thu thập: giấy đăng ký, người đại diện, chủ sở hữu hưởng lợi, nghị quyết ủy quyền giao dịch. Giao dịch gắn với người đại diện đã được ủy quyền, không gắn với một địa chỉ ví vô danh.

### 3.4 Giao dịch không thường xuyên

Khách chưa có quan hệ tài khoản thường xuyên mà giao dịch từ mức tương đương 1.000 USD vẫn phải được nhận biết. Ngưỡng quy ra VND theo tỷ giá pháp chế đã ghi tại thời điểm áp dụng. Dưới ngưỡng không có nghĩa là bỏ qua dấu hiệu đáng ngờ.

## 4. Mức độ thẩm định

**Thẩm định chuẩn** áp dụng cho khách mở tài khoản giao dịch.

**Thẩm định tăng cường** áp dụng khi có ít nhất một yếu tố: người có ảnh hưởng chính trị, chủ sở hữu hưởng lợi là người có ảnh hưởng chính trị, quốc gia rủi ro theo danh sách pháp chế, hồ sơ không giải thích được nguồn tài sản, hoặc cảnh báo giám sát đã được chuyển cho tuân thủ. Thẩm định tăng cường có người duyệt thứ hai và hạn mức thấp hơn cho đến khi hồ sơ đóng.

Từ chối hoặc đóng tài khoản khi: không cung cấp được dữ liệu bắt buộc, sàng lọc trúng cấm vận, giấy tờ không đối chiếu được, hoặc khách từ chối giải trình giao dịch mà luật buộc phải giải trình. Từ chối vẫn lưu hồ sơ và lý do.

## 5. Sàng lọc

Sàng lọc lúc mở tài khoản, lúc thêm chủ sở hữu hưởng lợi, lúc đổi người đại diện, định kỳ, và khi danh sách cấm vận hoặc danh sách người có ảnh hưởng chính trị được cập nhật.

Mỗi lần sàng lọc lưu: thời điểm, danh sách và phiên bản danh sách, kết quả, người xử lý nếu có hit, quyết định. Hit không tự động xóa tài khoản. Hit cấm vận chuyển tài khoản sang `suspended` đối với giao dịch mới và mở hồ sơ tuân thủ. Hit người có ảnh hưởng chính trị chuyển sang thẩm định tăng cường.

Địa chỉ ví đích của lệnh rút được sàng lọc trước khi ký. Trùng địa chỉ đã gắn với hồ sơ cấm vận thì không phát giao dịch.

## 6. Theo dõi liên tục

Giám sát tạo hồ sơ, không tự kết tội. Mẫu tối thiểu hệ thống phải phát hiện được mô tả ở [quản trị rủi ro](09-quan-tri-rui-ro.md). Tuân thủ là người đóng hồ sơ: không đáng ngờ, đáng theo dõi, hoặc báo cáo giao dịch đáng ngờ.

Hồ sơ có thể chuyển tài khoản sang `restricted` hoặc chặn rút. Không xóa lịch sử lệnh, số dư hay nhật ký.

Báo cáo giao dịch đáng ngờ đi theo mẫu và đầu mối pháp chế đã đăng ký. Kênh này tách khỏi kênh hỗ trợ khách.

## 7. Người khởi tạo và người thụ hưởng

Mỗi lệnh rút trên ngưỡng lưu người khởi tạo và người thụ hưởng với tối thiểu họ tên, địa chỉ và địa chỉ ví. Ngưỡng mặc định để thiết kế là mức tương đương 1.000 USD, cho đến khi pháp chế đặt ngưỡng khác.

Thiếu một trường bắt buộc thì lệnh rút không được ký và không được phát. Không có đường “bổ sung sau khi đã lên mạng”.

Nạp từ địa chỉ chưa gắn với khách vẫn ghi nhận giao dịch chain, nhưng tiền nằm ở sổ `suspense` cho đến khi khớp được chủ tài khoản và đủ xác nhận. Không khớp thì nằm ở hàng tra soát, không ghi có.

## 8. Cấm vận hành

- Mở nhiều tài khoản cho cùng một chủ trên cùng một sổ.
- Cho khách chưa duyệt đặt lệnh bằng địa chỉ ví.
- Nhân viên tự duyệt hồ sơ của mình hoặc của người thân.
- Sửa hoặc xóa hồ sơ KYC đã nộp. Bổ sung là bản ghi mới.
- Đưa ảnh căn cước, số định danh đầy đủ hoặc kết quả sàng lọc vào log ứng dụng, OpenAPI, metric, ảnh container hoặc git.
- Dùng một hồ sơ KYC của sổ Việt Nam để mở số dư trên sổ nước ngoài nếu khách chưa đồng ý chuyển dữ liệu theo luật bảo vệ dữ liệu.

## 9. Lưu giữ và truy cập

Nhóm dữ liệu Điều 15 khoản 2 điểm l của NQ 05 giữ tại Việt Nam ít nhất 10 năm: lịch sử giao dịch, người khởi tạo và người thụ hưởng, thiết bị hoặc IP, hồ sơ mở tài khoản, tài khoản ngân hàng liên kết.

Dữ liệu cá nhân khác chỉ giữ đúng mục đích, trừ khi luật buộc giữ lâu hơn. Hết mục đích thì xóa hoặc ẩn danh theo quyết định pháp chế, không xóa nhóm đang trong thời hạn 10 năm.

Quyền xem hồ sơ KYC là vai trò riêng trên cổng vận hành. Vai trò giao dịch, đối soát và hỗ trợ khiếu nại không xem ảnh giấy tờ. Mọi lần xem và mọi lần xuất ghi `audit_log`.

## 10. Việc hệ thống phải chặn được

| Việc                                                     | Kết quả bắt buộc                                         |
| -------------------------------------------------------- | -------------------------------------------------------- |
| Đặt lệnh khi trạng thái khác `approved`                  | Từ chối, không khóa số dư                                |
| Khớp trên thị trường `foreign_only` với khách trong nước | Từ chối                                                  |
| Rút khi thiếu dữ liệu thụ hưởng trên ngưỡng              | Không vào hàng ký                                        |
| Hai tài khoản cùng chủ sở hữu hưởng lợi tự khớp với nhau | Không khớp, kể từ giai đoạn có bảng chủ sở hữu hưởng lợi |
| Nhân sự một mình duyệt rút trên ngưỡng hoặc đổi biểu phí | Hệ thống không nhận                                      |
| Đọc hồ sơ của khách khác bằng phiên của mình             | Từ chối, không trả dữ liệu                               |

## 11. Ngoài chính sách này

Mẫu tờ khai thuế, tỷ giá quy đổi cụ thể, hợp đồng với từng hãng KYC, và danh sách quốc gia rủi ro là phụ lục pháp chế phát hành riêng. Phần mềm không hard-code các danh sách đó.
