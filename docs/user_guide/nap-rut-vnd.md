# Nạp và rút VND

Hướng dẫn này dành cho khách nạp và rút VND trên sổ Việt Nam. VND đi qua chuyển khoản ngân hàng. Sàn ghi có khi sao kê khớp tên chủ tài khoản, số tài khoản và nội dung chuyển khoản.

1. Liên kết tài khoản ngân hàng
2. Nạp VND vào sàn
3. Rút VND từ sàn về ngân hàng

## 1. Trước khi bắt đầu

| Việc | Giá trị |
| --- | --- |
| Trang ví của khách | http://localhost:3000/wallet |
| Trang tài khoản | http://localhost:3000/account |
| Tài sản | `VND` |
| Số lẻ | 0, nên `1` trên form là 1 đồng |

Bạn cần có:

- Tài khoản khách trên sàn với hồ sơ định danh đã được duyệt. Cách tạo tài khoản và nộp hồ sơ có trong [Hướng dẫn người dùng](../handover/03-huong-dan-nguoi-dung.md).
- Cổng VND đã được nhân sự bật: khai đủ ba tài khoản ở khung **Tài khoản ngân hàng của sàn** trên cổng nhân sự rồi bấm **Bật cổng VND**.

Mở đúng **http://localhost:3000**. Passkey gắn origin này.

Trên stack local, `just compose-vn-up` chạy `fiatd` và ngân hàng giả tại http://127.0.0.1:9093. Nhân sự chọn nguồn sao kê trên cổng **Tài sản**. Cách làm có trong [Cấu hình nguồn sao kê VND](../staff_guide/cau-hinh-nguon-sao-ke-vnd.md). Số dư VND chỉ tăng khi sao kê khớp tên, số tài khoản và mã tham chiếu.

## 2. Liên kết tài khoản ngân hàng

Khách trong nước liên kết tài khoản đứng tên mình. Khách nước ngoài dùng đúng một tài khoản chuyên dùng đã khai trên hồ sơ.

### Khách trong nước

1. Mở http://localhost:3000/account và đăng nhập.
2. Kéo tới khung **Ngân hàng**.
3. Điền các ô sau rồi bấm **Liên kết tài khoản**:

| Ô | Giá trị |
| --- | --- |
| Số tài khoản | 6 đến 20 chữ số |
| Tên chủ tài khoản | Đúng tên trên hồ sơ đã duyệt |
| Mã ngân hàng | Mã ngân hàng của bạn, ví dụ `VCB` |

Tên được so sau khi bỏ dấu và viết hoa, nên `Nguyễn Văn A` khớp `NGUYEN VAN A`. Tên lệch hồ sơ thì sàn báo **Tên chủ tài khoản không khớp hồ sơ đã duyệt.**

Bạn liên kết được nhiều tài khoản. Mỗi số chỉ gắn với một tài khoản trên sàn. Sau khi liên kết, danh sách chỉ hiện bốn chữ số cuối.

### Khách nước ngoài

Khi nộp hồ sơ, điền ô **Tài khoản chuyên dùng** bằng số tài khoản ngân hàng chuyên dùng, 6 đến 20 chữ số. Sau khi hồ sơ được duyệt, khung **Ngân hàng** hiện bốn chữ số cuối của tài khoản đó.

Nhà đầu tư nước ngoài có đúng một tài khoản chuyên dùng. Đổi tài khoản là nộp hồ sơ mới.

## 3. Nạp VND vào sàn

### Lấy thông tin chuyển khoản

1. Mở http://localhost:3000/wallet và đăng nhập.
2. Ở khối **Nạp và rút**, chọn `VND` rồi mở tab **Nạp**.
3. Bấm **Sao chép** ở ô **Số tài khoản nhận**. Đây là tài khoản tiền khách của sàn.
4. Bấm **Sao chép** ở ô **Nội dung chuyển khoản**. Mã có dạng `EX` cộng 10 ký tự, cấp một lần cho tài khoản của bạn và dùng lại cho mọi lần nạp.

Trang nhắc: **Chỉ ghi có khi tên chủ tài khoản, số tài khoản và nội dung khớp.**

