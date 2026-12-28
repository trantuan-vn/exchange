# Spec giai đoạn D: giám sát, vận hành, hồ sơ cấp phép

Spec con của [00-khung-san-pham.md](00-khung-san-pham.md). Đọc cùng [01-giai-doan-a.md](01-giai-doan-a.md), [02-giai-doan-b.md](02-giai-doan-b.md), [03-giai-doan-c.md](03-giai-doan-c.md), [quản trị rủi ro](../core/09-quan-tri-rui-ro.md), [chính sách KYC/AML](../core/02-chinh-sach-kyc-aml.md) và [runbook](../core/12-runbook-ir-dr.md). Giai đoạn này chỉ bắt đầu trên một nhánh đã đóng giai đoạn C: nạp và rút đi qua sổ cái, đối soát lệch thì ngắt rút, ví ấm đã cần hai nhân sự trong database.

Giai đoạn này dựng cổng vận hành cho nhân sự, sáu mẫu giám sát, mười quy trình Điều 8 khoản 6 thành cả tài liệu lẫn trạng thái, gói báo cáo tháng, trang công bố, gói hồ sơ kỹ thuật cho cấp độ 4, và một ngày giao dịch giả lập từ mở tài khoản đến rút. Chưa nhận khách thật, chưa nối node mainnet, chưa nối ngân hàng thật, chưa có khách hàng nội bộ tự doanh.

**Không phải tư vấn pháp lý.** Danh sách quy trình và nhóm dữ liệu lưu mười năm bám Nghị quyết 05/2025/NQ-CP, bản Công báo số 1381 + 1382 ngày 24/9/2025, đến mức khung đã neo ngày 3/12/2026. Mẫu tờ khai, ý kiến Bộ Tài chính và kết luận thẩm định cấp độ 4 do pháp chế và cơ quan có thẩm quyền giữ. Phần mềm xuất gói và từ chối trạng thái khi thiếu tham chiếu. Phần mềm không tự ghi là đã được cấp phép.

Khi mục nào dưới đây khác tài liệu cốt lõi ở đúng việc của giai đoạn này, làm theo spec này cho đến khi giai đoạn đóng.

## 1. Xong khi

`DAY-1` trong mục 20 xanh trên sổ `vn`, với chain giả và sao kê giả. Bộ test giai đoạn A, B và C vẫn xanh. `WAL-4` và `WAL-5` giữ nguyên kỳ vọng: tài khoản vừa bị reorg vẫn không rút được, và ký rút khi đối soát lệch vẫn bị từ chối.

`DAY-1` là một ngày giả lập, tuần tự:

1. Hai nhân sự bootstrap đăng nhập cổng vận hành. Phiên khách bị cổng này từ chối.
2. Khách mở tài khoản, nộp hồ sơ, một nhân sự KYC duyệt lên `approved`.
3. Khách liên kết ngân hàng, được ghi có VND từ sao kê khớp, được ghi có tài sản mã hóa từ chain giả đủ xác nhận.
4. Khách bán trên cặp `*/VND`. Có một bút toán thuế và một dòng sao kê, đúng giai đoạn B.
5. Khách rút VND trong hạn mức. Hai nhân sự duyệt nếu yêu cầu đi qua ví ấm hoặc qua ngưỡng phê duyệt của giai đoạn C.
6. Quét phí và thuế VND sang tài khoản `fee_tax` sau khi có đủ hai dòng sao kê. `client_available` của khách không đổi.
7. Ngắt một thị trường, người thứ hai hủy hàng loạt lệnh mở, số khóa của các lệnh đó về khả dụng.
8. Một tài khoản `restricted` có cờ đóng vị thế bán được, mua thì bị từ chối, không có bút toán.
9. Bộ quét tạo được ít nhất một cảnh báo từ tình huống cố ý trong ngày. Tuân thủ đóng cảnh báo. Khách không nhận tên mẫu.
10. Sự cố mức S2 với `customer_impact = true` gắn với thị trường đã ngắt ở bước 7. Bản công bố được xuất bản trong 24 giờ, rồi người thứ hai mới đưa thị trường đó về `trading`. Mười quy trình ở trạng thái hồ sơ.
11. Lệnh xuất báo cáo tháng và lệnh xuất mười nhóm dữ liệu chạy xong. Báo cáo không chứa số định danh của khách trong ngày. Mười tệp nhóm dữ liệu đều có ít nhất một dòng của ngày đó.

Thêm các cổng ra vì khung đã ghi vào việc của giai đoạn này:

- `MINT-1`. Binary `backend` dịch không feature, và tiến trình `main` với `VENUE_ID=vn` dịch có `test-tools`, đều không phục vụ `/api/drip` và `/api/admin`. Trong `DAY-1`, số dư sổ `opening` của `vn` không tăng.
- `DUAL-1`. Cùng một nhân sự không duyệt được cả hai chỗ của đổi biểu phí, gỡ ngắt rút, và duyệt hồ sơ người có ảnh hưởng chính trị.
- `PROC-1`. Website công khai trả được quy trình điểm k đã ban hành, và từ chối điểm e.
- `PACK-1`. Gói hồ sơ kỹ thuật ghi `assessment_ref = null` và liệt kê các hạng mục cấp độ 4 còn thiếu. Gói này không có câu chữ nào nói hệ thống đã đạt cấp độ 4.

`MON-9`, `ISO-5`, `WAL-1` đến `WAL-7` và các bất biến sổ cái của giai đoạn A, B, C vẫn nằm trong `just drill-restore`.

## 2. Ngoài giai đoạn này

| Việc                                                                                       | Giai đoạn nhận                                                                           |
| ------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------- |
| Nhận khách thật, mở từng tài sản trên sổ vận hành                                          | E, sau giấy phép, tài khoản ngân hàng tách biệt, thẩm định cấp độ 4 và diễn tập phục hồi |
| Gửi báo cáo tháng cho Bộ Tài chính, Ngân hàng Nhà nước, Bộ Công an                         | E. Giai đoạn này chỉ xuất gói                                                            |
| Diễn tập mất ví nóng, bản công bố sự cố là cổng vận hành thật                              | E. Giai đoạn này có hồ sơ sự cố và bản công bố trong ngày giả lập                        |
| Khách hàng nội bộ tự doanh, bot `house_bot`, vốn sổ `house`                                | E                                                                                        |
| Nối RPC, nối ngân hàng, HSM, kiểm thử xâm nhập, nhật ký tập trung đang chạy ở nhà cung cấp | Trước E. Gói cấp độ 4 để trống các mục đó                                                |
| Ý kiến Bộ Tài chính đối với quy trình                                                      | Pháp chế. Hệ thống chỉ nhận một mã tham chiếu đã có                                      |
| Phát hành tài sản mã hóa mới                                                               | Dự án riêng sau E. Điểm b của bộ quy trình ghi rằng dịch vụ này chưa cung cấp            |
| `ioc`, `fok`, `post_only` theo nghĩa loại lệnh, lệnh dừng                                  | Sau A, trước E                                                                           |
| Khóa API tách quyền đọc, giao dịch, rút                                                    | Sau khi phiên khách đã ổn. Cổng nhân sự không dùng chung token với khách                 |
| Gọi hãng KYC, danh sách cấm vận tự động                                                    | Sau giai đoạn này. Sàng lọc vẫn là dòng nhân sự chèn                                     |
| Mẫu tờ khai thuế và vốn 10.000 tỷ đồng                                                     | Ngoài phần mềm, đúng mục 11 của khung                                                    |

Faucet của bản `test-tools` vẫn là cách các test giai đoạn A, B và C cấp số dư. `DAY-1` không gọi faucet. Tiền của ngày giả lập chỉ vào bằng `sim_observe` và sao kê giả.

## 3. Chỗ giai đoạn này phải bịt

| Việc sau giai đoạn C                                                         | Hệ quả nếu để nguyên                                                                  |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| Duyệt hồ sơ, đổi biểu phí, gỡ ngắt rút và niêm yết nằm ở CLI một người       | Một phiên máy chủ là đủ tư cách ban hành                                              |
| `hit_pep` không duyệt được                                                   | Người có ảnh hưởng chính trị không có đường hai người, đúng chỗ giai đoạn B đã để lại |
| `restricted` không đặt được lệnh nào                                         | Hồ sơ giám sát không cho đóng vị thế                                                  |
| Ngắt thị trường không có người thứ hai mới mở lại, và không có hủy hàng loạt | Runbook không thực hiện được trên hệ thống                                            |
| Chưa có bảng cảnh báo                                                        | Sáu mẫu trong chính sách rủi ro chỉ là văn bản                                        |
| `listing_notices` chỉ có một mã tham chiếu                                   | Chưa có dấu đã gửi đủ Bộ Tài chính, Bộ Công an, Ngân hàng Nhà nước                    |
| Phí và thuế VND nằm trên sổ cái trong khi tiền vẫn ở ngân hàng `client`      | Ba tài khoản ngân hàng tách trên danh nghĩa, chưa tách trên sao kê                    |
| Báo cáo tháng và trang công bố chưa có route                                 | Không có gì để đưa vào hồ sơ kỹ thuật                                                 |
| `main` với `test-tools` vẫn mở được nếu người chạy đặt `VENUE_ID=vn`         | Sổ Việt Nam có đường mint vì cấu hình                                                 |

`apps/backend/src/engine/` không đọc bảng cảnh báo, không đọc hồ sơ khiếu nại, không ký công bố. Engine chỉ gọi hàm ngắt thị trường khi bộ ngắt giá đã được gắn cho thị trường đó. Matcher không biết nhân sự.

