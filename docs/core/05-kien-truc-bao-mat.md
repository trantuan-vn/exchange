# 05. Kiến trúc bảo mật và mô hình đe dọa

Tài liệu này đặt biên tin cậy, tài sản phải bảo vệ, và chính sách khóa. Nó dùng để thiết kế và để thẩm định. Không phải hướng dẫn thực hiện tấn công, không có trình tự khai thác.

Mục tiêu của sổ vận hành là đủ hồ sơ cho cấp độ 4 trước khi khai thác: phân vùng, quản lý khóa, nhật ký tập trung, kiểm thử xâm nhập, quy trình thay đổi, ứng phó sự cố. Kiểm thử xâm nhập là hợp đồng với đơn vị được phép, trên phạm vi đã viết, không làm trong repo này.

## 1. Tài sản

| Tài sản                           | Hậu quả nếu mất                                |
| --------------------------------- | ---------------------------------------------- |
| Khóa ví lạnh và mảnh đa chữ ký    | Mất tài sản khách hàng                         |
| Khóa ký ví nóng                   | Rút vượt hạn mức cho đến khi ngắt              |
| Sổ cái và lệnh mở                 | Sai số dư, không khôi phục được phiên          |
| Hồ sơ KYC, ảnh giấy tờ, sinh trắc | Lộ dữ liệu nhạy cảm                            |
| Phiên nhân sự cổng vận hành       | Duyệt rút hoặc đổi cấu hình trái phép          |
| Khóa API của khách                | Đặt lệnh hoặc rút nếu quyền rút đang bật       |
| Nhật ký                           | Không giải trình được với khách và với cơ quan |
| Biểu phí và trạng thái thị trường | Thu sai tiền, giao dịch khi đang ngắt          |

Số dư trên bảng vật hóa không phải tài sản độc lập. Sai bảng đó mà sổ cái còn nguyên thì sửa bằng cách dựng lại từ sổ cái.

## 2. Biên tin cậy

```text
Internet
  │  TLS, WAF, giới hạn tốc độ
  ▼
Cổng công khai: web, REST, WebSocket
  │  phiên hoặc chữ ký; không tin user_address trong body
  ▼
Cổng vào lệnh và cổng vận hành, hai cổng tách nhau
  │
  ├── tiến trình khớp và sổ cái, không giữ khóa ví
  ├── dịch vụ lưu ký, có quyền ký trong hạn mức
  └── kho hồ sơ KYC, mạng riêng

Ví ấm: hàng chờ ký, người duyệt
Ví lạnh: ngoài mạng ứng dụng, đa chữ ký
```

Những điều sau nằm ngoài biên tin cậy của tiến trình ứng dụng: body HTTP, khung WebSocket, sao kê ngân hàng chưa khớp, giao dịch chain chưa đủ xác nhận, bot, hãng KYC, và nhân sự một mình.

## 3. Mô hình đe dọa

Mỗi dòng là việc phải có kiểm soát. Không mô tả cách gây ra việc đó.

