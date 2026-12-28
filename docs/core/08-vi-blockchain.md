# 08. Ví và tích hợp blockchain

Sổ Việt Nam giữ tài sản mã hóa của khách. Tài liệu này là quy tắc nạp, rút, node, số xác nhận và reorg. Chưa có code nạp rút trong repo. Không làm các việc này trước khi sổ cái giai đoạn A đóng.

Khóa và tỷ lệ nóng, ấm, lạnh nằm ở [kiến trúc bảo mật](05-kien-truc-bao-mat.md). Bút toán nằm ở [sổ cái](07-ledger.md).

## 1. Nguyên tắc

1. Chain không ghi số dư khách. Chain là nguồn sự kiện. Sổ cái ghi có hoặc ghi nợ sau khi sự kiện đạt quy tắc của tài liệu này.
2. Mỗi địa chỉ nạp gắn với một tài khoản trên một sổ. Không có địa chỉ nạp dùng chung cho nhiều khách.
3. Chưa đủ xác nhận thì tiền nằm ở `suspense`, chưa đặt lệnh được và chưa rút được.
4. Đã phát rút lên mạng thì không phát lại cùng một nghiệp vụ bằng một giao dịch thứ hai, trừ khi giao dịch trước đã được coi là chết theo quy tắc mục 6 và đã có quyết định vận hành.
5. Lệch đối soát thì ngắt rút tài sản đó trước, rồi mới điều tra.
6. Phí mạng là chi phí vận hành, hạch toán riêng, không lấy từ số dư khách ngoài quy tắc đã công bố.

## 2. Node

Mỗi tài sản niêm yết có ít nhất hai nguồn đọc khối độc lập trước khi ghi có tiền thật. Một nguồn có thể là node do sàn chạy. Nguồn còn lại không được là bản sao của cùng node đó.

Ghi có chỉ xảy ra khi các nguồn đang dùng thống nhất về hash giao dịch, số xác nhận và số tiền. Lệch giữa các nguồn thì khoản nạp ở lại `suspense` và mở hồ sơ. Không lấy nguồn nào “trông đúng hơn” để ghi có bằng tay trong cùng phiên trực.

Dịch vụ phát giao dịch rút dùng node khác với tiến trình nhận lệnh. Node này không giữ khóa lạnh.

Theo dõi tối thiểu: độ cao khối, độ trễ so với nguồn còn lại, số giao dịch đang `suspense`, số giao dịch đã phát chưa đủ xác nhận.

## 3. Số xác nhận

Số xác nhận là tham số theo từng tài sản, do rủi ro đặt trước khi niêm yết, lưu cùng cấu hình tài sản. Không nằm rải trong code khớp lệnh.

Giá trị khởi điểm để rủi ro xem, chưa phải quyết định vận hành:

| Họ mạng   | Mức khởi điểm để đem ra chốt                                          |
| --------- | --------------------------------------------------------------------- |
| Bitcoin   | 3 xác nhận cho ghi có nội bộ thử; 6 trước tiền thật                   |
| EVM       | 12 xác nhận cho thử; 64 trước tiền thật nếu mạng có lịch sử reorg sâu |
| Mạng khác | Không niêm yết cho đến khi có số viết thành quyết định                |

Đổi số xác nhận không sửa các khoản đã đóng. Khoản đang `suspense` dùng số đang hiệu lực tại thời điểm xét.

## 4. Nạp

1. Khách nhận một địa chỉ mới hoặc một địa chỉ đã gắn với tài khoản của mình. Memo hoặc tag, nếu mạng yêu cầu, là một phần của định danh khoản nạp.
2. Dịch vụ chain thấy giao dịch tới địa chỉ đó thì ghi nhận: hash, chỉ số, số tiền, số xác nhận hiện tại, tài sản. Bút toán vào `suspense` khi giao dịch đã có trên khối mà các nguồn thống nhất. Chưa thấy trên khối thì chỉ theo dõi, chưa ghi sổ.
3. Đủ số xác nhận và khớp đúng một tài khoản: chuyển `suspense` sang `client_available`.
4. Không khớp tài khoản, sai memo, hoặc dưới ngưỡng bụi đã công bố: ở lại hàng tra soát. Ngưỡng bụi và cách gom phải nằm trong phần đã công bố trước khi áp dụng.
5. Sai tài sản gửi tới địa chỉ của tài sản khác: không tự quy đổi. Hồ sơ tra soát, trả lại nếu mạng cho phép và nếu khách đã được định danh, theo quyết định vận hành.

