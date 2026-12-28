# 12. Runbook, ứng phó sự cố và kế hoạch khôi phục

Tài liệu này là việc người trực làm khi hệ thống lệch hoặc dừng. Nó không thay giấy phép và không phải thông báo pháp lý đã duyệt. Mẫu công bố ra ngoài do pháp chế giữ. Người trực có trách nhiệm gọi đúng người và không nhận khách mới trong khi sổ đang lệch.

## 1. Vai trò khi có sự cố

| Vai trò             | Việc                                                                     |
| ------------------- | ------------------------------------------------------------------------ |
| Trực kỹ thuật       | Xác định mức, ngắt phần cần ngắt, giữ hiện trường log và dump            |
| Trực vận hành       | Trạng thái thị trường, thông báo nội bộ, hàng rút                        |
| Đối soát            | Chạy bất biến sổ cái, ví, ngân hàng. Là người được phép nói “sổ sạch”    |
| Tuân thủ            | Quyết định hạn chế tài khoản, không sửa số dư                            |
| Pháp chế            | Bản công bố và thông báo cơ quan nếu sự cố ảnh hưởng giao dịch của khách |
| Người giữ mảnh khóa | Chỉ vào khi sự cố đụng khóa. Không vào cuộc chỉ vì API chậm              |

Một người không vừa là người duy nhất kết luận sổ sạch, vừa là người tắt ngắt rút.

## 2. Mức sự cố

| Mức | Ví dụ                                                            | Việc ngay                                           |
| --- | ---------------------------------------------------------------- | --------------------------------------------------- |
| S1  | Lệch sổ cái với lệnh mở, nghi mất khóa, rút khi đối soát đã lệch | Ngắt cả sổ hoặc ngắt rút toàn bộ. Gọi người thứ hai |
| S2  | Một tài sản lệch ví hoặc reorg sâu, một thị trường giá vỡ biên   | Ngắt đúng tài sản hoặc đúng thị trường              |
| S3  | Nến chậm, một node lệch nhưng chưa ghi có, metric mất            | Giữ giao dịch nếu đối soát còn sạch. Mở hồ sơ       |
| S4  | Lỗi giao diện không đụng đặt lệnh và không đụng số dư            | Sửa theo quy trình thay đổi thường                  |

S1 và S2 ảnh hưởng giao dịch của khách thì đồng hồ 24 giờ để công bố bắt đầu từ lúc người trực xác nhận khách đang bị ảnh hưởng, không bắt đầu từ lúc sửa xong.

## 3. Ngắt

Dùng đúng mức ở [quản trị rủi ro](09-quan-tri-rui-ro.md).

Thứ tự khi chưa rõ tiền có lệch không:

1. Ngắt rút.
2. Ngắt đặt lệnh mới.
3. Giữ lệnh mở.
4. Chạy đối soát.
5. Chỉ hủy hàng loạt khi hai người quyết định và sổ đang ngắt.

Không sửa tay bảng số dư. Không xóa lệnh. Không chạy faucet để “bù” khách.

## 4. Các tình huống

### 4.1 Tiến trình engine chết

1. Giữ database. Không tạo database mới đè lên.
2. Khởi động lại cùng database. Engine nạp lệnh mở rồi phát lại `received` chưa có kết cục.
3. Nếu bất biến lệch, tiến trình phải tự thoát. Người trực không tắt kiểm tra đó để mở cửa.
4. Nếu engine không chịu mở cửa, giữ `halt`, lấy dump, gọi người viết sổ cái.
5. Khách gửi lại cùng `command_id` sau khi cửa đã mở. Không bảo khách đổi mã để “chạy lại cho chắc”.

Sổ đang chạy overlay prod của [spec scale](../spec/12-scale-k8s.md) thì đổi holder theo mục fencing của spec đó: standby đã ấm chỉ phát lại đuôi, không mở cửa trên sổ lệch. Pod, bus, replica, Redis và Vault chết mà sổ chưa lệch thì làm theo bảng suy hao của spec đó. Lệch sổ cái vẫn là S1 ở tài liệu này.