| Nhóm                 | Việc cần chặn                                                 | Kiểm soát                                                                                                                                                                                          |
| -------------------- | ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Giả danh             | Đọc hoặc đặt lệnh bằng cách khai địa chỉ người khác           | Phiên máy chủ hoặc chữ ký kiểm được. Body không chọn chủ. Hai kênh lệch tài khoản thì từ chối                                                                                                      |
| Leo quyền            | Khóa API chỉ có quyền đọc lại rút được tiền                   | Quyền tách. Rút qua API tắt mặc định. Rút trên ngưỡng cần hai người                                                                                                                                |
| Từ chối sửa sổ       | Sổ nhớ và database lệch sau khi tiến trình chết               | Nhật ký `received` trước khi khớp. Một commit cho sổ cái và lệnh. Sửa sổ nhớ sau commit                                                                                                            |
| Đúc số dư            | Route faucet hoặc câu lệnh cộng số dư trên bản vận hành       | Cờ `test-tools` mặc định tắt. Xóa hàm cộng trừ số dư trực tiếp. Ảnh vận hành không có route                                                                                                        |
| Ăn độ sâu            | Lệnh market khớp mọi mức giá                                  | Trần lệch và giá bảo vệ. Ngoài trần thì từ chối, không khóa số dư                                                                                                                                  |
| Tự khớp              | Một chủ đứng hai phía để tạo giá hoặc phí                     | Cấm cùng tài khoản. Từ giai đoạn có chủ sở hữu hưởng lợi, cấm cùng chủ                                                                                                                             |
| Lộ dữ liệu riêng     | Kênh WebSocket riêng đăng ký bằng địa chỉ người khác          | Kênh riêng chỉ gắn sau xác thực, với chính chủ. Băng công khai không có định danh hai bên                                                                                                          |
| Lệch lưu ký          | Ghi có khi chain chưa chắc, hoặc rút khi sổ cái và ví đã lệch | Xác nhận tối thiểu, sổ tạm, đối soát, ngắt rút khi lệch                                                                                                                                            |
| Reorg                | Giao dịch nạp biến mất sau khi đã ghi có                      | Theo dõi độ sâu xác nhận sau ghi có. Đảo bằng bút toán, chi tiết ở spec ví                                                                                                                         |
| Lạm dụng nội bộ      | Một nhân sự tự duyệt rút lớn hoặc sửa biểu phí                | Hai người. Nhật ký chỉ chèn. Vai trò xem KYC tách khỏi vai trò rút                                                                                                                                 |
| Mất khóa nóng        | Ký ngoài hạn mức ngày                                         | Trần ngày trên ví nóng, danh sách đích, ngắt ký tự động                                                                                                                                            |
| Mất khóa lạnh        | Ký được khi thiếu đủ số mảnh                                  | Đa chữ ký ngoài máy chủ ứng dụng. Không đủ số người thì không ký. Diễn tập mất mảnh                                                                                                                |
| Phụ thuộc bên thứ ba | Mất tài sản tại bên giữ khóa hoặc bên cloud                   | Sàn vẫn giải trình và bồi thường. Không dùng Turnkey/SaaS custody ngoài lãnh thổ cho sổ VN. Hợp đồng với bên còn lại phải xuất được dữ liệu. Khóa lạnh/MPC self-hosted không giao cho bên chạy web |
| Xuyên sổ             | Dùng phiên sổ Việt Nam gọi sổ nước ngoài                      | Triển khai, khóa và database tách. Không có bút toán xuyên pháp nhân                                                                                                                               |
| Niêm yết sai         | Đưa tài sản vào giao dịch trước khi báo cáo                   | Trạng thái `pending_notice` không nhận lệnh                                                                                                                                                        |

Kiểm thử xâm nhập phải phủ các biên ở bảng này trên môi trường diễn tập, với dữ liệu giả. Kết quả lưu ở hồ sơ cấp độ 4, không dán payload vào repo.

## 4. Danh tính và phiên

Đích giai đoạn A:

- Mở phiên bằng thông điệp ký `exchange.session.v1`, chữ ký EIP-191 `personal_sign`, cửa sổ thời gian 60 giây, nonce dùng một lần. Khóa ký do khách giữ trên thiết bị; không qua Turnkey/SaaS ngoài lãnh thổ.
- Token phiên là 32 byte ngẫu nhiên, trả một lần, lưu `sha256`, hết hạn tuyệt đối 12 giờ, không gia hạn ngầm.
- Lệnh không có phiên ký thông điệp `exchange.command.v1` trên hash của payload chuẩn.
- Hủy lệnh của người khác trả cùng mã với lệnh không tồn tại.

Đích sổ Việt Nam sau khi gỡ Turnkey trên frontend: đăng nhập WebAuthn/passkey, rồi cấp phiên máy chủ như trên; đường EIP-191 giữ cho API/ký lệnh nếu còn cần `signing_address`.

Giai đoạn B thay đường tự mở tài khoản bằng trạng thái duyệt. Yếu tố giữ khóa vẫn chứng minh người kiểm soát tài khoản đăng nhập, không thay hồ sơ KYC.

## 5. Chính sách quản lý khóa

### 5.1 Ba lớp ví của sàn

Tỷ lệ là tham số rủi ro, do bộ phận rủi ro đặt trước khi niêm yết từng tài sản. Không hard-code trong engine.

