# 03. SRS / PRD

Tài liệu này liệt kê yêu cầu chức năng và phi chức năng của toàn hệ thống, gắn với giai đoạn trong [khung sản phẩm](../spec/00-khung-san-pham.md). Yêu cầu đánh dấu “đã có” là hành vi repo đang bảo vệ. Yêu cầu còn lại là việc phải làm trước mốc tương ứng.

Định danh yêu cầu giữ ổn định. Khi một yêu cầu đổi, sửa tại chỗ và ghi giai đoạn, không tái sử dụng mã cho việc khác.

## 1. Người dùng

| Mã     | Yêu cầu                                                                          | Giai đoạn                                 |
| ------ | -------------------------------------------------------------------------------- | ----------------------------------------- |
| PRD-U1 | Khách mở một tài khoản trên một sổ và theo dõi trạng thái hồ sơ                  | B                                         |
| PRD-U2 | Chỉ tài khoản `approved` đặt lệnh, nạp và rút                                    | B, siết ở C với tiền thật                 |
| PRD-U3 | Khách xem số dư khả dụng và số dư đang khóa, sổ lệnh của mình, lịch sử khớp      | Đã có dạng nội bộ; đổi sang tài khoản ở A |
| PRD-U4 | Khách thấy phí ước tính và thuế ước tính trước khi gửi lệnh bán                  | B                                         |
| PRD-U5 | Khách nạp và rút VND, nạp và rút tài sản mã hóa, xem trạng thái từng yêu cầu     | C                                         |
| PRD-U6 | Khách gửi khiếu nại và nhận mã theo dõi                                          | D                                         |
| PRD-U7 | Khách tạo khóa API với quyền tách: đọc, giao dịch, rút. Rút qua API tắt mặc định | Sau khi phiên ở giai đoạn A ổn định       |

## 2. Thị trường và lệnh

| Mã      | Yêu cầu                                                                                                          | Giai đoạn                                                                       |
| ------- | ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| PRD-M1  | Sổ lệnh trung tâm, ưu tiên giá rồi thời gian, khớp liên tục, khớp một phần                                       | Đã có                                                                           |
| PRD-M2  | Lệnh limit và market                                                                                             | Đã có                                                                           |
| PRD-M3  | Hủy một lệnh và hủy hết lệnh của chính chủ                                                                       | Đã có                                                                           |
| PRD-M4  | Cấm tự khớp cùng tài khoản                                                                                       | Đã có theo địa chỉ; chuyển sang `account_id` ở A; cùng chủ sở hữu hưởng lợi ở B |
| PRD-M5  | Thị trường có tick, lot, kích thước tối thiểu, phí maker và taker theo bps                                       | Đã có                                                                           |
| PRD-M6  | Lệnh market có giá bảo vệ và trần lệch. Không ăn hết độ sâu ngoài trần                                           | A                                                                               |
| PRD-M7  | Thêm `ioc`, `fok`, `post_only`                                                                                   | Sau A, trước E                                                                  |
| PRD-M8  | Sổ Việt Nam chỉ tạo được cặp có đồng báo giá VND                                                                 | B                                                                               |
| PRD-M9  | Thị trường có diện `any_verified` hoặc `foreign_only`                                                            | B                                                                               |
| PRD-M10 | Trạng thái thị trường: chờ báo cáo, đang giao dịch, chỉ được đặt làm maker, ngắt, chỉ rút, đã hủy niêm yết       | B thiết kế, D vận hành được                                                     |
| PRD-M11 | Niêm yết và rút niêm yết đều có gói đã gửi ba cơ quan trước khi đổi trạng thái giao dịch                         | D                                                                               |
| PRD-M12 | Rút niêm yết đi qua chỉ rút. Không xóa số dư                                                                     | D                                                                               |
| PRD-M13 | Phí lấy từ biểu giá có hiệu lực theo thời điểm. Lệnh lưu mã biểu giá lúc khớp. Đổi giá báo trước ít nhất 30 ngày | B                                                                               |
| PRD-M14 | Lệnh dừng và lệnh algo cần một thành phần giá ngoài vòng khớp                                                    | Sau E, dự án riêng                                                              |