### 4.2 PostgreSQL hỏng

1. Ngắt cả sổ nếu bản chính không còn đọc được.
2. Chọn bản sao mới nhất đã qua diễn tập loại đó. Không phục hồi từ một bản chưa từng restore thử nếu còn một bản đã từng thử.
3. Phục hồi vào một instance trống, chạy `ledger_invariants.sql`. Có hàng lệch thì không đưa instance đó vào nhận lệnh.
4. ClickHouse dựng lại từ giao dịch đã commit. Không lấy nến để sửa sổ cái.
5. Ghi thời điểm lệnh cuối cùng đã commit. Lệnh chưa commit không tồn tại; khách gửi lại.

Mục tiêu nội bộ khi đã vận hành, để diễn tập chứ chưa phải cam kết hợp đồng: mất dữ liệu không quá 5 phút giao dịch đã cam kết sẽ được nhìn thấy trên bản sao, và mở lại được cửa đọc trong 4 giờ. Chưa đạt trong diễn tập thì chưa sang giai đoạn E.

### 4.3 Đối soát ví lệch

1. Ngắt rút tài sản đó. Ngắt luôn ghi có nếu hai nguồn khối không thống nhất.
2. Không chuyển ví nóng sang ví lạnh để làm số đẹp.
3. Liệt kê khoản `suspense`, khoản đã phát chưa đủ xác nhận, và phí mạng chưa hạch toán.
4. Khoản khách đã được ghi có mà chain không còn giao dịch: làm bút toán đảo theo spec ví, hai người duyệt.
5. Chỉ mở rút khi lần đối soát sau sạch và đã ghi kết quả.

### 4.4 Nghi lộ khóa nóng

1. Ngắt ký nóng và ngắt rút tài sản liên quan.
2. Coi mọi yêu cầu đã ký nhưng chưa đủ xác nhận là đáng ngờ. Không phát thêm.
3. Buổi ký lạnh chuyển số còn lại sang cụm khóa mới.
4. Hồ sơ sự cố, không viết khóa ra ticket.
5. Mở rút chỉ sau khi địa chỉ nóng cũ hết quyền và đối soát sạch.

Nghi lộ một mảnh khóa lạnh dùng cùng các bước này, cộng thêm việc đủ ngưỡng người giữ mảnh còn lại. Không đủ ngưỡng thì rút để đóng cho đến khi có cụm khóa mới theo quy chế đã chốt.

### 4.5 Reorg

Làm theo spec ví. Người trực không được chọn số xác nhận thấp hơn để “ghi có cho nhanh” trong lúc sự cố.

### 4.6 Ngân hàng lệch

Ngắt rút VND. Tiền chưa khớp tên, số tài khoản và mã tham chiếu ở lại tra soát. Không ghi có bằng tay vì khách gửi ảnh chụp ứng dụng ngân hàng. Chỉ ghi có từ sao kê của tài khoản tách biệt.

### 4.7 Nghi thao túng hoặc lừa đảo

Tuân thủ có thể chuyển tài khoản sang `restricted` và chặn rút. Không hủy lịch sử khớp. Không thông báo cho khách nội dung báo cáo giao dịch đáng ngờ.

### 4.8 HSM không làm được phép toán khóa, hoặc mất quorum

Phạm vi là KEK của `pii-field-encryption` và `totp-seed-encryption`. Đây không phải khóa ký rút. Khóa ký rút thuộc cụm MPC, mục 4.9. Frontend không gọi HSM. Process `backend` không có quyền quản trị HSM: không backup, không restore, không import khóa, không tạo partition.

Khi wrap, unwrap hoặc sign trả lỗi vì HSM không có mặt:

1. Giữ thao tác hồ sơ cần KEK ở trạng thái fail đóng. Ciphertext đã ghi vẫn để nguyên.
2. Không ghi KEK, DEK, hoặc PIN PKCS#11 ra đĩa ứng dụng, ticket, log, hay biến môi trường để chạy tạm.
3. Không đặt `HSM_KEY_FILE`, `HSM_TOKEN_DIR`, `HSM_PIN_FILE`, `HSM_PIN`, `PKCS11_PIN`. Không chuyển `HSM_PROVIDER` sang SoftHSM, file token, hay HSM cloud ngoài Việt Nam.
4. Không sửa sổ cái và không nới hạn mức nóng để né lỗi này. Sổ cái không dùng KEK hồ sơ.
5. Nếu hàng rút đang chờ đối soát danh tính mà hồ sơ không mở được, ngắt rút theo mục 3.
6. Gọi người giữ mảnh thứ hai. Một người không đủ quorum.

Dual control, chưa có UI, làm bằng quy trình của hai người giữ mảnh:

| Việc                                        | Số người                   | Điều kiện                                                                                            |
| ------------------------------------------- | -------------------------- | ---------------------------------------------------------------------------------------------------- |
| Backup vật liệu khóa HSM                    | 2                          | Media ở lại Việt Nam. File backup không vào git                                                      |
| Restore                                     | 2                          | Chỉ lên thiết bị onshore đã kiểm soát. Không restore vào đĩa của `backend`, `signer`, hay `custodyd` |
| Tạo partition, import, xóa khóa, đổi policy | 2                          | Đủ quorum 2 người được chỉ định. Thiếu một người thì dừng                                            |
| Wrap và unwrap hàng ngày                    | 0 người trực tiếp trên HSM | Process gọi qua KMS bằng workload identity. Tài khoản quản trị không nằm trong process               |

Mất quorum thì phép toán khóa giữ fail đóng cho đến khi đủ hai người trên đúng thiết bị trong lãnh thổ. Không dựng thiết bị vùng khác để thay.

`HSM_ENV=dev`, `test`, hoặc `staging` với `HSM_PROVIDER=fake` là harness trong process, cùng giao diện với thiết bị. Harness không giữ khóa production. `HSM_ENV=production` từ chối `fake`. `HSM_PROVIDER=pkcs11` khi chưa có thiết bị cũng fail đóng. Bước này chưa gắn thiết bị, nên chưa ghi nhận nghiệm thu production là đã có HSM.

Khi đã có cụm HA, chỉ chuyển sang node DR đã diễn tập trong lãnh thổ. Chưa có diễn tập đó thì không chuyển, và không export khóa ra để “cứu” ciphertext. Bảo mật 6 không đổi mục này và không ghi nhận đã diễn tập restore thiết bị.

### 4.9 Cụm MPC ký rút không đủ quorum, hoặc đang tạm dừng

Phạm vi là chữ ký rút nóng và ấm của sổ `vn`. Ba participant nằm trong lãnh thổ, ngưỡng 2-of-3. Coordinator chỉ giữ điểm công khai. Process `signer` chỉ nói chuyện với coordinator. `backend`, `custodyd` và frontend không giữ mảnh khóa và không gọi coordinator.

Khi một participant chết mà vẫn còn ít nhất hai participant sống, coordinator ký bằng cặp còn lại. Khi còn dưới hai, yêu cầu rút giữ nguyên trạng thái `approved`, không ghi `withdrawal_signatures`, và không chuyển sang dịch vụ ký ở ngoài lãnh thổ.

1. Không đặt `HOT_KEY_FILE`, `MPC_SHARE_FILE`, `MPC_SHARE`, `MPC_SHARE_HEX`, `MPC_PARTICIPANT_URLS`, `MPC_PEER_TOKEN`, `MPC_CLIENT_TOKEN` trên process `signer`.
2. Không hạ ngưỡng xuống 1. Không có biến môi trường để làm việc đó.
3. Không nới `hot_per_tx` trên sổ cái để né lỗi này. Trần của coordinator là file riêng, mặc định đang tạm dừng và trần một atom.
4. Nhật ký ký ghi mã yêu cầu, quyết định chính sách, participant đã tham gia, và kết quả. Không ghi mảnh khóa, seed, thân giao dịch, hay chữ ký.
5. Một người không xóa dòng trạng thái của coordinator khi chữ ký đã ghi ở cụm mà sổ cái chưa nhận. Không có lệnh một người để làm việc đó. Diễn tập khôi phục mảnh khóa chưa làm.