`apps/frontend/` là kênh khách. Cổng nhân sự là ứng dụng riêng `apps/ops`. Hai ứng dụng không dùng chung kho phiên.

## 4. Quyết định đã chốt

1. **Cùng binary `backend`, hai cổng mạng.** Cổng công khai giữ router khách. Cổng vận hành lắng nghe `OPS_ADDR`, mặc định `127.0.0.1:8002`. `VENUE_ID=vn` mà `OPS_ADDR` không phải loopback thì `main` thoát. Biến môi trường không được mở cổng vận hành ra địa chỉ công cộng.
2. **Hai router không trộn.** Cổng công khai trả 404 cho mọi đường `/ops`. Cổng vận hành trả 404 cho `/api/trade`, `/api/drip`, `/api/admin`. Bearer khách trên cổng vận hành là `UNAUTHENTICATED`. Bearer nhân sự trên cổng công khai là `UNAUTHENTICATED`.
3. **Nhân sự ký `personal_sign` EIP-191**, cùng thuật toán phiên của giai đoạn A. Địa chỉ ký của nhân sự khác địa chỉ ký của mọi khách trên cùng sổ. Hết hạn tuyệt đối sau 8 giờ. Không gia hạn ngầm.
4. **Hàm một actor của giai đoạn B và C giữ cho role superuser của test.** `exchange_app` và `exchange_ops` bị thu hồi `EXECUTE` trên `fee_schedule_insert` và trên `halt_clear` một tham số. Đường sản xuất là hàm hai người ở mục 6. Test `WAL` nào cần gỡ ngắt thì gọi hàm hai người. Kỳ vọng tiền của `WAL-4` và `WAL-5` không đổi.
5. **`main` với `VENUE_ID=vn` và feature `test-tools` thoát ngay.** Test trong tiến trình vẫn gọi được faucet trên `vn`, vì đó là cách bộ test cũ có số dư. Ngày giả lập và binary không feature không có đường đó.
6. **Sổ `opening` trên `vn` không tăng trong `DAY-1`.** Không thêm trigger cấm `opening` trên `vn`, vì trigger đó làm đổ các test đang mint số dư thử.
7. **Giám sát đọc dữ liệu đã commit.** Vòng quét không lấy khóa của matcher. Cảnh báo chỉ chèn. Đóng cảnh báo là một dòng mới.
8. **Một mẫu được phép tự chuyển `restricted`.** Mẫu rút sau nạp từ địa chỉ có `hit_sanctions`. Các mẫu còn lại không đổi số dư và không đổi trạng thái tài khoản.
9. **Quy trình sửa xong chỉ sang `issued` khi có `mof_opinion_ref` khác rỗng.** Mã này là chuỗi pháp chế đã có. Hệ thống không kiểm tra với Bộ Tài chính.
10. **Website chỉ phục vụ năm điểm b, c, d, g, k**, và chỉ bản `issued`. Năm điểm còn lại có trong hồ sơ và trong cổng vận hành.
11. **Báo cáo tháng là tổng hợp.** Không có `account_id`, không có số giấy tờ, không có tên. Tháng tính theo lịch `Asia/Ho_Chi_Minh`. Cửa 30 ngày của biểu phí vẫn là UTC như giai đoạn B.
12. **Mười nhóm dữ liệu xuất ra thư mục ngoài git.** Lệnh từ chối nếu đích nằm trong worktree. Gói hồ sơ kỹ thuật chỉ nhận manifest và hash, không nhận bản giải mã.
13. **Cấp độ 4 trong repo là phương án và danh mục thiếu.** `assessment_ref` để trống thì gói ghi chưa thẩm định. Không có cờ nào đặt giá trị này thành đã đạt.
14. **Phát hành mới và tự doanh không bật được bằng hai người.** Hàm đặt cờ trả `ISSUANCE_DISABLED` hoặc `HOUSE_DISABLED`. Muốn bật nhà cái là [spec giai đoạn E](05-giai-doan-e.md), không phải một dòng tham số. Phát hành mới vẫn tắt.
15. **Quét phí chỉ bằng VND, chỉ phần đã thu chưa quét, chỉ sau sao kê hai chiều.** Phí thu bằng tài sản cơ sở nằm lại trong ví lưu ký. Chuyển nội bộ ví đã có từ giai đoạn C.

## 5. Nhân sự và phiên

### 5.1 Bootstrap

Migration giữ nhân sự `system` của mỗi sổ. `system` không có địa chỉ ký, không đăng nhập, không đứng một trong hai chỗ duyệt của người.

`staff_bootstrap` chỉ chạy khi sổ chưa có nhân sự nào khác `system`. Lệnh nhận đúng hai người, hai địa chỉ ký khác nhau, và cấp vai trò. Lần sau trả `STAFF_BOOTSTRAPPED` và không ghi thêm. Đây là đường duy nhất tạo được người đầu tiên khi chưa có ai để làm người thứ hai.

Sau bootstrap, tạo thêm nhân sự là một người có vai trò `legal`. Người mới không đứng vào chỗ duyệt trong 24 giờ kể từ `created_at`. Khoảng chờ này là tham số `staff_cool_off_seconds`, mặc định 86400. Cấp hoặc gỡ vai trò `kyc`, `withdrawals`, `market`, `reconciliation` cần hai người `legal` khác nhau, và người được cấp không phải một trong hai người đó.

### 5.2 Vai trò

Một người có nhiều vai trò. Vai trò hiệu lực là các dòng `staff_role_events` chưa bị một dòng `revoke` sau đó. Không có `UPDATE` vai trò tại chỗ.

| Vai trò          | Được                                                                              | Không được                                                          |
| ---------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------- |
| `kyc`            | Xem hồ sơ đã giải mã, duyệt trong ma trận mục 6                                   | Duyệt rút, gỡ ngắt, xem hàng chờ rút của cả sổ                      |
| `withdrawals`    | Duyệt rút theo hàm giai đoạn C                                                    | Xem ảnh giấy tờ, đổi trạng thái thị trường                          |
| `market`         | Đổi trạng thái thị trường, hủy hàng loạt khi đang ngắt, một phía của đổi biểu phí | Sửa số dư, xem hồ sơ                                                |
| `reconciliation` | Đọc đối soát, một phía của gỡ ngắt, một phía của quét phí                         | Ghi bút toán ngoài hàm quét, kết luận một mình là sổ sạch rồi tự gỡ |
| `compliance`     | Đọc và đóng cảnh báo, bật cờ đóng vị thế, chuyển `restricted`                     | Xóa cảnh báo, xem ảnh giấy tờ                                       |
| `engineering`    | Đọc nhật ký kỹ thuật và chỉ số                                                    | Xem hồ sơ, xem cảnh báo, giữ khóa, duyệt rút                        |
| `legal`          | Ban hành quy trình và công bố, tạo nhân sự                                        | Duyệt hồ sơ của khách, duyệt rút                                    |
| `support`        | Đọc và xử lý khiếu nại của khách                                                  | Xem ảnh giấy tờ, xem cảnh báo, đổi số dư                            |

`kyc_view` trên cổng vận hành yêu cầu vai trò `kyc`. Mỗi lần trả hồ sơ đã giải mã ghi `audit_log` action `kyc_view` với `actor_staff_id`. `detail` có `account_id` và danh sách hash tài liệu. Không có số giấy tờ, không có byte ảnh. Vai trò khác nhận `KYC_FORBIDDEN` và không có dòng xem.

`subject_account_id` gắn một nhân sự với một khách, để chặn tự duyệt. Gắn hoặc đổi cột này cần hai người `legal`. Trigger từ chối `signing_address` trùng `accounts.signing_address` của bất kỳ khách nào trên cùng sổ, không chỉ khách được gắn vào `subject_account_id`.

### 5.3 Phiên

`POST /ops/session` nhận `signing_address`, `nonce`, `issued_at`, `signature`. Thông điệp ký cùng khuôn giai đoạn A, phần miền là `ops-session`. Token 32 byte, trả một lần, lưu SHA-256 vào `staff_sessions`. `DELETE /ops/session` thu hồi phiên đang gửi.

Địa chỉ chưa có trong `staff_members` của đúng sổ: `UNAUTHENTICATED`, không tạo nhân sự. `system` không có địa chỉ nên không có phiên.

Mọi đường `/ops` còn lại cần Bearer của `staff_sessions` còn hạn, đúng sổ của tiến trình. Sai sổ: `FORBIDDEN`.

`audit_log` thêm `actor_staff_id`, được null với hành động của khách. Hành động cổng vận hành điền cột này và để `actor_account_id` null. `detail` của hành động vận hành không chứa dãy 9 chữ số liên tiếp. Hàm ghi từ chối dòng vi phạm, mã `PII_IN_AUDIT`.

## 6. Hai người trên các cửa đã có

Hàm mới chạy `SECURITY DEFINER`. Ứng dụng không tự `UPDATE` các cột mà hàm này giữ. Hai actor phải khác nhau, cùng sổ, đều không phải `system`, và không actor nào có `subject_account_id` trúng khách của chính việc đó. Sai: `SELF_APPROVAL`, không ghi đè chỗ còn lại.

### 6.1 Hồ sơ

`apply_account_status` một actor giữ quy tắc giai đoạn B: lên `approved` chỉ khi sàng lọc mới nhất là `clear`. Thêm một cửa: nếu sự kiện trạng thái mới nhất có `reason` là `deposit_reorg_shortfall` hoặc `surveillance_sanctions` thì hàm một actor trả `APPROVAL_NEEDS_SECOND`.