| Lớp  | Ký thế nào                                                             | Giữ bao nhiêu                   | Việc                                    |
| ---- | ---------------------------------------------------------------------- | ------------------------------- | --------------------------------------- |
| Nóng | Tự động, trong hạn mức ngày và hạn mức một lệnh                        | Phần nhỏ, đủ rút nhỏ            | Máy chủ ký không phải máy chủ nhận lệnh |
| Ấm   | Một người đề nghị, một người duyệt, hai vai trò khác nhau              | Phần bổ sung cho nóng theo lịch | Không ký từ laptop cá nhân              |
| Lạnh | Đa chữ ký, đủ số người theo quy chế, trên thiết bị ngoài mạng ứng dụng | Phần lớn tài sản khách          | Không tham gia rút thường               |

Khóa lạnh không nằm trên máy chủ ứng dụng, không nằm trong biến môi trường, không nằm trong ảnh container, không nằm trong kho mã.

### 5.2 Quy chế giữ mảnh

- Số người giữ mảnh và ngưỡng ký do pháp chế và rủi ro chốt trước giai đoạn C. Tối thiểu không có một người nào ký được một mình.
- Người giữ mảnh không đồng thời là người duy nhất vận hành hàng rút.
- Thay người giữ mảnh là một buổi ký có biên bản, có mặt đủ ngưỡng, và có nhật ký trên sổ cái vận hành.
- Mất một mảnh: ngắt rút tài sản đó, họp đủ ngưỡng còn lại, chuyển sang cụm khóa mới, rồi mới mở rút.
- Nghi một mảnh đã lộ: xử lý như mất mảnh. Không chờ chứng minh giao dịch trái phép đã lên mạng.

### 5.3 Khóa phía khách

Sổ Việt Nam không dùng Turnkey hay ví SaaS ngoài lãnh thổ. Đăng nhập dùng WebAuthn/passkey (hoặc khóa thiết bị tương đương) cộng phiên máy chủ. Nếu còn đường ký EIP-191 cho API, khóa ký do khách giữ trên thiết bị, không gửi sang vendor ngoài nước. Mất yếu tố xác thực là việc khôi phục tài khoản theo quy trình KYC, không phải việc xuất seed. Sàn không giữ bản sao seed của khách để “hỗ trợ đăng nhập”. Chi tiết custody onshore: `docs/spec/kien-truc-vault-kms-hsm-mpc-cex.md`.

## 6. Phân quyền vận hành

| Vai trò             | Được                                                    | Không được                                   |
| ------------------- | ------------------------------------------------------- | -------------------------------------------- |
| Duyệt KYC           | Xem hồ sơ, chuyển trạng thái trong ma trận chính sách   | Duyệt rút, giữ mảnh khóa                     |
| Duyệt rút           | Duyệt trong hạn mức vai trò của mình                    | Tự tạo và tự duyệt cùng một lệnh trên ngưỡng |
| Vận hành thị trường | Đổi trạng thái thị trường, hủy hàng loạt khi đang sự cố | Sửa số dư                                    |
| Đối soát            | Đọc sổ cái, ví, sao kê                                  | Sửa bút toán đã ghi                          |
| Tuân thủ            | Đọc hồ sơ giám sát, chặn rút, chuyển `restricted`       | Xóa cảnh báo                                 |
| Kỹ thuật            | Nhật ký kỹ thuật, triển khai theo quy trình thay đổi    | Xem ảnh giấy tờ, giữ mảnh khóa lạnh          |

Mọi hành động đổi quyền, đổi biểu phí, đổi trạng thái thị trường, duyệt rút và xem dữ liệu nhạy cảm ghi `audit_log` chỉ chèn. Role ứng dụng không có `UPDATE` và `DELETE` trên sổ cái và trên nhật ký.

## 7. Mạng và bí mật

- Sổ Việt Nam, gồm bản sao phục hồi, nằm trong lãnh thổ Việt Nam.
- Metric và cổng vận hành không lộ ra internet công cộng nếu chưa có lớp xác thực riêng.
- OpenAPI công khai của bản vận hành không chứa route faucet.
- Log ứng dụng không ghi token phiên, chữ ký còn hiệu lực, số định danh đầy đủ, ảnh giấy tờ, khóa riêng.
- Sao lưu database được mã hóa và được diễn tập phục hồi. Bản sao có cùng kiểm soát truy cập với bản chính.

## 8. Điều chưa được coi là xong

Có tài liệu này không có nghĩa là đã đạt cấp độ 4. Còn thiếu thẩm định của cơ quan có thẩm quyền, kiểm thử xâm nhập trên phạm vi đã chốt, nhật ký tập trung đang chạy, và diễn tập ở [runbook](12-runbook-ir-dr.md).