Cụm local bật bằng `docker compose --profile mpc up`. Compose không publish cổng của coordinator hay participant. Policy trong `deploy/mpc/policy.toml` bắt đầu ở trạng thái tạm dừng.

File `SIGNING_PAUSE_FILE`, khi tồn tại, làm process `signer` không gọi cụm. Yêu cầu đang `approved` giữ nguyên. Không có biến để hạ ngưỡng và không có lệnh một người để xóa state của coordinator. Xóa một dòng `security_audit` là hàm `security_audit_erase`: hai nhân sự còn hiệu lực, khác nhau. Role được gọi hàm đó là `exchange_audit_erase`. Process `backend`, `signer`, `custodyd` không dùng role này.

Diễn tập `just drill-onshore` chỉ khôi phục file policy Vault và policy MPC. Diễn tập đó không copy mảnh khóa và không chứng minh cụm production đã phục hồi.

### 4.10 Vault mất quorum

Phạm vi là cấp secret cho process. Đây không phải khóa ký rút.

1. Dừng cấp secret mới. Process đang chạy giữ lease còn hạn. Hết hạn thì lần đọc sau đóng.
2. Không ghi mật khẩu, token, hay unseal key vào biến môi trường, ticket, hoặc git để chạy tạm. Không có file mật khẩu dự phòng.
3. Không chuyển Vault sang HCP hoặc cụm ngoài Việt Nam.
4. Không nới policy để một workload đọc path của workload khác.
5. File policy khôi phục bằng `just drill-onshore`, trên thư mục ghi `region=vn`. Dữ liệu Vault production không nằm trong diễn tập đó.
6. Nếu audit device của Vault không ghi được, làm tiếp mục 4.13. Process không nhận secret khi sink bảo mật từ chối.

### 4.11 KMS không khả dụng

Phạm vi là bọc DEK của hồ sơ và của seed TOTP. Sổ cái không dùng hai khóa này.

1. Dừng mã hóa và giải mã trường. Ciphertext đã ghi để nguyên.
2. Không export KEK. Không ghi DEK ra đĩa ứng dụng.
3. Không đổi `KMS_REGION` ra ngoài `vn`, `vn-han`, `vn-hcm`, `vn-sgn`, `onprem`.
4. Không nới `hot_per_tx` và không sửa sổ cái để né lỗi này.
5. HSM phía sau KMS làm theo mục 4.8.

### 4.12 Nghi xâm phạm custody

1. Tạo file tại đường dẫn `SIGNING_PAUSE_FILE`. `signer` thấy file thì không ký. Hàng `approved` giữ nguyên.
2. Không phát thêm giao dịch đã ký nhưng chưa đủ xác nhận.
3. Không chuyển ký sang Turnkey hay một dịch vụ ký ngoài lãnh thổ.
4. Giữ file audit và bảng `security_audit`. Không xóa bằng tay. Xóa một dòng là mục 4.9: hai người, role `exchange_audit_erase`.
5. Không viết mảnh khóa, seed, hay chữ ký vào hồ sơ sự cố.
6. Mở lại ký chỉ sau khi hai người xóa file pause và đối soát của phần bị ngắt đã sạch. Một người không đủ.

### 4.13 Audit pipeline gián đoạn

Pipeline nhận sự kiện Vault, KMS, HSM, MPC, và duyệt rút. Bảng `security_audit` chỉ chèn. File bật bằng `SECURITY_AUDIT_FILE`. Cảnh báo ghi ở file cạnh đó, hoặc `SECURITY_ALERT_FILE` khi được đặt.

1. Cảnh báo `audit_interrupted`. Các cảnh báo còn lại là `policy_change`, `participant_down`, `signing_spike`.
2. Đọc secret, bọc khóa, và trả chữ ký đang cấu hình sink thì dừng. Không trả secret và không trả chữ ký khi dòng audit không ghi được.
3. Không tắt sink để chạy tiếp. Không chuyển audit sang vùng ngoài Việt Nam.
4. `exchange_app`, `exchange_ops`, `exchange_signer`, `exchange_custody`, và `exchange_fiat` không có `UPDATE` hay `DELETE` trên bảng này.