Ghi có xong vẫn tiếp tục đếm xác nhận đến một biên sâu hơn biên ghi có, để phát hiện reorg. Biên này cũng là tham số của tài sản.

## 5. Rút

1. Khách tạo yêu cầu với địa chỉ đích và, nếu trên ngưỡng, người thụ hưởng đủ họ tên, địa chỉ, địa chỉ ví. Thiếu dữ liệu thì dừng.
2. Sàng lọc địa chỉ đích. Trùng hồ sơ cấm vận thì dừng.
3. Kiểm tra hạn mức một lệnh, hạn mức ngày, hạn mức tài khoản và trạng thái tài khoản.
4. Bút toán `client_available` sang `client_locked`.
5. Hàng chờ. Dưới ngưỡng nóng và trong hạn mức nóng: dịch vụ ký nóng được ký. Trên ngưỡng đó: hàng ấm, hai người. Vượt cả ấm: chỉ đi từ lạnh theo buổi ký, không đi từ nóng.
6. Sau khi ký, lưu hash đã phát và chuyển sổ theo bút toán `withdrawal_broadcast`.
7. Đủ xác nhận thì đóng yêu cầu. Phí mạng thực tế ghi vào sổ vận hành.
8. Khách hủy được khi yêu cầu chưa ký. Đã ký thì không hủy trên sổ cho đến khi giao dịch được phân loại là đã chết hoặc đã đủ xác nhận.

Một yêu cầu rút có một định danh nghiệp vụ. Ký lại cùng định danh phải ra cùng một giao dịch đã lưu, không tạo giao dịch mới.

## 6. Reorg và giao dịch chết

**Nạp đã ghi có rồi biến mất hoặc không còn đủ xác nhận.** Đảo bằng bút toán: nợ `client_available` nếu còn đủ, nếu không đủ thì nợ phần còn lại và chuyển tài khoản sang `restricted` cho đến khi khách bù hoặc khoản nạp xuất hiện lại. Không xóa dòng sổ cái cũ. Nếu khoản đang bị khóa trong lệnh mở, ngắt rút của tài sản và để engine xử lý theo số dư còn lại; không âm số dư projection.

**Nạp còn trong `suspense` rồi biến mất.** Đảo phần `suspense`. Khách chưa bao giờ thấy số này ở khả dụng.

**Rút đã phát, rồi giao dịch rơi khỏi chuỗi.** Đánh dấu yêu cầu là chưa xong, giữ `client_locked`, ngắt ký tự động của tài sản, và chỉ phát lại sau quyết định của người trực cùng người thứ hai. Phát lại dùng định danh nghiệp vụ mới trỏ về yêu cầu cũ, để hai hash không bị coi là hai lần rút.

**Rút đã đủ xác nhận rồi reorg sâu hơn biên đã chốt.** Xử lý như giao dịch rơi khỏi chuỗi. Mở hồ sơ sự cố. Không trừ thêm khách.

Hai nguồn khối lệch về một hash đang nằm trong sổ: ngắt ghi có và ngắt rút của tài sản cho đến khi các nguồn thống nhất hoặc người trực đã chọn nguồn theo quy trình đã duyệt từ trước, không chọn tại thời điểm sự cố.

## 7. Đối soát ví

Ít nhất mỗi giờ, và ngay trước mỗi lô ký:

```text
tổng client_available + client_locked + client_custody
  + phần khách trong suspense
  - withdrawal_broadcast chưa đóng
  so với tổng số dư các địa chỉ lưu ký
```

Phí mạng đã trả từ ví nóng nhưng chưa hạch toán là khoản treo được nêu tên, không phải chỗ giấu lệch.

Lệch quá ngưỡng của tài sản thì ngắt rút tài sản đó. Ngưỡng bằng không là mặc định cho đến khi rủi ro viết một biên độ khác, ví dụ phí mạng chưa kịp ghi.

Đối soát không tự chuyển tiền giữa nóng và lạnh. Việc bổ sung ví nóng là một lệnh chuyển nội bộ có hai người duyệt, có bút toán, và không đi qua tài khoản khách.

## 8. Những gì không làm

- Không ghi có vì một giao dịch còn nằm trong mempool.
- Không cho khách chọn số xác nhận thấp hơn cấu hình.
- Không quét khóa hoặc seed để “kiểm tra số dư”.
- Không dùng bot phản chiếu sổ sàn khác như một nguồn nạp.
- Không đưa ví của sổ này vào sổ kia.
