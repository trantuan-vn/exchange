# 09. Quản trị rủi ro

Tài liệu này là chính sách giám sát giao dịch, hạn mức, ngắt và việc không làm đòn bẩy trên sổ Việt Nam.

## 1. Phạm vi

Sổ Việt Nam là giao ngay, có đủ tiền trước khi đặt lệnh. Không có vay ký quỹ, không có giá thanh lý, không có quỹ bảo hiểm thanh lý. Một yêu cầu thêm các thứ đó vào sổ Việt Nam bị từ chối vì nằm ngoài thí điểm.

Nếu một pháp nhân nước ngoài được phép làm sản phẩm có đòn bẩy, pháp nhân đó viết spec thanh lý riêng trước khi có mã. Spec đó không dùng chung số dư với sổ Việt Nam và không được gắn vào engine giao ngay bằng một cờ.

Trên sổ giao ngay, rủi ro chính là mất tài sản lưu ký, sai số dư, thao túng thị trường, rửa tiền, và tự doanh đụng khách.

## 2. Ngắt

Ngắt là quyền của người trực theo ma trận dưới đây. Ngắt không xóa lệnh mở và không xóa sổ cái.

| Mức                                          | Ai được bật                               | Hiệu lực                                          | Tắt bằng cách nào                             |
| -------------------------------------------- | ----------------------------------------- | ------------------------------------------------- | --------------------------------------------- |
| Ngắt đặt lệnh mới của một thị trường         | Vận hành thị trường                       | Trạng thái `halt`. Lệnh mở giữ nguyên             | Người thứ hai cùng vai trò, sau khi ghi lý do |
| Chỉ rút một tài sản                          | Vận hành thị trường                       | `withdraw_only`                                   | Cùng cách trên                                |
| Ngắt chiều rút một tài sản hoặc ngắt rút VND | Đối soát hoặc vận hành                    | Hàng ký không nhận lệnh mới. Lệnh chưa ký nằm chờ | Chỉ tắt sau khi đối soát của tài sản đó sạch  |
| Ngắt ký nóng                                 | Kỹ thuật trực hoặc đối soát               | Mọi rút đi qua hàng ấm                            | Người giữ quyền ấm xác nhận nguyên nhân       |
| Ngắt cả sổ                                   | Hai người, trong đó một người là vận hành | Mọi thị trường về `halt`, mọi rút dừng            | Biên bản sự cố và đối soát sạch               |
| Hủy hàng loạt lệnh mở                        | Hai người khi sổ đang ngắt                | Từng lệnh hủy trả khóa bằng bút toán              | Không cần “bật lại” lệnh đã hủy               |

Lệch đối soát là điều kiện tự động của ngắt rút, không chờ họp. Các mức còn lại là quyết định người, trừ trần giá ở mục 3.

Công tắc này phải có trên cổng vận hành từ giai đoạn D. Trước đó, môi trường thử được phép ngắt bằng cấu hình, nhưng bản vận hành không coi một biến môi trường không có nhật ký là công tắc hợp lệ.

## 3. Trần giá và độ sâu

Mỗi thị trường có `max_slippage_bps`. Lệnh market ngoài trần bị từ chối và không khóa số dư. Đây là bảo vệ sổ mỏng, đã chốt ở giai đoạn A.

Thêm một bộ ngắt theo tài sản khi giá khớp lệch quá biên độ trong một cửa sổ thời gian. Biên độ và cửa sổ là tham số rủi ro, chưa hard-code. Khi chạm ngưỡng, thị trường chuyển `halt`, lệnh mới bị từ chối, lệnh mở giữ nguyên. Người trực quyết định mở lại, chuyển chỉ rút, hay hủy hàng loạt.

Chưa có số đo độ sâu thì chưa đặt cam kết thanh khoản với khách.

## 4. Hạn mức rút

Mỗi tài sản có hạn mức một lệnh, hạn mức ngày của một tài khoản, hạn mức ngày của ví nóng, và hạn mức ngày của ví ấm. Vượt nóng thì lên ấm. Vượt ấm thì chỉ buổi ký lạnh.