`apply_account_status_edd(account_id, actor_a, actor_b, reason)` cho phép lên `approved` khi sàng lọc mới nhất là `hit_pep` hoặc `inconclusive`, hoặc khi lý do trạng thái hiện tại thuộc hai mã ở trên và sàng lọc mới nhất là `clear`. Cả hai actor có vai trò `kyc`. `hit_sanctions` vẫn không lên `approved` được. Hàm trả `SCREENING_BLOCKED`.

Thẩm định tăng cường ghi cả hai actor vào `account_status_events`. Một actor để cột thứ hai null.

### 6.2 Biểu phí

`fee_schedule_propose` ghi một đề xuất, một người vai trò `market`. `fee_schedule_approve` nhận người thứ hai, cũng vai trò `market`, khác người đề xuất. Đủ hai người thì cùng giao dịch chèn `fee_schedules` bằng đúng các cột giai đoạn B. Check 30 ngày UTC vẫn nằm trên bảng đó. Đề xuất không thỏa thì không có dòng biểu, mã `FEE_WINDOW`.

Dòng `opening` đã có từ giai đoạn B. Không tạo thêm dòng `opening` từ cổng vận hành.

### 6.3 Rút và gỡ ngắt

`approve_withdrawal` giữ chữ ký giai đoạn C. Cổng vận hành gọi đúng hàm đó. Thêm kiểm vai trò `withdrawals` trước khi gọi. Người trong thời gian chờ sau khi được tạo không gọi được.

`halt_clear(token, actor_a, actor_b)` thay hàm một actor trên đường của `exchange_ops`. Cả hai có vai trò `reconciliation`. Các điều kiện sạch của giai đoạn C giữ nguyên: hàng đối soát mới nhất sạch, mới hơn lần đã bật ngắt, actor không phải `system`. Đối soát do `custodyd` hoặc `fiatd` ghi bằng `system`, nên hai người gỡ ngắt không phải là tác giả của hàng đối soát. Một người không tự kết luận sạch rồi tự mở cửa.

### 6.4 Niêm yết

`apply_market_status` là đường duy nhất role ứng dụng dùng để đổi `markets.status`. Superuser của test vẫn cập nhật được, để `MKT-3` giữ cách đưa thị trường sang `trading` sau một dòng `listing_notices`.

Trên sổ `vn`, chuyển `pending_notice` sang `trading` qua hàm này đòi đủ:

- một `listing_notices` của đúng thị trường
- ba dòng `listing_filings` với `agency` lần lượt là `mof`, `mps`, `sbv`, mỗi dòng có `reference` và `body_sha256`
- một công bố `kind = listing` đang `published` trỏ tới cùng `listing_notices`

Thiếu một mục: `LISTING_INCOMPLETE`, trạng thái không đổi. Hai actor vai trò `market`.

Các cạnh khác nằm ở mục 7.

## 7. Ngắt, hủy hàng loạt, đóng vị thế

### 7.1 Trạng thái thị trường

| Cạnh                                       | Ai                                        | Điều kiện thêm                                          |
| ------------------------------------------ | ----------------------------------------- | ------------------------------------------------------- |
| `trading` sang `halt`                      | Một `market`                              | Ghi lý do. Lệnh mở giữ nguyên                           |
| `halt` sang `trading`                      | Một `market` khác người đã đưa vào `halt` | Cờ ngắt cả sổ đang tắt. Cùng người nhận `SELF_APPROVAL` |
| `trading` hoặc `halt` sang `withdraw_only` | Hai `market`                              | Dùng khi rút niêm yết                                   |
| `withdraw_only` sang `delisted`            | Hai `market`                              | Không còn lệnh `pending` hoặc `partially_filled`        |
| `pending_notice` sang `trading`            | Hai `market`                              | Đủ hồ sơ mục 6.4                                        |

`delisted` không quay lại `trading` trong giai đoạn này. `post_only` vẫn từ chối lệnh mới như giai đoạn B. Đặt `post_only` là một người `market`, từ `trading`.

Người `system` chỉ được đẩy vào `halt`, và chỉ từ bộ ngắt giá. `system` không mở lại.

Ngắt không xóa lệnh, không xóa sổ cái, không đổi `asset_controls`. Cờ rút của giai đoạn C là một cửa khác.

### 7.2 Ngắt cả sổ

`book_halt(actor_a, actor_b, customer_impact, reason)` cần hai `market` khác nhau. Cùng giao dịch: `venue_controls.trading_halted = true`, mọi thị trường đang `trading` hoặc `post_only` sang `halt`, mọi `asset_controls.withdrawals_enabled` của sổ sang false, và một dòng `incidents` mức `S1`. `customer_impact` do người gọi chọn, không có mặc định.

`book_resume` cần hai người, một `market` và một `reconciliation`, một dòng đối soát sạch mới hơn lần ngắt cho từng token đang có chính sách, và điều kiện công bố ở mục 11 nếu `customer_impact` đang true. Hàm tắt `trading_halted` và không tự đưa thị trường về `trading`. Từng thị trường mở lại bằng cạnh `halt` sang `trading`. Rút mở lại bằng `halt_clear` của từng token.

### 7.3 Bộ ngắt giá

`circuit_breakers` chỉ chèn, theo từng thị trường. Không có dòng hiệu lực thì thị trường đó không tự ngắt. Dòng hiệu lực có `band_bps` từ 1 đến 10000 và `window_seconds` lớn hơn 0.

Sau khi một lệnh đã khớp và các bút toán của lệnh đó đã nằm trong giao dịch, nếu có dòng hiệu lực:

```text
move_bps = abs(last_price - first_price) * 10000 / first_price
```

`first_price` là giá khớp sớm nhất trong cửa sổ tính đến `statement_timestamp()`. `last_price` là giá khớp vừa ghi. Phép chia là số nguyên. `move_bps >= band_bps` thì gọi `apply_market_status` sang `halt` với actor `system`, lý do `circuit_breaker`. Lệnh vừa khớp được giữ. Lệnh mới sau đó nhận `MARKET_NOT_TRADING` và không khóa số dư.

Cửa sổ không có giao dịch nào trước lát vừa rồi thì không ngắt. Giá bằng không không xuất hiện, vì giá khớp lớn hơn không từ giai đoạn A.

### 7.4 Hủy hàng loạt

`cancel_open_orders(market_id, actor_a, actor_b)` chỉ chạy khi thị trường đang `halt` hoặc `trading_halted` đang bật. Hai actor vai trò `market`, khác nhau.

Từng lệnh `pending` và `partially_filled` hủy bằng đúng bút toán hủy của giai đoạn A, cùng `business_code` mà hủy của khách đang ghi. Mỗi lệnh một giao dịch, `command_id` suy ra từ `(batch_id, order_id)` để chạy lại không mở khóa lần thứ hai. Khách vẫn hủy được lệnh của chính mình trong lúc này, như giai đoạn B.

Hàm trả số lệnh đã hủy và số lệnh đã thấy ở trạng thái cuối từ trước. Không xóa hàng `orders`.

### 7.5 Đóng vị thế

`accounts.close_only` mặc định false. `set_close_only(account_id, actor, enabled)` yêu cầu vai trò `compliance` và trạng thái hiện tại là `restricted` khi `enabled = true`. Khi `apply_account_status` rời `restricted`, cùng giao dịch đặt `close_only = false`.

Cổng vào lệnh, trước khi ghi `received`:

| Trạng thái   | `close_only`    | Lệnh đặt                                           |
| ------------ | --------------- | -------------------------------------------------- |
| `approved`   | false           | Như giai đoạn B và C                               |
| `restricted` | false           | `ACCOUNT_NOT_APPROVED`, không bút toán             |
| `restricted` | true, chiều bán | Được vào các bước tick, lô, số dư, diện nhà đầu tư |
| `restricted` | true, chiều mua | `ORDER_NOT_CLOSING`, không bút toán                |

Hủy lệnh của chính mình vẫn được khi `restricted`, dù cờ tắt. Nạp ghi có và rút của `restricted` vẫn bị từ chối như giai đoạn C. `WAL-4` vì vậy không đổi.

## 8. Giám sát

### 8.1 Vòng quét

Một task trong `backend` gọi `surveillance_scan` mỗi `scan_interval_seconds`. Mặc định 60. Task chỉ chạy khi `VENUE_ID=vn` và dòng tham số hiệu lực có `enabled = true`. Sổ `internal` có dòng `enabled = false`. Task không mở khóa matcher.

Mỗi cảnh báo có `rule`, `subject_key`, `window_start`, `detail`. `subject_key` là SHA-256 của các `account_id` xếp theo byte tăng dần. Unique `(venue_id, rule, subject_key, window_start)`. Quét lại cùng cửa sổ không tạo dòng thứ hai.

`detail` có số đếm và các id lệnh, id rút, id nạp. Không có tên, không có số giấy tờ, không có địa chỉ ví đầy đủ. Địa chỉ nguồn, khi cần để tuân thủ đối chiếu, lưu dạng hash SHA-256.

Đóng cảnh báo là chèn `surveillance_dispositions`. `outcome` là `not_suspicious`, `watch` hoặc `report`. Actor có vai trò `compliance`. `note` tối đa 200 ký tự và chịu cùng luật cấm dãy số của `audit_log`. Không có `DELETE`. Khách không có route đọc các bảng này. `GET /api/kyc/application` khi tài khoản bị đưa vào `restricted` vẫn chỉ trả trạng thái. Thân JSON không có tên `rule`.