Nếu trang báo **Chưa liên kết tài khoản ngân hàng.**, làm mục 2 trước.

### Chuyển khoản

1. Mở ứng dụng ngân hàng của tài khoản đã liên kết, hoặc của tài khoản chuyên dùng nếu bạn là nhà đầu tư nước ngoài.
2. Chuyển tới đúng **Số tài khoản nhận** vừa sao chép.
3. Dán đúng mã vào nội dung chuyển khoản. Nội dung được chứa thêm chữ, miễn là có đủ mã, ví dụ `nap tien EX7K2M9NPQRS`.
4. Gửi đúng số tiền bạn muốn nạp. VND không có số lẻ.

Trên stack local, mở http://127.0.0.1:9093. Mở tài khoản trên ngân hàng giả với đúng số đã liên kết và đúng tên trên hồ sơ đã duyệt. Dán mã `EX…` vào ô nội dung rồi bấm **Chuyển vào tài khoản tiền khách**.

Chuyển từ tài khoản khác, sai tên chủ, hoặc thiếu mã thì sàn không ghi có.

### Theo dõi trên sàn

Sàn ghi có sau khi đọc sao kê và khớp đủ ba yếu tố. Quay lại trang ví và xem số dư **Khả dụng** của `VND`.

Khoản nạp VND không hiện trong **Các khoản nạp** hay **Lịch sử chuyển**. Hai danh sách đó dành cho nạp tài sản mã hóa.

| Việc xảy ra | Ý nghĩa |
| --- | --- |
| Số dư **Khả dụng** tăng đúng số đã chuyển | Sao kê đã khớp. Bạn đặt lệnh hoặc rút được bằng số đó |
| Số dư chưa tăng | Sao kê chưa về, hoặc tên, số tài khoản, nội dung chưa khớp |

Sai một trong ba yếu tố thì tiền nằm chờ đối soát. Sàn không có nút ghi có tay. Báo nhân sự kèm số tiền, thời điểm chuyển và nội dung đã ghi.

## 4. Rút VND từ sàn về ngân hàng

### Chuẩn bị

- Khách trong nước đã liên kết ít nhất một tài khoản ở mục 2.
- Khách nước ngoài đã có tài khoản chuyên dùng trên hồ sơ đã duyệt.
- Số dư **Khả dụng** đủ số muốn rút.

### Gửi yêu cầu rút

1. Trên trang ví, chọn `VND` rồi mở tab **Rút**.
2. **Số lượng**: nhập số đồng, ví dụ `1000000`. Bấm **Khả dụng** nếu muốn rút hết số đang mở.
3. Khách trong nước chọn **Tài khoản nhận đã liên kết**, rồi nhập đủ số tài khoản khớp bốn chữ số cuối. Khách nước ngoài nhập đủ số tài khoản chuyên dùng.
4. **Mục đích chuyển**: 1 đến 140 ký tự, ví dụ `Rut tien ve tai khoan`.
5. Nếu hiện phần **Người thụ hưởng**, điền **Họ tên** và **Địa chỉ**. Ô **Địa chỉ** ở đây là nơi ở của người nhận. Phần này hiện khi lệnh rút tới ngưỡng khai báo, hoặc khi sàn chưa có tỷ giá để so ngưỡng.
6. Bấm **Rút VND**.

Số dư bị khóa ngay khi yêu cầu được nhận. Phần **Khả dụng** giảm, phần **Đang khóa** tăng cùng số đó.

### Theo dõi lệnh rút

Yêu cầu VND chuyển sang **Đã duyệt, chờ phát** ngay sau khi sàn nhận. Sàn chi về đúng tài khoản bạn đã nhập. Lệnh **Hoàn tất** khi sao kê báo đã chi đúng số.

| Trạng thái | Ý nghĩa |
| --- | --- |
| **Đã khóa số dư** | Sàn đã nhận yêu cầu |
| **Đã duyệt, chờ phát** | Sàn đang chờ ngân hàng chi |
| **Hoàn tất** | Tiền đã chi. Số khóa của lệnh này về 0 |
| **Đã hủy, đã mở khóa** | Bạn đã hủy. Số dư trở lại **Khả dụng** |
| **Từ chối, đã mở khóa** | Lệnh bị từ chối. Số dư trở lại **Khả dụng** |