## 5. Nhật ký sự cố

Mỗi sự cố S1 và S2 có một mã, giờ bắt đầu, người trực, mức ngắt đã bật, kết quả đối soát, quyết định, giờ mở lại, và đường dẫn bản công bố nếu có. Nhật ký này chỉ chèn.

Sau sự cố, trong 5 ngày làm việc: viết việc gì đã chặn được, việc gì người trực phải làm bằng tay, và sửa runbook này nếu bước đó chưa có trong tài liệu.

## 6. Diễn tập

| Việc                                                                                                      | Tần suất trước khi nhận tiền thật                           | Tần suất khi đã vận hành          |
| --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- | --------------------------------- |
| `pg_dump` và phục hồi vào database trống, truy vấn bất biến rỗng                                          | Mỗi lần đóng giai đoạn A và trước mỗi lần nâng bản vận hành | Ít nhất mỗi tháng                 |
| `just drill-onshore`: file policy Vault và policy MPC, xác nhận đăng nhập passkey và ký không cần Turnkey | Trước giai đoạn E, cùng Bảo mật 6                           | Mỗi lần đổi đường secret hoặc cụm |
| Giết tiến trình sau `received` và sau commit trên môi trường diễn tập                                     | Cổng giai đoạn A                                            | Mỗi lần đổi đường ghi sổ cái      |
| Mất ví nóng, chuyển sang cụm khóa mới                                                                     | Trước giai đoạn E                                           | Ít nhất mỗi sáu tháng             |
| Một tài sản reorg trên mạng thử                                                                           | Trước khi tài sản đó `trading`                              | Mỗi lần đổi số xác nhận           |
| Viết một bản công bố sự cố giả trong 24 giờ                                                               | Trước giai đoạn E                                           | Mỗi năm                           |

`scripts/postgres/backup.sh` và `scripts/postgres/restore_drill.sh` là đường diễn tập database của giai đoạn A, gọi bằng `just drill-restore`. `scripts/assurance/drill_onshore.sh` là đường cấu hình Vault và MPC, gọi bằng `just drill-onshore`. Script không ghi bí mật vào git và không copy `data/vault` hay `data/mpc`. Lưu giữ mười năm và lưu trú tại Việt Nam áp dụng cho bản sao của sổ vận hành, không áp cho database máy cá nhân.

Diễn tập không dùng khóa thật và không dùng dữ liệu KYC thật. Dùng bản sao đã được phép hoặc dữ liệu giả.

Backup và restore HSM chưa diễn tập ở bước gắn giao diện. Chưa có thiết bị. Quy trình quorum nằm ở mục 4.8. Diễn tập database không chứng minh HSM khôi phục được.

## 7. Công bố

Sự cố công nghệ ảnh hưởng giao dịch của khách cần một bản công bố trong 24 giờ. Bản đó nói việc khách đang gặp, tài sản hoặc thị trường bị ảnh hưởng, và việc khách không cần làm nếu không cần làm. Không đưa ước lượng số dư người khác, không đưa nguyên nhân chưa được đối soát xác nhận, không đưa thông tin khóa.

Pháp chế gửi các đầu mối quản lý theo đúng nghĩa vụ đã chốt tại thời điểm sự cố. Người trực cung cấp mốc thời gian và phạm vi, không tự gửi cơ quan bằng một kênh chat.

## 8. Trước khi mở lại cửa

Tất cả các câu sau phải là có:

1. Đối soát của phần bị ngắt đã sạch và đã ghi.
2. Engine đang mở cửa là engine đã qua kiểm tra bất biến lúc khởi động.
3. Hai người đã ký quyết định mở, trừ mức S3 và S4 không đụng số dư.
4. Nếu khách đã bị ảnh hưởng, bản công bố đã phát hoặc đã được pháp chế xác nhận là chưa đến ngưỡng phải công bố.
5. Không còn route faucet trên bản đang chạy.