`report` không sinh thông báo cho khách và không sinh route gửi cơ quan. Kênh báo cáo giao dịch đáng ngờ là việc pháp chế gắn sau.

### 8.2 Tham số

`surveillance_parameters` chỉ chèn. Đổi ngưỡng là dòng mới, hai người `compliance`. Dòng hiệu lực là dòng có `effective_at` lớn nhất không vượt thời điểm quét. Migration ghi một dòng cho `vn` với các số dưới đây, và một dòng tắt cho `internal`.

| Tham số                 | Mặc định | Dùng cho                     |
| ----------------------- | -------- | ---------------------------- |
| `wash_window_seconds`   | 300      | Tự khớp gián tiếp            |
| `cancel_window_seconds` | 120      | Đặt và hủy                   |
| `cancel_min_count`      | 5        | Đặt và hủy                   |
| `cancel_ratio_bps`      | 8000     | Đặt và hủy                   |
| `cancel_move_bps`       | 50       | Đặt và hủy                   |
| `push_window_seconds`   | 300      | Đẩy giá                      |
| `push_min_prints`       | 5        | Đẩy giá                      |
| `push_max_print_quote`  | 1000000  | Đẩy giá, đơn vị VND          |
| `push_band_bps`         | 100      | Đẩy giá                      |
| `risky_window_seconds`  | 3600     | Rút sau nạp rủi ro           |
| `shared_window_seconds` | 86400    | Nhiều tài khoản một thiết bị |
| `shared_min_accounts`   | 3        | Nhiều tài khoản một thiết bị |
| `pass_window_seconds`   | 86400    | Vòng nạp rút                 |
| `pass_near_bps`         | 8000     | Vòng nạp rút                 |

### 8.3 Sáu mẫu

**`wash`.** Một giao dịch mà hai lệnh của hai bên có cùng `client_ip`, hoặc hai tài khoản có cùng `ua_hash` trong `devices`. Hoặc hai giao dịch trong cửa sổ chung một tài khoản ở giữa, và hai tài khoản đầu mút chung một `owner_hmac` trong `account_match_keys`. Khớp trực tiếp cùng chủ sở hữu hưởng lợi đã bị trigger giai đoạn B chặn. Mẫu này bắt phần đi vòng và phần cùng thiết bị.

**`cancel_burst`.** Trên một tài khoản, một thị trường, một chiều, trong cửa sổ: số hủy đã commit ít nhất `cancel_min_count`, và `cancels * 10000 >= (cancels + places) * cancel_ratio_bps`. Đồng thời giá khớp cuối lệch khỏi giá khớp đầu của cửa sổ theo hướng có lợi cho chiều đó ít nhất `cancel_move_bps`: chiều mua và giá tăng, hoặc chiều bán và giá giảm. Không có giao dịch trong cửa sổ thì không tạo cảnh báo.

**`price_push`.** Một tài khoản là taker của ít nhất `push_min_prints` giao dịch trong cửa sổ, mỗi giao dịch có `quote_amount` không quá `push_max_print_quote`, và `move_bps` của chuỗi đó đạt `push_band_bps`. Độ sâu đối diện lấy tại thời điểm quét, từ sổ lệnh trong bộ nhớ qua một hàm đọc đã có cho ảnh WebSocket. Mức đối diện tốt nhất có tổng khối lượng bằng 0 hoặc không còn mức nào. Quét thấy sau khi sổ đã được đổ lại thì có thể không còn cảnh báo. Ghi rõ giới hạn này trong quy trình điểm i. Không lấy độ sâu từ bot.

**`risky_withdraw`.** Một yêu cầu rút đã rời `requested`, và trong `risky_window_seconds` trước lúc tạo yêu cầu có một `deposit_credit` cùng tài khoản. `chain_observations` thêm `counterparty_address`, được null. Chỉ cảnh báo khi cột này có giá trị và `address_screenings` mới nhất của đúng địa chỉ đó là `hit_sanctions`, `hit_pep` hoặc `inconclusive`. Không có dòng sàng lọc thì không suy ra là rủi ro. Nạp VND không có địa chỉ chuỗi nên không vào mẫu này.

Nếu outcome đó là `hit_sanctions`, cùng vòng quét gọi `apply_account_status` sang `restricted` bằng `system`, lý do `surveillance_sanctions`, khi tài khoản đang `approved`. Không hủy lệnh mở, không khóa thêm số dư. `system` vẫn không đưa tài khoản này về `approved`.

**`shared_device`.** Trong cửa sổ, cùng `ua_hash` hoặc cùng `client_ip` của phiên xuất hiện trên ít nhất `shared_min_accounts` tài khoản khác nhau. So IP bằng cả chuỗi, không cắt prefix. Cụm NAT sẽ tạo cảnh báo. Việc bỏ qua là disposition `not_suspicious`, không phải một ngoại lệ trong mã.

**`pass_through`.** Trong cửa sổ, tài khoản có ít nhất một `deposit_credit`, có ít nhất một yêu cầu rút đã tạo, và không có giao dịch nào mà tài khoản là người mua hoặc người bán. Giá trị VND của yêu cầu rút tính bằng đúng hàm ngưỡng người thụ hưởng của giai đoạn C. Gọi `floor_vnd = threshold_vnd * pass_near_bps / 10000`. Cảnh báo khi `value_vnd >= floor_vnd` và `value_vnd < threshold_vnd`. Thiếu tỷ giá hoặc thiếu giá đánh dấu thì không cảnh báo và không bịa giá. Ngưỡng bằng đúng `threshold_vnd` thì không vào mẫu này, vì cửa người thụ hưởng đã bắt dữ liệu.

## 9. Khiếu nại

`POST /api/complaints` cần phiên khách. Thân có `subject` từ 1 đến 120 ký tự và `body` từ 1 đến 4000 ký tự. Hệ thống cấp `code` dạng `KN-` cộng 8 ký tự, unique trong sổ. Thời hạn xử lý là `opened_at + complaint_deadline_days`. Tham số này chỉ chèn, mặc định 15, là hạn nội bộ để chạy việc. Không ghi hạn này là thời hiệu luật định.

Khách đọc các khiếu nại của chính mình. Đọc của người khác trả 404, cùng cách với lệnh không tồn tại, mã `COMPLAINT_NOT_FOUND`.

`support` nhận việc bằng `complaint_assign`. Nếu `subject` hoặc `body` chứa `display_name` của chính nhân sự đó, hàm trả `COMPLAINT_CONFLICT` và không gán. Người bị khách nêu tên không phải người đóng khiếu nại.

Đóng bằng `complaint_resolve`, ghi `result` từ 1 đến 2000 ký tự và `outcome` là `upheld` hoặc `rejected`. Đóng là dòng mới trong `complaint_events`. Hàng gốc không sửa văn bản khách đã gửi. Quá hạn vẫn đóng được. Báo cáo tháng đếm số vụ quá hạn chưa đóng, không chặn đóng.

Quy trình điểm k mô tả đúng các trạng thái này. Bản website và bản trong `docs/ops/quy-trinh/khieu-nai.md` cùng một hash khi đã `issued`.

## 10. Quy trình Điều 8 khoản 6

Mười điểm khoản 6 Điều 8 Nghị quyết 05/2025/NQ-CP, mỗi điểm một tệp và một mã:

| Mã             | Điểm | Tệp                                          | Đăng website khi đã `issued` |
| -------------- | ---- | -------------------------------------------- | ---------------------------- |
| `risk`         | a    | `docs/ops/quy-trinh/rui-ro-bao-mat.md`       | Không                        |
| `issuance`     | b    | `docs/ops/quy-trinh/phat-hanh.md`            | Có                           |
| `custody`      | c    | `docs/ops/quy-trinh/luu-ky.md`               | Có                           |
| `trading`      | d    | `docs/ops/quy-trinh/giao-dich-thanh-toan.md` | Có                           |
| `house`        | đ    | `docs/ops/quy-trinh/tu-doanh.md`             | Không                        |
| `aml`          | e    | `docs/ops/quy-trinh/phong-chong-rua-tien.md` | Không                        |
| `disclosure`   | g    | `docs/ops/quy-trinh/cong-bo.md`              | Có                           |
| `control`      | h    | `docs/ops/quy-trinh/kiem-soat-noi-bo.md`     | Không                        |
| `surveillance` | i    | `docs/ops/quy-trinh/giam-sat.md`             | Không                        |
| `complaints`   | k    | `docs/ops/quy-trinh/khieu-nai.md`            | Có                           |

Nội dung tệp phải khớp trạng thái hệ thống, không mô tả một công tắc không tồn tại:

- `rui-ro-bao-mat.md` dùng mục 7 của spec này và runbook.
- `phat-hanh.md` nói dịch vụ chưa cung cấp. `venue_controls.issuance_enabled` cố định false. Hàm đặt true trả `ISSUANCE_DISABLED`.
- `luu-ky.md` dùng spec giai đoạn C.
- `giao-dich-thanh-toan.md` dùng cổng vào lệnh, biểu phí, và cổng VND.
- `tu-doanh.md` nói sổ nhà cái chưa mở. `house_enabled` cố định false. Lệnh khách gửi `source = house_bot` vẫn bị bỏ như giai đoạn B.
- `phong-chong-rua-tien.md` dùng chính sách KYC/AML và mục 8. Tệp này không đăng công khai.
- `cong-bo.md` dùng mục 11.
- `kiem-soat-noi-bo.md` dùng ma trận vai trò và quy tắc hai người.
- `giam-sat.md` dùng sáu mẫu, gồm giới hạn độ sâu của `price_push`.
- `khieu-nai.md` dùng mục 9.