## 3. Số dư, thuế, tiền pháp định

| Mã     | Yêu cầu                                                                                                      | Giai đoạn                            |
| ------ | ------------------------------------------------------------------------------------------------------------ | ------------------------------------ |
| PRD-L1 | Mọi thay đổi số dư là bút toán kép. Không component nào cộng trừ số dư ngoài sổ cái                          | A bắt đầu; đủ bộ sổ ở C              |
| PRD-L2 | Tiền, khối lượng, phí và thuế là số nguyên theo đơn vị nhỏ nhất. Cấm số thực trên đường này                  | Đã có `u128` và `NUMERIC(39,0)`; giữ |
| PRD-L3 | VND có `decimals = 0`                                                                                        | B                                    |
| PRD-L4 | Khấu trừ 0,1% trên giá trị khớp của lệnh bán đối với cá nhân và tổ chức nước ngoài, sau khi pháp chế chốt    | B                                    |
| PRD-L5 | Tổ chức Việt Nam không bị khấu trừ 0,1%. Mỗi lệnh bán ghi lô giá vốn                                         | B                                    |
| PRD-L6 | Nạp VND chỉ ghi có khi khớp tên chủ tài khoản, số tài khoản và mã tham chiếu                                 | C                                    |
| PRD-L7 | Nhà đầu tư nước ngoài chỉ nạp rút qua đúng một tài khoản chuyên dùng                                         | C                                    |
| PRD-L8 | Tài khoản nhận tiền khách, tài khoản phí, tài khoản thuế và vốn nhà cái là các tài khoản ngân hàng khác nhau | C                                    |

## 4. Lưu ký

| Mã     | Yêu cầu                                                                                      | Giai đoạn |
| ------ | -------------------------------------------------------------------------------------------- | --------- |
| PRD-W1 | Nạp on-chain vào sổ tạm cho đến khi đủ xác nhận rồi mới ghi có                               | C         |
| PRD-W2 | Rút khóa số dư, sàng lọc địa chỉ đích, ký, phát, đủ xác nhận rồi mới đóng bút toán           | C         |
| PRD-W3 | Phần lớn tài sản khách nằm ở ví lạnh. Tỷ lệ nóng, ấm, lạnh là tham số rủi ro                 | C         |
| PRD-W4 | Lệch đối soát quá ngưỡng thì ngắt rút của riêng tài sản đó                                   | C         |
| PRD-W5 | Reorg làm giao dịch nạp mất đủ xác nhận thì đảo bút toán theo [spec ví](08-vi-blockchain.md) | C         |

## 5. An toàn vận hành và giám sát

| Mã     | Yêu cầu                                                                         | Giai đoạn                     |
| ------ | ------------------------------------------------------------------------------- | ----------------------------- |
| PRD-R1 | Ngắt một tài sản, một chiều rút, hoặc cả sổ mà không xóa lệnh mở                | D, cơ chế sổ lệnh từ A        |
| PRD-R2 | Hủy hàng loạt trả số dư khóa bằng bút toán                                      | A cho hủy; D cho nút vận hành |
| PRD-R3 | Hai người duyệt với rút trên ngưỡng và với thay đổi biểu phí                    | D                             |
| PRD-R4 | Giám sát các mẫu ở chính sách rủi ro và mở hồ sơ                                | D                             |
| PRD-R5 | Cổng vận hành tách khỏi ứng dụng khách, đăng nhập nhân sự, phân quyền theo việc | D                             |
| PRD-R6 | Bản sản xuất không đăng ký `/api/drip` và `/api/admin`                          | A                             |
| PRD-R7 | Sự cố công nghệ ảnh hưởng giao dịch của khách có bản công bố trong 24 giờ       | E, quy trình viết ở D         |

