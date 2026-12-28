# 01. BRD và phân tích pháp lý / giấy phép

Tài liệu này trả lời ba câu: sàn làm gì, làm ở pháp nhân nào, và việc đó có nằm trong diện được phép của thí điểm Việt Nam hay không.

Không phải tư vấn pháp lý. Văn bản neo và ngày chốt nằm ở [khung sản phẩm](../spec/00-khung-san-pham.md). Trước khi nộp hồ sơ hoặc nhận tiền thật, pháp chế đối chiếu bản gốc và ý kiến của Ủy ban Chứng khoán Nhà nước, Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an.

## 1. Mục tiêu kinh doanh

Đưa repo hiện tại thành sàn giao ngay tài sản mã hóa, có sổ lệnh trung tâm, lưu ký, nạp rút, định danh, giám sát, thuế và báo cáo quản lý nhà nước.

Một mã nguồn, nhiều sổ sách. Sổ Việt Nam và sổ nước ngoài không dùng chung số dư, không dùng chung hàng chờ rút, không khớp lệnh chéo. Khách muốn chuyển tài sản giữa hai sổ thì rút khỏi sổ nguồn và nạp vào sổ đích.

## 2. Làm gì

Phạm vi giấy phép Việt Nam theo Nghị quyết 05/2025/NQ-CP, Điều 3 khoản 3, gồm bốn việc. Thứ tự làm:

| Việc                              | Sổ Việt Nam                        | Quyết định sản phẩm                                                                                  |
| --------------------------------- | ---------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Tổ chức thị trường giao dịch      | Bắt buộc cho bản vận hành          | Sổ lệnh trung tâm, giao ngay, đồng thanh toán VND                                                    |
| Lưu ký tài sản mã hóa             | Bắt buộc, vì sàn giữ tài sản khách | Ví nóng, ấm, lạnh; đối soát với sổ cái                                                               |
| Tự doanh                          | Có, sổ riêng                       | Tạo thanh khoản bằng vốn nhà cái, cùng luật khớp với khách, có hạn mức và kiểm soát xung đột lợi ích |
| Nền tảng phát hành tài sản mã hóa | Giai đoạn sau                      | Chỉ chào bán và chỉ khớp giữa nhà đầu tư nước ngoài                                                  |

Sản phẩm khách nhìn thấy trên sổ Việt Nam: mở một tài khoản, nộp hồ sơ, nạp và rút VND, nạp và rút tài sản mã hóa đã được niêm yết, đặt và hủy lệnh, xem sổ lệnh và đồ thị, nhận sao kê phí và thuế, gửi khiếu nại.

## 3. Không làm trên sổ Việt Nam

Những việc sau nằm ngoài thí điểm. Đưa vào sổ Việt Nam là lệch khung, kể cả khi code làm được.

- Phái sinh, đòn bẩy, cho vay ký quỹ, staking, sản phẩm cấu trúc, sao chép lệnh, chương trình môi giới.
- Cặp thanh toán không phải VND. USDT và USDC nếu được đưa vào thì là tài sản cơ sở, mua bán bằng VND, và phải được báo cáo khi lựa chọn niêm yết.
- Khớp lệnh giữa sổ Việt Nam và sổ nước ngoài, hoặc bút toán nội bộ xuyên pháp nhân.
- Đúc số dư. `drip` và faucet admin chỉ tồn tại sau cờ biên dịch của môi trường thử.
- Lấy độ sâu của sàn nước ngoài, gồm bot phản chiếu Hyperliquid, rồi biến thành lệnh của khách trên sổ Việt Nam khi chưa có quyết định niêm yết và vốn tự doanh thật.
- Quảng cáo khác với nội dung đã công bố trên website.

Phái sinh và đòn bẩy chỉ được xét ở pháp nhân nước ngoài khi giấy phép sở tại cho phép, thành dự án riêng, không nới luật của sổ Việt Nam.

## 4. Làm ở đâu

```text
Mã nguồn exchange
├── Sổ VN    pháp nhân Việt Nam, Bộ Tài chính cấp phép
│            đồng thanh toán VND
│            dữ liệu, sao lưu và hàng đợi tại Việt Nam
│            hệ thống đạt cấp độ 4 trước khi khai thác
└── Sổ INTL  mỗi pháp nhân một giấy phép sở tại
             đồng thanh toán theo giấy phép đó
             không đọc số dư và hàng chờ của sổ VN
```

Bot trong `apps/bots` chỉ được gắn vào khách hàng nội bộ của đúng sổ mà bot đó phục vụ. Hồ sơ định danh có thể dùng lại nếu khách đồng ý chuyển dữ liệu. Số dư không dùng lại.

## 5. Được phép không

Câu trả lời phụ thuộc vào việc và vào sổ. Chưa có giấy phép thì chưa nhận tiền thật, kể cả khi phần mềm đã chạy.