`procedure_versions` chỉ chèn. Mỗi dòng có `code`, `body_sha256` của tệp UTF-8, `status` là `in_dossier` hoặc `issued`, `mof_opinion_ref`, `actor_a`, `actor_b`. Hai actor vai trò `legal`, khác nhau. `issued` mà `mof_opinion_ref` rỗng hoặc ngắn hơn 4 ký tự thì check từ chối. Bản `in_dossier` được để trống mã ý kiến, vì đó là bản đang nằm trong hồ sơ xin phép, chưa phải bản sửa sau khi đã cấp.

Sửa một quy trình đã `issued` là dòng mới. Dòng cũ giữ nguyên. Website lấy dòng `issued` có `created_at` lớn nhất của đúng mã. Không có dòng `issued` thì website trả 404 cho mã đó.

Hash tệp trên đĩa lệch khỏi dòng `issued` mới nhất thì `just procedures-check` thoát khác 0. `DAY-1` gọi lệnh này.

## 11. Công bố

`disclosures` chỉ chèn. Bản nháp không có route công khai. `published_at` khác null thì khách đọc được.

| `kind`      | Ai xuất bản                 | Nội dung                                                                                                                                                                                  |
| ----------- | --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `fee`       | Không ai gõ số phí          | Route công khai trả thẳng `GET /api/fees`. Không có hàng `disclosures` để ghi một mức phí khác biểu                                                                                       |
| `procedure` | Hệ thống, từ bản `issued`   | Không nhập tay song song                                                                                                                                                                  |
| `listing`   | Hai `market`                | Gắn `listing_notice_id`. Niêm yết ở mục 6.4 cần hàng này đã `published`                                                                                                                   |
| `incident`  | Một `legal` và một `market` | Gắn `incident_id`                                                                                                                                                                         |
| `knowledge` | Một `legal`                 | Trang kiến thức. Không chứa một mức phí dạng số. Hàm từ chối nếu thân có dãy số đứng cạnh chữ `bps` hoặc `phí`                                                                            |
| `financial` | Một `legal`                 | Hash tệp báo cáo đã kiểm toán hoặc soát xét, kỳ báo cáo, `signed_at` của tổ chức kiểm toán. Tệp nằm ở kho ngoài database, cùng kiểu tách file của `KYC_STORE`, thư mục `DISCLOSURE_STORE` |
| `abnormal`  | Một `legal` và một `market` | Các việc bất thường còn lại ở Điều 15 khoản 3 điểm b. Giai đoạn này lưu hồ sơ, chưa nối báo in                                                                                            |

`GET /api/disclosures` không cần đăng nhập. Trả các hàng đã `published`, mới nhất trước. Không trả bản nháp.

### 11.1 Sự cố và 24 giờ

`incidents` chỉ chèn phần mở. Diễn biến là `incident_events` chỉ chèn. Mức là `S1`, `S2`, `S3`, `S4` đúng runbook.

Với `S1` hoặc `S2` và `customer_impact = true`, mốc 24 giờ là `opened_at + interval '24 hours'`. `book_resume` và cạnh mở lại một thị trường đã bị ngắt vì sự cố đó đòi một trong hai điều sau đã có trước mốc, hoặc đã có trước lúc mở cửa nếu mở cửa sau mốc:

- một `disclosures` kind `incident` của đúng sự cố, `published_at` không sau mốc
- một `incident_events` kind `below_threshold` do vai trò `legal`, với `note` không rỗng

Thiếu cả hai: `DISCLOSURE_LATE`, cửa không mở. `S3` và `S4` không kích hoạt cửa này. Người trực không tự gửi cơ quan từ cổng vận hành. Không có route email cơ quan.

`DAY-1` tạo một `S2` có `customer_impact` gắn với thị trường đã ngắt ở bước 7, xuất bản một công bố trong hạn, rồi người thứ hai mới đưa thị trường đó về `trading`. Ngắt cả sổ nằm ở test `BOOK-1`, không nhét vào ngày giả lập, vì mở lại cả sổ còn đòi đối soát sạch của mọi tài sản.

## 12. Báo cáo tháng

`regulatory_report_build --month YYYY-MM` đọc sổ của tiến trình và ghi một hàng `regulatory_reports` cộng một file JSON ở thư mục đích. Tháng là lịch `Asia/Ho_Chi_Minh`, từ 00:00 ngày đầu đến trước 00:00 ngày đầu tháng sau. Chạy lại cùng tháng khi dữ liệu không đổi trả cùng `content_sha256` và không chèn hàng mới. Dữ liệu đổi thì chèn phiên bản mới, hàng cũ giữ.

File và hàng chỉ có tổng. Các số là chuỗi nguyên.

- `venue_id`, `month`, `generated_at`, `content_sha256`
- từng thị trường: `market_id`, `status` cuối kỳ, số giao dịch, tổng `quote_amount`, tổng phí theo từng token, tổng `tax_amount`, giá đầu, giá cuối, giá cao, giá thấp
- từng lần đổi trạng thái niêm yết trong kỳ và `reference` của `listing_notices`
- số tài khoản theo từng `status` tại cuối kỳ, và số lần chuyển sang `approved` trong kỳ
- nạp và rút theo token: số món và tổng lượng, theo trạng thái cuối
- số lần đối soát `clean = false`
- số cảnh báo theo `rule`, số chưa có disposition
- từng sự cố `S1` và `S2`: id, mức, cờ ảnh hưởng khách, id công bố hoặc cờ `below_threshold`
- `issuance`: mảng rỗng
- mười quy trình: mã, trạng thái, hash

Phí tài sản cơ sở không quy ra VND trong gói này. Thuế chỉ có trên VND vì cách tính của giai đoạn B. `issuance` rỗng là đúng với `issuance_enabled = false`, không phải một trường bị quên. Test so từng tổng với một câu `SUM` trên cùng cửa sổ.

Route vận hành `POST /ops/reports/monthly` gọi đúng lệnh này. Không có route gửi đi. Ngày 10 là hạn pháp chế khi đã vận hành. Phần mềm không tự gửi và không chặn xuất nếu gọi trước ngày 10 của tháng sau.

## 13. Mười nhóm dữ liệu phải lưu

Điểm l khoản 2 Điều 15 liệt kê các nhóm phải giữ tại Việt Nam ít nhất mười năm. Khung gọi đầu ra của giai đoạn này là nhật ký mười nhóm dữ liệu phải lưu. Mười tệp dưới đây là danh sách kiểm của gói đó. Tám tệp đầu phủ điểm l. Hai tệp cuối là sổ cái và nhật ký hành động, vì hồ sơ kỹ thuật không cắt được số dư và người đã bấm.

| #   | Tệp                         | Nguồn                                       | Ghi ra file                                                              |
| --- | --------------------------- | ------------------------------------------- | ------------------------------------------------------------------------ |
| 1   | `giao-dich.jsonl`           | `orders`, `trades`                          | id, giá, khối lượng, hai `account_id`, thời điểm                         |
| 2   | `nguoi-khoi-tao.jsonl`      | `transfer_parties` vai `originator`         | ciphertext, không giải mã ra đĩa                                         |
| 3   | `nguoi-thu-huong.jsonl`     | `transfer_parties` vai `beneficiary`        | ciphertext                                                               |
| 4   | `thiet-bi.jsonl`            | `devices`                                   | `account_id`, `ua_hash`, thời điểm thấy                                  |
| 5   | `dia-chi-ip.jsonl`          | `sessions`, `orders`, `withdrawal_requests` | ip đã lưu, `account_id`, thời điểm                                       |
| 6   | `thong-tin-thiet-bi.jsonl`  | `devices.user_agent`                        | chuỗi thiết bị, `account_id`                                             |
| 7   | `ho-so-mo-tai-khoan.jsonl`  | `kyc_applications`, `kyc_documents`         | id, hash, đường dẫn kho. Không có byte ảnh, không có số giấy tờ dạng chữ |
| 8   | `tai-khoan-ngan-hang.jsonl` | `client_bank_accounts`                      | ciphertext và `kind`                                                     |
| 9   | `so-cai.jsonl`              | `ledger_entries`                            | toàn bộ cột sổ, gồm `business_code`                                      |
| 10  | `nhat-ky.jsonl`             | `audit_log`                                 | actor, action, ip, detail đã qua luật cấm số giấy tờ                     |

`retention_export --from --to --out` viết mười tệp và `manifest.json` gồm số dòng và SHA-256 từng tệp. Destin nằm trong worktree thì thoát khác 0 và không tạo file. `DAY-1` trỏ `--out` vào thư mục tạm. Mỗi tệp có ít nhất một dòng phát sinh trong ngày. Test giải mã trong bộ nhớ, bằng khóa test, để khẳng định tệp 2 và tệp 3 chứa họ tên đã nộp. Bản trên đĩa của hai tệp đó không chứa họ tên dạng UTF-8.

Lệnh này không xóa dữ liệu. Chưa có việc hủy dữ liệu cá nhân ngoài mười nhóm. Hết mục đích của dữ liệu khác là quyết định pháp chế, chưa có hàm xóa.

## 14. Quét phí và thuế VND

Phí và thuế đã ghi ở sổ `fee` và `tax` từ giai đoạn B. Tiền VND tương ứng vẫn nằm ở ngân hàng `client`, và `claim_gap` âm đúng bằng phần đó là trạng thái giai đoạn C đã chấp nhận, vì chỉ `claim_gap > 0` mới bẩn.