## 6. Bề mặt hiện có cần giữ

Các hành vi sau đã được kiểm thử và không được làm hỏng khi chuyển sang sổ cái:

- Khớp giá–thời gian và khớp một phần.
- Hủy lệnh.
- Cấm tự khớp.
- Phí maker trên người đặt trước, phí taker trên người ăn thanh khoản, tính bằng bps, làm tròn về không.
- Số dư không âm.
- Nến OHLCV trên ClickHouse không phải nguồn số dư.

Công thức khối lượng báo giá giữ nguyên:

```text
quote_amount = price_atoms * size_atoms / 10^base_decimals
```

Phí = `amount * bps / 10000`, làm tròn về không.

## 7. Yêu cầu phi chức năng

| Mã     | Hạng mục                         | Mức                                                                                                                             |
| ------ | -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| NFR-1  | Đúng số dư                       | Mỗi giao dịch sổ cái cân theo từng token. Đối soát ví và ngân hàng tự động. Lệch thì ngắt rút                                   |
| NFR-2  | Độ bền lệnh                      | Nhật ký bền trước khi sửa sổ trong bộ nhớ. Khôi phục được lệnh mở sau khi tiến trình chết                                       |
| NFR-3  | Độ trễ khớp                      | Đo từ lúc engine nhận lệnh đã hợp lệ đến lúc commit. Chưa cam kết với khách khi chưa có số đo                                   |
| NFR-4  | Một luồng khớp trong giai đoạn A | Khớp đồng thời nhiều thị trường chỉ làm sau khi có số đo                                                                        |
| NFR-5  | Cấp độ 4                         | Phân vùng, quản lý khóa, nhật ký tập trung, kiểm thử xâm nhập, quy trình thay đổi, ứng phó sự cố, thẩm định trước khi khai thác |
| NFR-6  | Lưu trú                          | Mọi dữ liệu sổ Việt Nam, gồm sao lưu và hàng đợi, nằm trên máy chủ tại Việt Nam                                                 |
| NFR-7  | Lưu giữ                          | 10 năm với nhóm dữ liệu Điều 15 khoản 2 điểm l                                                                                  |
| NFR-8  | Riêng tư                         | Mã hóa dữ liệu nhạy cảm, tách kho ảnh giấy tờ, truy cập theo vai trò                                                            |
| NFR-9  | Tiếp tục kinh doanh              | Diễn tập phục hồi PostgreSQL. Diễn tập mất ví nóng trước khi nhận tiền thật                                                     |
| NFR-10 | Quan sát                         | Độ sâu sổ lệnh, độ trễ khớp, hàng rút, lệch đối soát, lỗi ngân hàng và chain. Cảnh báo có người trực                            |
| NFR-11 | Bí mật                           | Khóa ví, sao kê, hồ sơ KYC và `.env` không vào git hoặc ảnh container                                                           |
| NFR-12 | Tách sổ                          | Một khách không dùng số dư, khóa API hay phiên của sổ này để đặt lệnh trên sổ kia                                               |
| NFR-13 | Ưu tiên hủy                      | Trên cùng một tài khoản, lệnh hủy đã vào hàng được xử lý trước lệnh đặt mới còn trong hàng                                      |

## 8. Ngoài yêu cầu của bản này

- Ứng dụng di động riêng. Web hiện tại là kênh khách đến hết giai đoạn E.
- Cam kết độ trễ với khách.
- Nối thanh khoản với sàn khác.
- Mẫu tờ khai thuế chi tiết.

## 9. Cách nhận một yêu cầu mới

Yêu cầu mới phải ghi mã, giai đoạn, và sổ áp dụng. Yêu cầu đụng số dư mà không có bút toán, hoặc đụng sổ Việt Nam mà thanh toán không phải VND, bị từ chối. Yêu cầu đụng đòn bẩy trên sổ Việt Nam bị từ chối.