| Câu hỏi                                                                                | Kết luận để lập kế hoạch                                                                                  |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| Giao ngay tài sản mã hóa bằng VND tại pháp nhân Việt Nam được cấp phép                 | Nằm trong bốn việc của thí điểm, nếu đáp ứng Điều 8 và các điều kiện vận hành của NQ 05                   |
| Người Việt Nam mua bán tài sản mã hóa họ đang nắm                                      | Điều 7 cho phép lưu ký, mua, bán. Không suy ra quyền phát hành mới cho nhà đầu tư trong nước              |
| Phát hành tài sản mới trên nền tảng của sàn                                            | Chỉ chào bán cho nhà đầu tư nước ngoài, chỉ khớp giữa nhà đầu tư nước ngoài                               |
| Nhà đầu tư nước ngoài                                                                  | Mua bán bằng một tài khoản chuyên dùng VND tại một ngân hàng được phép. Mọi lệnh chuyển tiền ghi mục đích |
| Nhận khách trước khi có giấy phép, tài khoản ngân hàng tách biệt và thẩm định cấp độ 4 | Không đưa vào vận hành                                                                                    |
| Giữ tiền khách chung với vốn sàn hoặc vốn tự doanh                                     | Không. Tách tài sản là điều kiện vận hành                                                                 |
| Thu một khoản không có trong biểu phí đã công bố                                       | Không. Đổi biểu phí báo khách ít nhất 30 ngày                                                             |

## 6. Cổng cấp phép, không phải tính năng phần mềm

Các điều kiện sau chặn việc khai thác. Spec ghi chúng là cổng ra, không biến chúng thành ticket code.

- Vốn điều lệ đã góp tối thiểu 10.000 tỷ đồng bằng VND.
- Tối thiểu 65% vốn do tổ chức góp, trong đó trên 35% do ít nhất hai tổ chức thuộc nhóm ngân hàng thương mại, chứng khoán, quản lý quỹ, bảo hiểm hoặc công nghệ.
- Nhà đầu tư nước ngoài không quá 49% vốn.
- Tổng giám đốc, giám đốc công nghệ và định biên nhân sự an toàn thông tin cùng chứng chỉ hành nghề chứng khoán đúng điều kiện.
- Hệ thống đạt cấp độ 4 trước khi khai thác. Luật An ninh mạng 116/2025/QH15 hiệu lực 01/07/2026, cùng pháp luật an toàn thông tin mạng.
- Hồ sơ nộp theo Quyết định 96/QĐ-BTC ngày 20/01/2026.
- Sau khi được cấp, phải vận hành trong 30 ngày, trừ bất khả kháng.

## 7. Luật sản phẩm của sổ Việt Nam

Vi phạm một điều dưới đây thì bản đó không được đưa vào vận hành.

**Đồng thanh toán là VND.** Cặp niêm yết có dạng `TAI_SAN/VND`.

**Một khách hàng, một tài khoản tại sàn này.** Khách được mở tài khoản ở nhiều tổ chức được cấp phép. Tại sàn này chỉ một tài khoản.

**Tách tài sản.** Tiền và tài sản mã hóa của khách tách khỏi tài sản của sàn, kể cả sổ tự doanh.

**Định danh trước khi giao dịch.** Chỉ tài khoản đã duyệt được đặt lệnh, nạp và rút. Giao dịch không thường xuyên từ mức tương đương 1.000 USD vẫn phải nhận biết khách hàng, theo Luật Phòng, chống rửa tiền 14/2022/QH15. Chi tiết nằm ở [chính sách KYC/AML](02-chinh-sach-kyc-aml.md).

**Hai lớp tài sản.** Tài sản sàn lựa chọn để đưa vào giao dịch khác với tài sản do tổ chức Việt Nam phát hành trên nền tảng. Bộ khớp lệnh phải biết diện nhà đầu tư của từng thị trường: `any_verified` hoặc `foreign_only`.

**Phí chỉ thu theo biểu giá đã công bố.** Lệnh lưu mã biểu phí tại thời điểm khớp. Không phát sinh khoản thu ngoài biểu giá.

**Lưu trữ tại Việt Nam ít nhất 10 năm:** lịch sử giao dịch; người khởi tạo và người thụ hưởng gồm tối thiểu họ tên, địa chỉ, địa chỉ ví; lịch sử thiết bị hoặc địa chỉ IP; thông tin thiết bị; hồ sơ mở tài khoản; tài khoản ngân hàng liên kết.

**Báo cáo.** Ngày 10 hàng tháng, tình hình thị trường tháng trước gửi Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an. Niêm yết hoặc rút một tài sản phải báo ba cơ quan này. Sự cố công nghệ ảnh hưởng giao dịch của khách phải công bố trong 24 giờ.