`sweep_request(kind, amount, actor_a, actor_b)` với `kind` là `fee` hoặc `tax`. Hai actor vai trò `reconciliation`, khác nhau. `amount` là số nguyên VND, lớn hơn 0.

Phần chưa quét, tính trong giao dịch sau `SELECT FOR UPDATE` hàng khóa của sổ:

```text
unswept_fee = net_credit(fee, VND) - net_debit(bank_fee_tax, business_code fee_sweep)
unswept_tax = net_credit(tax, VND) - net_debit(bank_fee_tax, business_code tax_sweep)
```

`amount` lớn hơn phần chưa quét: `SWEEP_EXCEEDS`, không có yêu cầu. Hàng yêu cầu bắt đầu ở `awaiting_bank`. Chưa có bút toán.

`fiatd` ghi sổ khi đã có hai dòng sao kê cùng `reference` của yêu cầu: dòng âm đúng `amount` trên tài khoản `purpose = client`, dòng dương đúng `amount` trên tài khoản `purpose = fee_tax`. Khi đó:

| Nợ             | Có            | Số lượng | `business_code`              |
| -------------- | ------------- | -------- | ---------------------------- |
| `bank_fee_tax` | `bank_client` | `amount` | `fee_sweep` hoặc `tax_sweep` |

`client_available` không có trong bút toán. Yêu cầu sang `posted` và lưu `tx_id`. Gọi lại khi đã `posted` trả cùng `tx_id`, không có bút toán thứ hai.

`bank_fee_tax` tăng bằng nợ, cùng hướng với `bank_client`. Token chỉ là `VND`. Chủ để trống. Trigger cân từng `(tx_id, token)` giữ nguyên.

Chưa có hai dòng sao kê thì yêu cầu nằm chờ. Không có hàm ghi sổ vì nhân sự xác nhận bằng lời.

## 15. Cấp độ 4 và gói hồ sơ

`docs/ops/cap-do-4.md` là phương án, không phải biên bản thẩm định. Tệp ghi các vùng: web khách, web vận hành, cổng công khai, `OPS_ADDR`, `signer`, `custodyd`, `fiatd`, PostgreSQL, `KYC_STORE`, `DISCLOSURE_STORE`, cổng metric. Tệp ghi việc repo đã làm được ở cuối giai đoạn này, và các mục còn trống trước khi khai thác:

- thẩm định của Bộ Công an, `assessment_ref` trống
- kiểm thử xâm nhập trên phạm vi đã chốt, `pentest_ref` trống
- nhật ký tập trung đang chạy ngoài stdout của tiến trình
- phân vùng mạng của môi trường thật
- HSM hoặc cụm khóa lạnh
- diễn tập mất ví nóng

`licensing_pack --out` viết thư mục ngoài worktree, gồm hash của phương án cấp độ 4, hash mười quy trình, báo cáo tháng của `DAY-1`, manifest mười nhóm, và một file `gaps.json` với sáu mục trên để `ref = null`. Có bất kỳ chuỗi `đạt cấp độ 4` hoặc `assessment_ref` khác null do phần mềm tự điền thì `PACK-1` fail. Người chạy không có cờ để điền `assessment_ref`. Cột đó chỉ nhận giá trị từ một migration sau này, khi có số văn bản, và migration đó không thuộc giai đoạn này.

Quyết định 96/QĐ-BTC là thủ tục nộp. Gói này là phần kỹ thuật tương ứng khoản hồ sơ về quy trình và về hệ thống. Giấy đề nghị, điều lệ, vốn và danh sách nhân sự không do lệnh này tạo.

## 16. Tắt công cụ mint

`create_rest` của bản không feature giữ nguyên giai đoạn A: không có `/api/drip`, không có `/api/admin`. OpenAPI công khai và `packages/shared/ops.openapi.json` không có hai đường đó, không có thao tác cộng `client_available` từ không có đối ứng.

`main` kiểm thêm: `VENUE_ID=vn` và binary đang dịch với `test-tools` thì thoát mã khác 0 trước khi nghe cổng. `just backend` vẫn dùng `test-tools` cho sổ thử. Muốn chạy tiến trình sổ `vn` thì dùng binary không feature.

`apps/ops` không có thành phần faucet. Build khách dùng cho ngày giả lập không đặt `NEXT_PUBLIC_TEST_TOOLS`. `FaucetDialog` vì vậy không có trong bundle đó. Test giai đoạn A trên bản có cờ vẫn hiện hộp thoại khi biến này bật.

`DAY-1` so `net_debit(opening)` của `vn` trước và sau. Hai số bằng nhau. Mọi `business_code` phát sinh trong ngày thuộc các mã đã có của A, B, C cộng `fee_sweep` và `tax_sweep`.

## 17. Schema

Một file migration thêm giá trị enum, file sau mới ghi giá trị đó.

```sql
ALTER TYPE ledger_account ADD VALUE 'bank_fee_tax';
```

File sau. `bank_fee_tax` chỉ hợp lệ khi `owner_account_id` null và `token_ticker = 'VND'`.

```sql
CREATE TYPE staff_role AS ENUM (
    'kyc', 'withdrawals', 'market', 'reconciliation',
    'compliance', 'engineering', 'legal', 'support'
);

ALTER TABLE staff_members
    ADD COLUMN signing_address TEXT,
    ADD COLUMN disabled_at TIMESTAMPTZ;

CREATE UNIQUE INDEX staff_signing_address
    ON staff_members (venue_id, signing_address)
    WHERE signing_address IS NOT NULL;

CREATE TABLE staff_role_events (
    id BIGSERIAL PRIMARY KEY,
    staff_id UUID NOT NULL REFERENCES staff_members (id),
    role staff_role NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('grant', 'revoke')),
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_b IS NULL OR actor_a <> actor_b)
);

CREATE TABLE staff_sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    staff_id UUID NOT NULL REFERENCES staff_members (id),
    token_hash BYTEA NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    expires_at TIMESTAMPTZ NOT NULL,
    ip TEXT
);

CREATE TABLE venue_controls (
    venue_id TEXT PRIMARY KEY REFERENCES venues (id),
    trading_halted BOOLEAN NOT NULL DEFAULT FALSE,
    issuance_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    house_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    CHECK (NOT issuance_enabled),
    CHECK (NOT house_enabled)
);

ALTER TABLE accounts
    ADD COLUMN close_only BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE account_status_events
    ADD COLUMN actor_staff_id_b UUID REFERENCES staff_members (id);

ALTER TABLE audit_log
    ADD COLUMN actor_staff_id UUID REFERENCES staff_members (id);

ALTER TABLE chain_observations
    ADD COLUMN counterparty_address TEXT;

CREATE TABLE market_status_events (
    id BIGSERIAL PRIMARY KEY,
    market_id TEXT NOT NULL REFERENCES markets (id),
    status market_status NOT NULL,
    reason TEXT NOT NULL,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_b IS NULL OR actor_a <> actor_b)
);

CREATE TABLE circuit_breakers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    band_bps INT NOT NULL CHECK (band_bps BETWEEN 1 AND 10000),
    window_seconds INT NOT NULL CHECK (window_seconds > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    UNIQUE (market_id, effective_at)
);

CREATE TABLE cancel_batches (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    market_id TEXT NOT NULL REFERENCES markets (id),
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE listing_filings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    notice_id UUID NOT NULL REFERENCES listing_notices (id),
    agency TEXT NOT NULL CHECK (agency IN ('mof', 'mps', 'sbv')),
    reference TEXT NOT NULL,
    body_sha256 BYTEA NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (notice_id, agency)
);

CREATE TABLE surveillance_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    enabled BOOLEAN NOT NULL,
    wash_window_seconds INT NOT NULL,
    cancel_window_seconds INT NOT NULL,
    cancel_min_count INT NOT NULL,
    cancel_ratio_bps INT NOT NULL CHECK (cancel_ratio_bps BETWEEN 1 AND 10000),
    cancel_move_bps INT NOT NULL,
    push_window_seconds INT NOT NULL,
    push_min_prints INT NOT NULL,
    push_max_print_quote NUMERIC(39, 0) NOT NULL,
    push_band_bps INT NOT NULL,
    risky_window_seconds INT NOT NULL,
    shared_window_seconds INT NOT NULL,
    shared_min_accounts INT NOT NULL CHECK (shared_min_accounts >= 2),
    pass_window_seconds INT NOT NULL,
    pass_near_bps INT NOT NULL CHECK (pass_near_bps BETWEEN 1 AND 10000),
    scan_interval_seconds INT NOT NULL CHECK (scan_interval_seconds > 0),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

CREATE TABLE surveillance_alerts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    rule TEXT NOT NULL CHECK (rule IN (
        'wash', 'cancel_burst', 'price_push',
        'risky_withdraw', 'shared_device', 'pass_through'
    )),
    subject_key BYTEA NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    detail JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, rule, subject_key, window_start)
);

CREATE TABLE surveillance_dispositions (
    id BIGSERIAL PRIMARY KEY,
    alert_id UUID NOT NULL REFERENCES surveillance_alerts (id),
    outcome TEXT NOT NULL CHECK (outcome IN ('not_suspicious', 'watch', 'report')),
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    note TEXT NOT NULL CHECK (char_length(note) <= 200),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE complaints (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    code TEXT NOT NULL,
    subject TEXT NOT NULL CHECK (char_length(subject) BETWEEN 1 AND 120),
    body TEXT NOT NULL CHECK (char_length(body) BETWEEN 1 AND 4000),
    opened_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, code)
);

CREATE TABLE complaint_events (
    id BIGSERIAL PRIMARY KEY,
    complaint_id UUID NOT NULL REFERENCES complaints (id),
    kind TEXT NOT NULL CHECK (kind IN ('assigned', 'resolved')),
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    outcome TEXT CHECK (outcome IN ('upheld', 'rejected')),
    result TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (kind <> 'resolved' OR (outcome IS NOT NULL AND char_length(result) BETWEEN 1 AND 2000))
);

CREATE TABLE procedure_versions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    code TEXT NOT NULL CHECK (code IN (
        'risk', 'issuance', 'custody', 'trading', 'house',
        'aml', 'disclosure', 'control', 'surveillance', 'complaints'
    )),
    body_sha256 BYTEA NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('in_dossier', 'issued')),
    mof_opinion_ref TEXT,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b),
    CHECK (status <> 'issued' OR char_length(mof_opinion_ref) >= 4)
);

CREATE TABLE incidents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    level TEXT NOT NULL CHECK (level IN ('S1', 'S2', 'S3', 'S4')),
    customer_impact BOOLEAN NOT NULL,
    reason TEXT NOT NULL,
    opened_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id)
);

CREATE TABLE incident_events (
    id BIGSERIAL PRIMARY KEY,
    incident_id UUID NOT NULL REFERENCES incidents (id),
    kind TEXT NOT NULL CHECK (kind IN ('note', 'below_threshold', 'reopened')),
    actor_staff_id UUID NOT NULL REFERENCES staff_members (id),
    note TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE disclosures (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN (
        'listing', 'incident', 'knowledge', 'financial', 'abnormal'
    )),
    body TEXT,
    body_sha256 BYTEA,
    listing_notice_id UUID REFERENCES listing_notices (id),
    incident_id UUID REFERENCES incidents (id),
    period TEXT,
    signed_at TIMESTAMPTZ,
    published_at TIMESTAMPTZ,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (
        kind IN ('knowledge', 'financial')
        OR published_at IS NULL
        OR (actor_b IS NOT NULL AND actor_a <> actor_b)
    )
);

CREATE TABLE fee_proposals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT REFERENCES markets (id),
    maker_fee_bps INT NOT NULL CHECK (maker_fee_bps BETWEEN 0 AND 10000),
    taker_fee_bps INT NOT NULL CHECK (taker_fee_bps BETWEEN 0 AND 10000),
    vat_bps INT NOT NULL CHECK (vat_bps BETWEEN 0 AND 10000),
    announced_at TIMESTAMPTZ NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL,
    proposer_id UUID NOT NULL REFERENCES staff_members (id),
    approver_id UUID REFERENCES staff_members (id),
    fee_schedule_id UUID REFERENCES fee_schedules (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (approver_id IS NULL OR proposer_id <> approver_id)
);

CREATE TABLE sweep_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    kind TEXT NOT NULL CHECK (kind IN ('fee', 'tax')),
    amount NUMERIC(39, 0) NOT NULL CHECK (amount > 0),
    reference TEXT NOT NULL UNIQUE,
    status TEXT NOT NULL CHECK (status IN ('awaiting_bank', 'posted')),
    tx_id UUID,
    actor_a UUID NOT NULL REFERENCES staff_members (id),
    actor_b UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (actor_a <> actor_b)
);

CREATE TABLE regulatory_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    month DATE NOT NULL,
    version INT NOT NULL,
    content_sha256 BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, month, version)
);

CREATE TABLE complaint_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    deadline_days INT NOT NULL CHECK (deadline_days BETWEEN 1 AND 90),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);
```