Rút qua API tắt mặc định. Bật quyền rút trên một khóa API là hành động có nhật ký của chính khách, và vẫn chịu cùng hạn mức.

Tài khoản `restricted` có thể bị đưa hạn mức rút về không mà vẫn giữ số dư.

## 5. Tự doanh

Sổ nhà cái là một tài khoản nội bộ.

- Cùng cổng đặt lệnh với khách, sau khi đã qua tick, lot và trần.
- Có hạn mức vị thế và hạn mức tồn kho do rủi ro đặt.
- Không đọc hàng chờ rút, không đọc hồ sơ KYC, không đọc sổ lệnh trước khi lệnh vào hàng.
- Không được tự khớp với tài khoản khách cùng chủ sở hữu hưởng lợi.
- Bot trong `apps/bots` chỉ trỏ vào tài khoản này. Bot phản chiếu sổ ngoài không được đưa giá sàn khác thành lệnh khách trên sổ Việt Nam khi chưa có quyết định niêm yết và vốn thật nằm trên sổ `house`.

Lỗ tự doanh không được bù bằng cách sửa số dư khách.

## 6. Giám sát giao dịch

Hệ thống tạo cảnh báo. Tuân thủ đóng cảnh báo. Cảnh báo không tự khóa số dư, trừ các quy tắc đã viết sẵn là được phép chuyển `restricted` hoặc chặn rút.

Mẫu tối thiểu giai đoạn D:

| Mẫu                          | Tín hiệu                                                                                                |
| ---------------------------- | ------------------------------------------------------------------------------------------------------- |
| Tự khớp gián tiếp            | Nhiều tài khoản cùng chủ sở hữu hưởng lợi, hoặc cùng thiết bị, khớp qua lại trong cửa sổ ngắn           |
| Đặt và hủy dày một phía      | Tỷ lệ hủy trên một phía của một tài khoản vượt ngưỡng trong cửa sổ ngắn, trong lúc giá đi theo hướng đó |
| Đẩy giá bằng lệnh nhỏ        | Chuỗi khớp nhỏ liên tiếp làm giá vượt biên độ mà độ sâu phía đối diện mỏng                              |
| Rút ngay sau nạp rủi ro      | Ghi có từ nguồn đang nằm trong hồ sơ sàng lọc rồi rút trong cửa sổ ngắn                                 |
| Nhiều tài khoản một thiết bị | Nhiều tài khoản dùng chung thiết bị hoặc cùng cụm IP mà không thuộc cùng một tổ chức đã khai            |
| Vòng nạp rút                 | Nạp và rút lặp với ít hoặc không có giao dịch, gần ngưỡng thu thập người thụ hưởng                      |

Ngưỡng của từng mẫu là tham số tuân thủ. Đổi ngưỡng ghi nhật ký. Cảnh báo lưu cả khi kết luận là không đáng ngờ.

Khách không nhận thông báo rằng một mẫu đang được báo cáo ra cơ quan. Khách có thể nhận thông báo tài khoản bị hạn chế, với lý do mức khách được phép biết theo pháp chế.

## 7. Xung đột và khiếu nại

Khiếu nại có mã, thời hạn, người xử lý và kết quả. Người xử lý không phải người bị khiếu nại nếu khiếu nại nhắm vào một hành động vận hành.

Quy trình khiếu nại thuộc nhóm phải đăng trên website. Quảng cáo và trả lời khách không được nói khác quy trình đã đăng.

## 8. Việc rủi ro phải chốt bằng số

Trước khi một tài sản vào trạng thái `trading` trên sổ vận hành:

1. Số xác nhận nạp và biên theo dõi reorg.
2. Hạn mức nóng, ấm, lạnh và hạn mức một tài khoản.
3. `max_slippage_bps` và biên ngắt giá.
4. Ngưỡng lệch đối soát.
5. Ngưỡng các mẫu giám sát.
6. Danh sách địa chỉ lưu ký đã đối soát thử bằng tiền thật của chính sàn, số lượng nhỏ, trước khi nhận tiền khách.

Chưa đủ sáu mục thì tài sản ở lại `pending_notice` hoặc môi trường thử.