**Thuế, theo Thông tư 32/2026/TT-BTC.** Chuyển nhượng và kinh doanh tài sản mã hóa không chịu VAT. Cá nhân nộp TNCN 0,1% trên giá chuyển nhượng từng lần. Tổ chức nước ngoài nộp TNDN 0,1% trên doanh thu chuyển nhượng từng lần. Tổ chức Việt Nam nộp TNDN 20% trên thu nhập, không theo thuế suất 0,1%. Doanh thu dịch vụ của sàn chịu TNDN 20%. Cách thu đề xuất: khấu trừ tại lệnh bán đối với cá nhân và tổ chức nước ngoài; tổ chức Việt Nam ghi sổ giá vốn. Pháp chế phải chốt trước khi phát hành bản tính thuế.

**Bên thứ ba không gỡ trách nhiệm của sàn** khi sự cố hoặc tranh chấp xảy ra. Ngân hàng, hãng KYC, cloud và bot tạo thanh khoản là bên xử lý hoặc bên hỗ trợ. Hợp đồng và kiến trúc phải cho phép sàn giải trình, xuất dữ liệu và bồi thường khi mất tài sản do hệ thống mất an toàn. Sổ Việt Nam không ủy thác khóa ký/ví nhúng cho Turnkey hay SaaS ngoài lãnh thổ.

## 8. Người dùng và bên liên quan

| Bên                    | Việc của họ với sản phẩm                                                                        |
| ---------------------- | ----------------------------------------------------------------------------------------------- |
| Khách cá nhân Việt Nam | Một tài khoản, thanh toán bằng tài khoản đứng tên chính mình                                    |
| Khách nước ngoài       | Một tài khoản, tiền qua đúng một tài khoản chuyên dùng                                          |
| Tổ chức                | Hồ sơ pháp nhân, người đại diện, chủ sở hữu hưởng lợi, nghị quyết ủy quyền                      |
| Sổ tự doanh            | Khách nội bộ, hạn mức riêng, không xem hàng chờ rút hay danh tính khách                         |
| Vận hành               | Duyệt KYC, duyệt rút, niêm yết, ngắt thị trường, đối soát, khiếu nại                            |
| Pháp chế và tuân thủ   | Sàng lọc, báo cáo đáng ngờ, công bố, chốt tham số thuế và ngưỡng                                |
| Cơ quan quản lý        | Cấp phép, báo cáo tháng, thẩm định cấp độ 4, báo cáo tài khoản chuyên dùng từ phía ngân hàng    |
| Ngân hàng được phép    | Tài khoản tách biệt cho tiền khách, tài khoản phí, thuế, vốn nhà cái là các tài khoản khác nhau |

## 9. Hiện trạng so với bài toán

Repo đang là sàn giao ngay nội bộ. Người dùng là một địa chỉ ví. API đọc số dư nhận địa chỉ không kiểm tra chữ ký. Số dư là hai cột trên bảng `balances`, chưa phải sổ cái. Chưa có nạp, rút, VND, KYC, giám sát, nhật ký bất biến đủ 10 năm. Matching engine một luồng, chưa có nhật ký phục hồi. Chi tiết khoảng trống nằm ở mục 2 của khung sản phẩm.

Bản này chưa đủ điều kiện nhận tiền thật và chưa đủ để đưa vào hồ sơ kỹ thuật của giấy phép. Mốc hồ sơ kỹ thuật là hết giai đoạn D trong khung. Mốc nhận khách thật là giai đoạn E, sau giấy phép, tài khoản ngân hàng tách biệt, thẩm định cấp độ 4 và diễn tập phục hồi.

## 10. Tiêu chí thành công của bản vận hành thí điểm

- Đối soát ngày không lệch giữa sổ cái, ví và tài khoản ngân hàng khách.
- Báo cáo tháng gửi đúng hạn.
- Một cuộc diễn tập sự cố công nghệ tạo được bản công bố trong 24 giờ.
- Một khách không dùng số dư, khóa API hay phiên của sổ này để đặt lệnh trên sổ kia.

## 11. Việc pháp chế còn phải chốt

1. Khấu trừ tại lệnh bán có đúng là cách thu 0,1% không, và cách làm tròn đến đồng.
2. Phí giao dịch của sàn có chịu VAT hay không. Thuế suất VAT trên phí là tham số, mặc định theo kết luận này.
3. Ngưỡng thu thập người thụ hưởng khi rút, và nguồn tỷ giá để quy đổi ngưỡng 1.000 USD.
4. Danh sách tài sản đầu tiên xin đưa vào giao dịch, khác với tài sản sẽ phát hành.
5. Ngân hàng đối tác cho tiền khách Việt Nam và cho tài khoản chuyên dùng.
6. Cụm đa chữ ký hoặc HSM nào giữ ví lạnh, và ai giữ mảnh khóa. Chính sách nằm ở [kiến trúc bảo mật](05-kien-truc-bao-mat.md).
7. Dùng nhà cung cấp KYC hay tự đối chiếu căn cước. Dữ liệu gốc vẫn lưu tại Việt Nam và sàn vẫn chịu trách nhiệm.

Gọi vốn đủ 10.000 tỷ đồng, cơ cấu cổ đông và tuyển đủ nhân sự là việc của pháp nhân, không phải việc của spec phần mềm.