Khi nút **Hủy yêu cầu** còn hiện, bạn hủy được để lấy lại số dư. Hủy được khi lệnh còn ở **Đã duyệt, chờ phát**.

Khi `fiatd` đã đọc nguồn sao kê, lệnh chi được gửi sang ngân hàng. Lần đọc sao kê sau chuyển lệnh sang **Hoàn tất** nếu ngân hàng báo đã chi đúng số.

## 5. Lỗi thường gặp

| Hiện tượng | Việc cần làm |
| --- | --- |
| **Nạp và rút mở khi hồ sơ được duyệt.** | Bấm **Mở hồ sơ** để nộp hồ sơ hoặc chờ nhân sự duyệt |
| **Cổng VND chưa bật trên sàn này.** | Nhờ nhân sự bật cổng VND |
| **Cổng VND chưa cấu hình đủ.** | Nhờ nhân sự khai đủ ba tài khoản ngân hàng của sàn rồi bật cổng |
| **Chưa đọc được mã tham chiếu.** | Tải lại trang. Nếu vẫn lỗi, kiểm tra cổng VND đã bật |
| **Tên chủ tài khoản không khớp hồ sơ đã duyệt.** | Điền đúng tên trên hồ sơ. Dấu và chữ hoa thường được bỏ qua |
| **Chưa liên kết tài khoản ngân hàng.** | Liên kết ở trang **Tài khoản** |
| **Nhà đầu tư nước ngoài chỉ chuyển từ tài khoản chuyên dùng đã khai trên hồ sơ** | Chuyển từ đúng số đã khai. Đổi số là nộp hồ sơ mới |
| Đã chuyển khoản nhưng số dư chưa tăng | Kiểm tra đã chuyển từ đúng tài khoản, đúng tên, và nội dung có đủ mã `EX…`. Nếu đúng cả ba, báo nhân sự |
| **Liên kết tài khoản ngân hàng ở trang Tài khoản trước khi rút.** | Làm mục 2 rồi mở lại tab **Rút** |
| **Nhập đủ số tài khoản, khớp ••••xxxx.** | Gõ lại đủ số, bốn chữ số cuối phải trùng tài khoản đã chọn |
| **Cần mục đích chuyển, từ 1 đến 140 ký tự.** | Điền ô **Mục đích chuyển** |
| **Cần đủ họ tên và địa chỉ người thụ hưởng, và đích phải trùng.** | Điền đủ phần **Người thụ hưởng** |
| **Đích không hợp lệ hoặc chưa liên kết.** | Rút về đúng tài khoản đã liên kết hoặc tài khoản chuyên dùng |
| **Tài khoản chuyên dùng trên hồ sơ không hợp lệ.** | Số trên hồ sơ phải có 6 đến 20 chữ số. Nộp hồ sơ mới nếu cần đổi |
| **Rút tài sản này đang tạm ngắt để đối soát. Số dư của bạn không đổi.** | Chờ nhân sự xử lý |
| Lệnh rút đứng ở **Đã duyệt, chờ phát** | Chờ `fiatd` gửi lệnh chi và đọc sao kê báo đã chi, rồi tải lại trang. Trên local, nhân sự phải chọn nguồn sao kê trước |

## 6. Lưu ý

- Chỉ chuyển từ tài khoản đứng tên bạn đã liên kết, hoặc từ tài khoản chuyên dùng nếu bạn là nhà đầu tư nước ngoài.
- Luôn dán mã `EX…` vào nội dung chuyển khoản. Thiếu mã thì sàn không ghi có.
- Chỉ rút về tài khoản đã liên kết hoặc tài khoản chuyên dùng.
- Không dùng số tài khoản nhận của môi trường local để chuyển tiền thật.

Để thử tài sản mã hóa, xem [Nạp và rút BTC bằng Sparrow](su-dung-sparrow.md) hoặc [Nạp và rút ETH bằng MetaMask](su-dung-metamask.md).