`venue_controls` được chèn một dòng cho `vn` và một dòng cho `internal`, cả hai cờ dịch vụ tắt, `trading_halted` tắt. Check trên bảng làm cho mọi hàng sau này cũng không bật được hai cờ đó. Gỡ check là một migration của spec sau, không phải một lời gọi hàm.

Role `exchange_ops` được `INSERT` vào các bảng chỉ chèn của mục này và được `EXECUTE` các hàm hai người. Không `UPDATE`, không `DELETE` trên `ledger_entries`, `audit_log`, `surveillance_alerts`, `surveillance_dispositions`, `complaints`, `procedure_versions`, `disclosures`, `regulatory_reports`, `incident_events`. `exchange_app` được `EXECUTE` `apply_market_status` để bộ ngắt giá chạy, và được `INSERT` cảnh báo. `exchange_app` không `EXECUTE` `halt_clear`, `fee_schedule_approve`, `sweep_request`.

`scripts/postgres/ledger_invariants.sql` thêm các kiểm tra, kết quả rỗng là đạt:

1. `net_debit(bank_fee_tax)` của `fee_sweep` lớn hơn `net_credit(fee)` cùng token VND, hoặc tương tự với `tax_sweep` và sổ `tax`.
2. Yêu cầu quét `posted` mà không có đúng một `tx_id` cân bằng `amount`.
3. `accounts.close_only = true` trong khi `status <> 'restricted'`.
4. Thị trường `vn` đang `trading` mà không có `listing_notices`, chỉ với các thị trường đã đi qua `apply_market_status`. Thị trường test của `MKT-3` đặt bằng superuser không bị câu này bắt. Câu này đọc `market_status_events`, không đọc mọi hàng `markets`.
5. `procedure_versions.status = 'issued'` với `mof_opinion_ref` null.
6. Trong `DAY-1` không dùng câu này. `MINT-1` và `DAY-1` tự so sổ `opening`.

`just drill-restore` chạy thêm các câu 1 đến 5.

## 18. HTTP

### 18.1 Cổng công khai

Thêm vào OpenAPI bản mặc định. `just types` sinh lại SDK khách. SDK khách không có phương thức `/ops`.

| Route                        | Xác thực     | Việc                                                                |
| ---------------------------- | ------------ | ------------------------------------------------------------------- |
| `GET /api/disclosures`       | Không        | Bản đã `published`                                                  |
| `GET /api/disclosures/{id}`  | Không        | Một bản đã `published`, khác thì 404                                |
| `GET /api/procedures`        | Không        | Năm mã công khai, chỉ bản `issued`                                  |
| `GET /api/procedures/{code}` | Không        | Thân markdown của bản `issued`. Mã nội bộ hoặc chưa ban hành: 404   |
| `POST /api/complaints`       | Bearer khách | Mở khiếu nại                                                        |
| `GET /api/complaints`        | Bearer khách | Danh sách của chính mình                                            |
| `GET /api/fees`              | Không        | Giữ giai đoạn B. Đây là biểu phí công bố, không đọc từ một bài viết |

### 18.2 Cổng vận hành

Schema riêng `packages/shared/ops.openapi.json`, sinh bởi `just types`, từ một `ApiDoc` không gồm router khách. Không đưa file này vào SDK khách.

Các route đều cần Bearer nhân sự, trừ `POST /ops/session`.

| Route                                | Vai trò                                       | Việc                                 |
| ------------------------------------ | --------------------------------------------- | ------------------------------------ |
| `POST /ops/session`                  | Chữ ký nhân sự                                | Mở phiên                             |
| `DELETE /ops/session`                | Phiên đang gửi                                | Thu hồi                              |
| `GET /ops/kyc/queue`                 | `kyc`                                         | Hàng `in_review`                     |
| `POST /ops/kyc/view`                 | `kyc`                                         | Giải mã một hồ sơ, ghi `kyc_view`    |
| `POST /ops/kyc/decide`               | `kyc`                                         | Gọi hàm một actor hoặc hàm hai actor |
| `POST /ops/withdrawals/approve`      | `withdrawals`                                 | Gọi `approve_withdrawal`             |
| `POST /ops/markets/status`           | `market`                                      | `apply_market_status`                |
| `POST /ops/markets/cancel-open`      | `market`                                      | Hủy hàng loạt                        |
| `POST /ops/book/halt`                | `market`                                      | Ngắt cả sổ                           |
| `POST /ops/book/resume`              | `market` và `reconciliation`                  | Mở cờ sổ, không mở từng thị trường   |
| `POST /ops/halts/clear`              | `reconciliation`                              | `halt_clear` hai người               |
| `POST /ops/fees/propose`             | `market`                                      | Đề xuất biểu                         |
| `POST /ops/fees/approve`             | `market`                                      | Duyệt biểu                           |
| `POST /ops/sweeps`                   | `reconciliation`                              | Yêu cầu quét                         |
| `GET /ops/surveillance`              | `compliance`                                  | Danh sách cảnh báo                   |
| `POST /ops/surveillance/disposition` | `compliance`                                  | Đóng bằng dòng mới                   |
| `POST /ops/accounts/close-only`      | `compliance`                                  | Cờ đóng vị thế                       |
| `POST /ops/complaints/assign`        | `support`                                     | Nhận khiếu nại                       |
| `POST /ops/complaints/resolve`       | `support`                                     | Đóng khiếu nại                       |
| `POST /ops/procedures`               | `legal`                                       | Chèn một phiên bản                   |
| `POST /ops/disclosures`              | `legal`, thêm `market` khi kind đòi hai người | Xuất bản                             |
| `POST /ops/incidents`                | `market`                                      | Mở sự cố                             |
| `POST /ops/reports/monthly`          | `legal`                                       | Xuất báo cáo tháng                   |
| `POST /ops/exports/retention`        | `legal`                                       | Xuất mười nhóm                       |
| `POST /ops/exports/licensing`        | `legal`                                       | Xuất gói hồ sơ                       |

Thiếu vai trò: HTTP 403, mã `ROLE_FORBIDDEN`, không ghi nghiệp vụ. Đủ vai trò nhưng sai người thứ hai: `SELF_APPROVAL`.

`GET /metrics` thêm gauge `surveillance_open` theo nhãn `rule`, và gauge `incident_disclosure_due_seconds` theo nhãn `incident_id` chỉ với sự cố đang mở, `customer_impact = true`, chưa có công bố và chưa có `below_threshold`. Không nhãn tài khoản, không nhãn IP.

## 19. Frontend

Bố cục, token màu, route và cách hai người duyệt hiện trên màn hình nằm ở [spec giao diện](07-giao-dien.md). Thư mục cổng nhân sự trong spec đó là `apps/frontend_admin`. Đây là cùng ứng dụng mà mục này gọi là `apps/ops`. Hợp đồng HTTP vẫn là cổng `/ops`.

Kênh khách, trong `apps/frontend`, thêm các trang đọc đúng route mục 18.1:

- biểu phí, dữ liệu từ `GET /api/fees`, có cả biểu đã công bố chưa tới ngày
- danh sách công bố và một trang chi tiết
- năm quy trình được đăng
- kiến thức, lọc `kind = knowledge`
- gửi khiếu nại và xem các vụ của mình

Trang biểu phí không lấy số từ một bài viết. Trang quy trình điểm e không có liên kết, vì route trả 404.

`apps/ops` là ứng dụng Next.js riêng, trỏ vào `OPS_ADDR`. Các màn: đăng nhập nhân sự, hàng KYC, hàng rút, trạng thái thị trường, đối soát, cảnh báo, khiếu nại, quy trình, công bố, nút xuất báo cáo. Ứng dụng này không nhúng SDK ví SaaS của khách (Turnkey đã loại trừ) và không có `FaucetDialog`.

Hai ứng dụng không gửi Bearer của nhau. Build vận hành của kênh khách không đặt `NEXT_PUBLIC_TEST_TOOLS`.

## 20. Kiểm thử phải có

Các test mới nằm trong `apps/backend/tests/`. `DAY-1` bật `test-tools` và `hot-signer` để gọi chain giả trong tiến trình, cùng kiểu giai đoạn C. Router HTTP mà `DAY-1` gọi cho đường khách và đường nhân sự là router không gắn drip.

**DAY-1.** Đúng mười một bước ở mục 1, trên một sổ `vn` tạo trong test. Cuối bước, `opening` không tăng, báo cáo tháng khớp `SUM`, mười tệp có dòng, `just procedures-check` bằng 0.

**MINT-1.** `cargo test -p backend` không feature: `POST /api/drip` trên router công khai trả 404, router vận hành không có đường đó. Một test khởi động logic của `main` với cấu hình `VENUE_ID=vn` dưới `cfg(test-tools)` nhận lỗi thoát, không mở socket. Cách làm là một hàm `reject_vn_test_tools()` mà `main` gọi, và test gọi cùng hàm đó.

**DUAL-1.** Một nhân sự duyệt hai lần một đề xuất phí: `SELF_APPROVAL`, không có `fee_schedules` mới. Một nhân sự `kyc` duyệt `hit_pep`: `APPROVAL_NEEDS_SECOND`. Hai nhân sự `kyc` duyệt được. `halt_clear` với một actor trên role `exchange_ops` không có hàm để gọi.

**PROC-1.** `GET /api/procedures/complaints` trả thân đúng hash bản `issued`. `GET /api/procedures/aml` trả 404 dù đã có bản `issued`. Chèn `issued` với `mof_opinion_ref` rỗng bị database từ chối.

**PACK-1.** `licensing_pack` viết `gaps.json` với `assessment_ref` null và `pentest_ref` null. Đích trong worktree thì lệnh thoát khác 0. File phương án và file gaps không chứa `đạt cấp độ 4`.

**SUR-1 đến SUR-6.** Mỗi mẫu một test, ngưỡng mặc định, đúng một cảnh báo. Lặp vòng quét không thêm hàng. `SUR-4` với `hit_sanctions` đưa tài khoản từ `approved` sang `restricted` và không hủy lệnh đang mở. `SUR-2` không đổi `accounts.status`.

**CLO-1.** `restricted` không cờ: đặt bán nhận `ACCOUNT_NOT_APPROVED`. Bật cờ: bán được nếu đủ số dư, mua nhận `ORDER_NOT_CLOSING`. Rút vẫn `ACCOUNT_NOT_APPROVED`.

**CAN-1.** Thị trường `trading` gọi hủy hàng loạt thì `MARKET_NOT_HALTED`, lệnh còn nguyên. Đưa vào `halt`, hai người hủy, `client_locked` của các lệnh đó về `client_available`, trạng thái lệnh `cancelled`. Người đã bật `halt` tự đưa về `trading` thì `SELF_APPROVAL`.

**BOOK-1.** Sổ có một thị trường `trading` và một token có chính sách, với một hàng đối soát sạch, không có số dư khách. Hai người ngắt cả sổ với `customer_impact = true`. Thị trường đó sang `halt` và cờ rút của token tắt. `book_resume` khi chưa có công bố và chưa có `below_threshold` trả `DISCLOSURE_LATE`. Sau một công bố trong hạn, cờ sổ tắt. Thị trường vẫn `halt`. Cờ rút không tự bật.

**BRK-1.** Thị trường có `band_bps = 1` và hai giá lệch nhau trong một lệnh ăn nhiều mức, hoặc hai lệnh liên tiếp trong cửa sổ. Sau commit, `status = halt`, lát đã khớp vẫn có trong `trades`. Lệnh tiếp theo `MARKET_NOT_TRADING`.

**SWP-D.** Thu 100 VND phí. Quét 101 bị `SWEEP_EXCEEDS`. Quét 100 khi chưa có sao kê thì `awaiting_bank` và `bank_client` không đổi. Đủ hai dòng sao kê thì `bank_fee_tax` tăng 100, `bank_client` giảm 100, `client_available` của người bán không giảm thêm. Gọi lại trả cùng `tx_id`.

**CMP-1.** Khách đọc khiếu nại của khách khác nhận 404. Nhân sự có `display_name` nằm trong thân khiếu nại không tự gán được. Một người `support` khác đóng được, có `result`.

**ISO-D.** Bearer khách gọi `GET /ops/kyc/queue` nhận 401. Bearer nhân sự gọi `POST /api/trade` nhận 401. `engineering` gọi xem KYC nhận 403 và không có dòng `kyc_view`.

**RES-D.** Tài khoản `restricted` vì `surveillance_sanctions`, một người `kyc` đưa về `approved` nhận `APPROVAL_NEEDS_SECOND`. Hai người đưa về được sau một sàng lọc `clear` mới.

`ledger_invariants.sql` câu 1 đến 5 xanh trong `just drill-restore`.

## 21. Thứ tự làm

1. Cổng mạng, phiên nhân sự, bootstrap, vai trò, `audit_log.actor_staff_id`. Test `ISO-D` và `MINT-1`. Chưa cần cảnh báo.
2. Hàm hai người cho hồ sơ, biểu phí, gỡ ngắt. Thu hồi `EXECUTE` một actor khỏi role ứng dụng. Test `DUAL-1`, `RES-D`. Sửa lời gọi `halt_clear` trong test cũ sang hai actor mà không đổi số của `WAL-4` và `WAL-5`.
3. Trạng thái thị trường, ngắt cả sổ, bộ ngắt giá, hủy hàng loạt, `close_only`. Test `CAN-1`, `BRK-1`, `CLO-1`.
4. Sáu mẫu, `counterparty_address`, disposition. Test `SUR-1` đến `SUR-6`.
5. Khiếu nại, mười tệp quy trình, công bố, sự cố 24 giờ. Test `PROC-1`, `CMP-1`.
6. Quét VND, báo cáo tháng, mười nhóm, gói hồ sơ, `DAY-1`. Test `SWP-D`, `PACK-1`.
7. Trang khách và `apps/ops`, rồi `just types`.

Bước 6 giả định bước 2 đã có hai người trên quét và trên biểu phí. Không ghi `bank_fee_tax` từ một route khách.

## 22. Việc cố ý chưa chốt

- Mã văn bản ý kiến Bộ Tài chính. Cột nhận chuỗi. Bản `in_dossier` là bản để nộp, chưa phải bản đã ban hành.
- Nhà cung cấp nhật ký tập trung, phạm vi kiểm thử xâm nhập, và lịch thẩm định Bộ Công an. `gaps.json` để trống các ref này.
- Mẫu báo cáo tháng mà cơ quan sẽ phát hành sau. Gói JSON là nguồn số. Ánh xạ sang mẫu là việc pháp chế, không đổi các tổng.
- Hạn khiếu nại 15 ngày là tham số vận hành. Pháp chế đổi bằng một dòng `complaint_parameters`.
- Ngưỡng sáu mẫu. Dòng migration là điểm bắt đầu để test có số. Tuân thủ đổi bằng dòng mới trước khi một tài sản `trading` trên sổ vận hành, đúng mục 8 của chính sách rủi ro.
- Gom bụi và quét phí đang nằm bằng tài sản cơ sở. Phí cơ sở vẫn là sổ `fee` bên trong cụm ví. Quét VND không đụng số đó.
- Đăng nhập nhân sự bằng passkey thay cho `personal_sign`. Muốn đổi thuật toán là một spec riêng. Bảng phiên giữ hash token, không giữ chứng thư.
