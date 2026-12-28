# Spec giai đoạn B: định danh, phí, thuế trên sổ VND

Spec con của [00-khung-san-pham.md](00-khung-san-pham.md). Đọc cùng [01-giai-doan-a.md](01-giai-doan-a.md). Giai đoạn này chỉ bắt đầu trên một nhánh đã đóng giai đoạn A: số dư chỉ đổi bằng bút toán, lệnh gắn `account_id`, phiên hoặc chữ ký đã được kiểm, faucet chỉ còn trong bản `test-tools`.

Giai đoạn này dựng sổ Việt Nam `vn` cạnh sổ thử `internal`. Sổ `vn` chỉ có cặp `*/VND`, chỉ tài khoản `approved` được đặt lệnh, phí lấy từ biểu giá đã công bố, lệnh bán của cá nhân và tổ chức nước ngoài sinh một lần khấu trừ, lệnh bán của tổ chức Việt Nam sinh sổ giá vốn. Chưa có nạp rút, chưa có cổng vận hành hai người, chưa nhận tiền thật.

**Không phải tư vấn pháp lý.** Suất 0,1%, cách làm tròn và thuế suất VAT trên phí là tham số trong database. Mặc định dưới đây là cách khung đã chọn để lập trình. Pháp chế đổi bằng một dòng tham số mới, không sửa giao dịch cũ. Trước khi phát hành bản tính thuế, pháp chế đối chiếu Thông tư 32/2026/TT-BTC.

## 1. Xong khi

Bốn điều dưới đây cùng đúng thì giai đoạn đóng. Cả bốn chạy trên sổ `vn`. Sổ `internal` giữ hành vi giai đoạn A để bộ test cũ còn xanh.

1. Tài khoản `draft`, `in_review`, `restricted`, `suspended` hoặc `closed` gửi đặt lệnh thì nhận `ACCOUNT_NOT_APPROVED`. Không có hàng `engine_events`, không có bút toán, không có lệnh.
2. Tạo thị trường trên sổ `vn` với `quote_ticker` khác `VND` thì database từ chối và API trả `QUOTE_NOT_VND`. Token `VND` có `decimals = 0`.
3. Tài khoản đã duyệt của cá nhân Việt Nam hoặc tổ chức Việt Nam đặt trên thị trường `foreign_only` thì nhận `INVESTOR_SCOPE`. Không có bút toán. Tài khoản nhà đầu tư nước ngoài đã duyệt đặt được trên thị trường đó.
4. Mỗi lần chuyển nhượng mà bên bán thuộc diện khấu trừ sinh đúng một dòng sổ `tax` với `business_code = tax_withholding` và đúng một dòng sao kê của bên bán. Bên mua của lần đó không có dòng thuế. Tổ chức Việt Nam bán thì không có dòng `tax`, có một dòng sao kê với `tax_amount = 0` và có sổ giá vốn của đúng lần bán đó.

Thêm các cổng ra vì khung đã ghi vào việc của giai đoạn này:

- Biểu phí có `announced_at` và `effective_at`. Dòng không phải biểu mở sổ thì `effective_at` cách `announced_at` ít nhất 30 ngày theo UTC. `GET /api/fees` trả biểu đang hiệu lực và biểu đã công bố chưa tới ngày. Lệnh bán trên sổ `vn` lưu `fee_schedule_id` của lần khớp.
- `POST /api/preview` trả phí và thuế bằng đúng hàm số nguyên mà lúc khớp sẽ dùng. Ước tính trên trình duyệt không còn là nguồn số khách nhìn thấy.
- Hồ sơ định danh mã hóa trước khi ghi. Ảnh giấy tờ nằm ngoài database giao dịch. `audit_log` và log tiến trình không chứa số định danh, số hộ chiếu hay byte ảnh.
- Mỗi lệnh đặt mới trên sổ `vn` có `device_id`, `client_ip` và `source`.
- Hai tài khoản có cùng một chủ sở hữu hưởng lợi không khớp với nhau. Trigger trên `trades` từ chối nếu matcher để lọt.
- `MON-9` và `ISO-5` trong [kế hoạch kiểm thử](../core/11-ke-hoach-kiem-thu.md) xanh, cùng bộ test mục 14.

## 2. Ngoài giai đoạn này

Chi tiết nạp rút và lưu ký nằm ở [03-giai-doan-c.md](03-giai-doan-c.md).

| Việc                                                                                       | Giai đoạn nhận                                                                |
| ------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| Nạp, rút, ví nóng ấm lạnh, ngân hàng, `suspense`, `client_custody`, `withdrawal_broadcast` | C                                                                             |
| Ngưỡng người thụ hưởng và tỷ giá quy đổi 1.000 USD                                         | C. Cột khai báo tài khoản chuyên dùng chỉ được thu thập, chưa đối soát sao kê |
| Cổng vận hành trên web, đăng nhập nhân sự, hai người duyệt biểu phí và duyệt rút           | D                                                                             |
| Gói báo cáo tháng, trang công bố website, niêm yết gửi đủ hồ sơ ba cơ quan                 | D                                                                             |
| Cho tài khoản `restricted` chỉ gửi lệnh đóng vị thế                                        | D, cùng giám sát                                                              |
| Hủy hàng loạt khi ngắt thị trường                                                          | D. Khách vẫn tự hủy được lệnh của mình                                        |
| Trạng thái `post_only` nhận lệnh limit không ăn thanh khoản                                | Cùng lúc làm loại lệnh `post_only`, sau A và trước E                          |
| `ioc`, `fok`, `post_only`, lệnh dừng                                                       | Sau A, trước E. Không nằm trong cổng đóng của giai đoạn này                   |
| Khóa API tách quyền đọc, giao dịch, rút                                                    | Sau khi phiên đã ổn. Chưa gắn quyền rút vào token phiên                       |
| Khách hàng nội bộ tự doanh, `source = house_bot`                                           | E                                                                             |
| Gọi hãng KYC, đối chiếu khuôn mặt tự động, danh sách cấm vận từ nhà cung cấp               | Sau giai đoạn này. Giai đoạn này lưu kết quả sàng lọc do nhân sự ghi          |
| Mẫu tờ khai và cách quy phí base sang VND cho giá vốn                                      | Pháp chế. Phần mềm lưu số đã khớp                                             |

Faucet của bản `test-tools` vẫn là cách cấp số dư trên sổ `vn` trong test và diễn tập. Bản sản xuất không có route đó. Không xây nạp VND để “có số mà bán”.

## 3. Chỗ giai đoạn này phải bịt

Giai đoạn A để lại các điểm sau. Chúng là đối tượng phải bị thay trên sổ `vn`.

| Việc sau giai đoạn A                                                    | Hệ quả nếu để nguyên                                                                   |
| ----------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `POST /api/session` tự tạo tài khoản và tài khoản đó được đặt lệnh      | Một chữ ký ví là đủ tư cách giao dịch                                                  |
| Phí đọc `markets.maker_fee_bps` và `markets.taker_fee_bps` tại lúc khớp | Đổi cột là đổi phí ngay, không có ngày công bố, giao dịch cũ không trỏ về biểu đã dùng |
| Chưa có sổ `tax`                                                        | Lệnh bán không khấu trừ và không có dòng sao kê                                        |
| `investor_scope` chưa có trên `markets`                                 | Engine không phân biệt được tài sản `foreign_only`                                     |
| Thị trường thử là cặp crypto/crypto trên venue `internal`               | Đưa nguyên ràng buộc đó sang sổ Việt Nam thì vi phạm đồng thanh toán VND               |

Code đang chạy, trước cả giai đoạn A, còn hai chỗ giai đoạn B phải thay khi chạm vào ước tính và phí. `apps/frontend/src/components/trade-panel/hooks/useOrderEstimate.ts` nhân giá bằng `parseFloat` rồi tính phí trên tổng quote cho cả chiều mua. `apps/backend/src/engine/executor.rs` tính phí người mua trên khối lượng cơ sở và phí người bán trên `quote_amount`, làm tròn về không bằng số nguyên. Hai công thức không cùng một số. Ước tính khách nhìn thấy phải gọi hàm dùng chung với executor.

`apps/backend/src/bin/init_exchange.rs` tạo mọi cặp trong `config.toml`. Khi `VENUE_ID=vn`, lệnh này dừng nếu file còn một cặp có quote khác `VND`, và dừng nếu token `VND` thiếu hoặc `decimals` khác 0.

## 4. Quyết định đã chốt

1. **Một tiến trình, một sổ.** Biến `VENUE_ID` là `internal` hoặc `vn`. Mọi câu lệnh của tiến trình đó lọc theo sổ này. Phiên của sổ kia bị từ chối `FORBIDDEN`. Không có bút toán xuyên hai sổ.
2. **Sổ `internal` không bị siết thành VND.** Dữ liệu và test giai đoạn A ở lại đó. Tài khoản `internal` không có `party_id` vẫn đặt được lệnh nếu `status = approved`. Migration gắn `approved` cho các tài khoản `internal` đã có.
3. **Sổ `vn` không nhận số dư từ `internal`.** Không có bước backfill số dư, lệnh hay hồ sơ sang `vn`.
4. **Danh tính pháp lý là `parties`, tư cách giao dịch là `accounts.status`.** Chữ ký ví chứng minh người giữ khóa của tài khoản. Chữ ký không tạo trạng thái `approved`.
5. **Một chủ, một tài khoản trên một sổ.** HMAC của số định danh hoặc hộ chiếu là khóa duy nhất. Tài khoản `closed` vẫn giữ HMAC đó. Sửa hồ sơ là bản ghi mới, không phải `UPDATE` đè bản đã nộp.
6. **Engine không đọc bảng hồ sơ.** Lúc duyệt, hệ thống ghi `account_match_keys`. Matcher chỉ đọc tập khóa đó và `investor_class` đã gắn trên tài khoản.
7. **Phí áp tại thời điểm khớp**, một `match_time` cho cả lệnh API, lấy `statement_timestamp()` của giao dịch sổ cái. `trades.fee_schedule_id` là nguồn đã thu. `orders.fee_schedule_id` là biểu của lần khớp gần nhất; trước lần khớp đầu nó là biểu đang hiệu lực lúc nhận lệnh.
8. **Thuế tính trên `pay` của từng lần khớp**, không tính trên `pay` trừ phí, không gộp nhiều lát của một lệnh thành một lần. Một lát có `tax_amount > 0` thì có đúng một dòng `tax`. `tax_amount = 0` thì không ghi dòng thuế.
9. **Làm tròn thuế mặc định là làm tròn lên.** `ceil(n / d) = (n + d - 1) / d` với số dương. Phí và VAT trên phí vẫn làm tròn về không. VND có `decimals = 0`, nên làm tròn lên là làm tròn lên đến đồng.
10. **VAT trên phí mặc định 0.** Cột `vat_bps` nằm trên biểu phí. Khác 0 thì mới ghi dòng `fee_vat`.
11. **Ảnh giấy tờ không nằm trong PostgreSQL.** Bảng chỉ giữ định danh tệp và hash. Byte mã hóa nằm ở thư mục `KYC_STORE`.
12. **Duyệt hồ sơ trong giai đoạn này là hàm `apply_account_status` và CLI gọi hàm đó.** Chưa có website vận hành. Hàm này là đường duy nhất được phép đổi `accounts.status`. Role `exchange_app` không có `UPDATE` trên cột đó.

## 5. Sổ `vn` và trạng thái tài khoản

### 5.1 Venue

Migration thêm dòng `venues.id = 'vn'`. `internal` giữ nguyên.

Tiến trình `VENUE_ID=vn` từ chối khởi động khi thiếu một trong các biến `PII_KEY`, `PII_HMAC_KEY`, `KYC_STORE`. Mỗi khóa là 32 byte, hex 64 ký tự. Tiến trình `internal` khởi động không cần ba biến đó. Route hồ sơ trên tiến trình `internal` trả HTTP 503, mã `KYC_DISABLED`.

`PII_KEY` và `PII_HMAC_KEY` khác nhau. Cả hai không ghi vào git, không ghi vào log, không ghi vào `audit_log.detail`.

### 5.2 Trạng thái

```text
draft ── nộp đủ hồ sơ ──► in_review ── duyệt ──► approved
                              │                    │
                              └── từ chối ──► draft ┘
approved ──► restricted | suspended | closed
restricted | suspended ──► approved
```

Khách chỉ đẩy được `draft → in_review` bằng cách nộp hồ sơ. Mọi cạnh còn lại do nhân sự đi qua `apply_account_status`.

| Trạng thái   | Đặt lệnh                 | Hủy lệnh của mình    | Đọc số dư của mình | Nộp hồ sơ             |
| ------------ | ------------------------ | -------------------- | ------------------ | --------------------- |
| `draft`      | Không                    | Không có lệnh để hủy | Có                 | Có                    |
| `in_review`  | Không                    | Không                | Có                 | Không. Hồ sơ đang chờ |
| `approved`   | Có, đúng diện thị trường | Có                   | Có                 | Không                 |
| `restricted` | Không                    | Có                   | Có                 | Không                 |
| `suspended`  | Không                    | Có                   | Có                 | Không                 |
| `closed`     | Không                    | Không                | Có                 | Không                 |

Nạp và rút chưa có route. Khi giai đoạn C gắn route, cùng cột `status` này: chỉ `approved` được ghi có và được tạo lệnh rút.

`POST /api/session` trên sổ `vn` với địa chỉ chưa có tài khoản thì tạo `accounts` trạng thái `draft`, `party_id` null, và mở phiên. Hành động này ghi `audit_log` với `action = account_opened`. Địa chỉ đã có tài khoản thì chỉ mở phiên.

`issue_session` của bản `test-tools` trên sổ `internal` vẫn tạo hoặc lấy tài khoản `approved` không có party, đúng giai đoạn A. Trên sổ `vn`, `issue_session` chỉ cấp phiên cho tài khoản đã có, không tự duyệt.

### 5.3 Loại chủ thể

| `party_kind`           | Diện nhà đầu tư | Thuế trên lệnh bán         |
| ---------------------- | --------------- | -------------------------- |
| `vn_individual`        | Trong nước      | Khấu trừ                   |
| `foreign_individual`   | Nước ngoài      | Khấu trừ                   |
| `vn_organization`      | Trong nước      | Sổ giá vốn, không khấu trừ |
| `foreign_organization` | Nước ngoài      | Khấu trừ                   |

`vn_individual` chỉ nhận `nationality = VN`. `foreign_individual` chỉ nhận quốc tịch khác `VN`. Quốc tịch là mã alpha-2.

Tổ chức cần ít nhất một chủ sở hữu hưởng lợi trước khi được duyệt. Cá nhân không cần dòng chủ sở hữu hưởng lợi. Khóa chống tự khớp của cá nhân là HMAC giấy tờ của chính họ.

## 6. Hồ sơ định danh

### 6.1 Trường bắt buộc

Máy chủ kiểm tra khuôn dạng trước khi mã hóa. Sai khuôn dạng: HTTP 400, mã `KYC_INCOMPLETE`, không ghi party.

| Loại               | Trường                                                                                                              | Khuôn dạng                                                                                                                                                   |
| ------------------ | ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Cá nhân Việt Nam   | `full_name`, `date_of_birth`, `nationality`, `address`, `national_id`, `phone`                                      | Ngày `YYYY-MM-DD`, năm từ 1900 đến ngày nộp. Số định danh đúng 12 chữ số. Điện thoại 8 đến 15 chữ số                                                         |
| Cá nhân nước ngoài | `full_name`, `date_of_birth`, `nationality`, `address`, `passport_number`, `tax_residency`, `dedicated_account_ref` | Hộ chiếu 6 đến 12 ký tự `A-Z` và `0-9` sau khi chuẩn hóa. `dedicated_account_ref` không rỗng, tối đa 64 ký tự. Giai đoạn C mới đối soát số này với ngân hàng |
| Tổ chức Việt Nam   | `legal_name`, `registration_number`, `address`, `representative_name`, `representative_id`                          | Số đăng ký không rỗng sau khi bỏ khoảng trắng. Số định danh người đại diện đúng 12 chữ số                                                                    |
| Tổ chức nước ngoài | `legal_name`, `registration_number`, `address`, `tax_residency`, `representative_name`, `representative_id`         | Như tổ chức Việt Nam, `representative_id` theo khuôn hộ chiếu                                                                                                |

Ảnh, theo `kyc_documents.kind`:

| Loại               | Kind bắt buộc                 |
| ------------------ | ----------------------------- |
| Cá nhân Việt Nam   | `id_front`, `id_back`, `face` |
| Cá nhân nước ngoài | `passport`                    |
| Tổ chức            | `registration`, `resolution`  |

`face` là ảnh đối chiếu khuôn mặt, dữ liệu nhạy cảm. Giai đoạn này chỉ lưu ảnh đã mã hóa. Không gọi dịch vụ so khớp khuôn mặt.

### 6.2 Mã hóa

Một module `apps/backend/src/kyc/crypto.rs` cung cấp `seal` và `open`. Chỗ khác không tự gọi AES.

- Thuật toán: AES-256-GCM.
- Bản ghi: 1 byte phiên bản `0x01`, 12 byte nonce ngẫu nhiên, phần ciphertext kèm tag.
- HMAC-SHA256 bằng `PII_HMAC_KEY`, trên chuỗi UTF-8 đã chuẩn hóa.

Chuẩn hóa trước HMAC:

- Số định danh: xóa khoảng trắng, giữ nguyên 12 chữ số. Đầu vào HMAC là `vn_individual:` cộng số đó.
- Hộ chiếu: xóa khoảng trắng, đổi sang chữ hoa ASCII. Đầu vào là `foreign_individual:` cộng quốc tịch alpha-2 cộng `:` cộng số hộ chiếu.
- Số đăng ký tổ chức: xóa khoảng trắng, chữ hoa. Đầu vào là `organization:` cộng số đó. HMAC này chặn mở hai tài khoản cho cùng một pháp nhân. Nó không đưa vào `account_match_keys`.
- Chủ sở hữu hưởng lợi dùng cùng quy tắc cá nhân, theo loại giấy họ khai.

`parties.id_hmac` là HMAC giấy tờ của chính chủ thể cá nhân, hoặc HMAC số đăng ký nếu là tổ chức. Unique `(venue_id, id_hmac)`.

### 6.3 Vòng đời hồ sơ

Nộp hồ sơ là một giao dịch:

1. Tài khoản đang `draft` và thuộc sổ của tiến trình.
2. Tạo `parties` nếu chưa có. Đã có thì giữ nguyên `id_hmac` hiện tại cho đến khi nhân sự từ chối.
3. Chèn `party_attributes`, mỗi trường một dòng, giá trị là bản `seal`.
4. Gắn các `kyc_documents` đã tải lên của chính tài khoản.
5. Với tổ chức, chèn `beneficial_owners`.
6. Chèn `kyc_applications`.
7. Chèn `account_status_events` trạng thái `in_review`.
8. Chèn `audit_log` action `kyc_submitted`. `detail` chỉ có `party_kind`, danh sách `document_id` và hash. Không có tên, không có số giấy tờ.

Đang `in_review` mà nộp tiếp: HTTP 409, mã `APPLICATION_PENDING`.

Nhân sự từ chối thì trạng thái về `draft`, đơn cũ ghi `decision = rejected`. Khách nộp đơn mới. Đơn mới được đổi trường định danh: chèn attribute mới, cập nhật `parties.id_hmac` sang giá trị mới trong cùng giao dịch. HMAC cũ ghi vào `party_id_history` và không còn chiếm unique. Đơn đã nộp không bị sửa tại chỗ.

Trùng `id_hmac` với party khác trên cùng sổ: HTTP 409, mã `DUPLICATE_IDENTITY`. Câu trả lời không chứa `account_id` của chủ đã có.

### 6.4 Duyệt

`apply_account_status(account_id, new_status, actor_staff_id, reason)` chạy trong database, `SECURITY DEFINER`. Ứng dụng không tự `UPDATE accounts.status`.

Muốn sang `approved`, hàm yêu cầu đồng thời:

- Trạng thái hiện tại là `in_review`, `restricted` hoặc `suspended`.
- `actor_staff_id` thuộc `staff_members` của đúng sổ.
- `staff_members.subject_account_id` null hoặc khác tài khoản đang duyệt. Sai thì mã `SELF_APPROVAL`.
- Đơn mới nhất có đủ trường và đủ kind tài liệu của mục 6.1.
- Dòng `screening_results` mới nhất của đơn đó có `outcome = clear`.
- Tổ chức có ít nhất một `beneficial_owners`.

Thiếu sàng lọc hoặc sàng lọc không phải `clear`: mã `SCREENING_REQUIRED`. `hit_sanctions` không duyệt được trong giai đoạn này. `hit_pep` cũng không duyệt được cho đến khi giai đoạn sau có người duyệt thứ hai. Nhân sự ghi sàng lọc bằng CLI `screening_record`, chỉ chèn, không sửa dòng cũ.

Khi duyệt thành công, cùng giao dịch:

- Ghi `account_status_events`.
- Ghi `accounts.investor_class` là `domestic` hoặc `foreign` theo mục 5.3.
- Xóa và ghi lại `account_match_keys`. Cá nhân: một HMAC giấy tờ của họ. Tổ chức: HMAC từng chủ sở hữu hưởng lợi. Tập rỗng thì hàm duyệt rollback.
- Ghi `audit_log` action `account_approved`, không kèm số giấy tờ.

Thêm chủ sở hữu hưởng lợi sau khi đã duyệt là một lệnh riêng, chỉ chèn. Lệnh đó từ chối với `OPEN_ORDERS` nếu tài khoản còn lệnh `pending` hoặc `partially_filled`. Hết lệnh mở thì ghi thêm owner và dựng lại `account_match_keys`.

CLI, cùng binary backend, không gắn vào router công khai và không có trong OpenAPI:

- `kyc_decide --actor <staff_uuid> --account <uuid> --status <status> --reason <text>`
- `screening_record --actor <staff_uuid> --application <uuid> --list <name> --version <text> --outcome <clear|hit_sanctions|hit_pep|inconclusive>`
- `kyc_view --actor <staff_uuid> --account <uuid>` in hồ sơ đã giải mã ra stdout và ghi `audit_log` action `kyc_view`

`--reason` dài tối đa 200 ký tự. CLI từ chối lý do có một dãy 9 chữ số liên tiếp, để số định danh không lọt vào cột lý do mà khách đọc lại được.

Ba lệnh này tin cậy máy chủ và role database của người chạy. Đây chưa phải kiểm soát cấp phép. Cổng vận hành và hai người duyệt nằm ở giai đoạn D. Test gọi thẳng `apply_account_status`, không cần CLI.

### 6.5 Tệp giấy tờ

`POST /api/kyc/documents` nhận multipart một tệp, tối đa 8 MiB. Magic byte phải là JPEG, PNG hoặc PDF. Sai: HTTP 400, mã `DOCUMENT_REJECTED`, không ghi đĩa.

Máy chủ `seal` nội dung, ghi file mode `0600` tại `{KYC_STORE}/{venue_id}/{account_id}/{document_id}`, rồi chèn `kyc_documents` với hash SHA-256 của plaintext và hash SHA-256 của byte đã seal. Trả `document_id` và hash plaintext một lần. Không có route tải ảnh cho khách.

Thiếu `KYC_STORE` trên sổ `vn` thì route trả 503 `KYC_DISABLED`. Test dùng thư mục tạm và xóa sau khi xong. Thư mục này không nằm trong git.

## 7. Thị trường sổ Việt Nam

### 7.1 Cột mới

`markets` nhận `venue_id`, `investor_scope`, `status`, `listing_notice_id`.

| Cột                 | Sổ `internal` sau migration | Sổ `vn` khi tạo mới                            |
| ------------------- | --------------------------- | ---------------------------------------------- |
| `venue_id`          | `internal`                  | `vn`                                           |
| `investor_scope`    | `any_verified`              | Bắt buộc, không mặc định ngầm trong API        |
| `status`            | `trading`                   | `pending_notice`                               |
| `listing_notice_id` | null                        | null cho đến khi có một dòng `listing_notices` |

Trigger `markets_vn_quote`:

- `venue_id = vn` và `quote_ticker <> 'VND'` thì từ chối.
- `venue_id = vn` và `base_ticker = 'VND'` thì từ chối.
- `quote_ticker = 'VND'` mà token `VND` không tồn tại hoặc `decimals <> 0` thì từ chối.

API tạo thị trường của bản `test-tools` bắt lỗi trigger và trả HTTP 400, mã `QUOTE_NOT_VND` hoặc `INVALID_PARAMETER`. Sổ `internal` vẫn tạo được cặp quote khác `VND`.

`init_exchange` đọc `VENUE_ID`. Với `vn`, gặp một cặp sai quote thì thoát khác 0 trước khi ghi cặp nào. Không bỏ qua từng dòng.

### 7.2 Trạng thái thị trường

Giai đoạn này chỉ cho đặt lệnh mới khi `status = trading`. Các trạng thái `pending_notice`, `post_only`, `halt`, `withdraw_only`, `delisted` đều trả `MARKET_NOT_TRADING` ở cổng vào, không ghi `engine_events`, không khóa số dư. Lệnh đang mở giữ nguyên. Khách hủy được lệnh của mình.

Chuyển một thị trường `vn` từ `pending_notice` sang `trading` đòi hỏi một dòng `listing_notices` của đúng thị trường. Dòng đó có `id`, `market_id`, `reference`, `recorded_at`. Nội dung công văn gửi ba cơ quan là hồ sơ giai đoạn D. Giai đoạn này chỉ cần mã tham chiếu đã được ghi trước khi mở khớp.

`post_only` theo nghĩa “chỉ nhận lệnh không ăn thanh khoản” làm cùng loại lệnh `post_only`, không làm trong giai đoạn này. Cho đến lúc đó, đặt `status = post_only` là ngừng nhận lệnh mới.

Cổng vào từ chối trước khi ghi `received`. Engine kiểm tra lại lúc lập khớp và lúc phát lại, vì trạng thái có thể đổi sau hàng `received`. Lúc đó ghi `rejected`, mã `MARKET_NOT_TRADING`, không bút toán.

### 7.3 Diện nhà đầu tư

Cổng vào, sau khi tài khoản đã `approved`:

| `investor_scope` | Tài khoản được đặt                   |
| ---------------- | ------------------------------------ |
| `any_verified`   | Mọi tài khoản `approved` của đúng sổ |
| `foreign_only`   | `investor_class = foreign`           |

Tài khoản `internal` không có party có `investor_class` null và chỉ được đứng trên `any_verified`. `foreign_only` từ chối họ với `INVESTOR_SCOPE`.

Sai diện: HTTP 403, mã `INVESTOR_SCOPE`, không ghi `received`. Phát lại mà diện không còn hợp lệ thì `rejected`, không khóa.

## 8. Cổng vào lệnh

Thứ tự trên sổ `vn`, trước khi ghi `engine_events`:

1. Phiên hoặc chữ ký hợp lệ, đúng sổ của tiến trình.
2. Có địa chỉ IP kết nối. Thiếu trên sổ `vn`: HTTP 400, mã `CLIENT_IP_REQUIRED`. Sổ `internal` vẫn cho phép IP null như giai đoạn A.
3. `status = approved` nếu đây là lệnh đặt. Hủy thì theo bảng mục 5.2.
4. Thị trường thuộc sổ này và đang `trading`.
5. `investor_scope` cho phép `investor_class`.
6. Tick, lô, kích thước, giá bảo vệ của lệnh market, như giai đoạn A.
7. Có biểu phí hiệu lực. Không có: HTTP 400, mã `FEE_SCHEDULE_MISSING`, không ghi `received`.

`TRUST_PROXY` mặc định tắt. Tắt thì IP là địa chỉ peer của kết nối. Bật thì IP là địa chỉ đầu tiên hợp lệ trong `X-Forwarded-For`. Header này không được đọc khi `TRUST_PROXY` tắt.

`source` do máy chủ gán. Có Bearer của phiên web thì `ui`. Chỉ có chữ ký lệnh thì `api`. Khách gửi `source` thì bỏ qua. Giá trị `house_bot` từ khách bị bỏ, không ghi.

Sau bước 7, ghi `received` kèm `device_id` và `ip`, rồi mới lập khớp. Phát lại kiểm tra lại bước 3, 4, 5 và biểu phí. Thiếu số dư và trần market vẫn là `rejected` sau `received`, như giai đoạn A.

## 9. Biểu phí

### 9.1 Bảng

`fee_schedules` chỉ được chèn. Role `exchange_app` không `UPDATE`, không `DELETE`.

Mỗi dòng có `venue_id`, `market_id` nullable, `maker_fee_bps`, `taker_fee_bps`, `vat_bps`, `announced_at`, `effective_at`, `opening`, `created_by`.

- `market_id` null là biểu của cả sổ.
- `opening = true` chỉ được trên biểu cả sổ, và mỗi sổ chỉ một dòng như vậy. Dòng này được phép `effective_at = announced_at`.
- Dòng khác phải thỏa `effective_at >= announced_at + interval '30 days'`. Khoảng này là 30 lần 24 giờ, tính trên `timestamptz` UTC.
- Ba suất là số nguyên từ 0 đến 10000.

Biểu hiệu lực của một thị trường tại `match_time` là dòng có `market_id` đúng thị trường và `effective_at` lớn nhất mà vẫn không vượt `match_time`. Không có dòng riêng thì dùng biểu cả sổ theo cùng quy tắc. Không có cả hai thì lệnh `vn` bị `FEE_SCHEDULE_MISSING`.

Sổ `internal` không có biểu thì phí lấy `markets.maker_fee_bps` và `taker_fee_bps` như giai đoạn A, `fee_schedule_id` null. Có biểu thì biểu thắng cột trên `markets`. Sổ `vn` không đọc hai cột đó để thu phí.

Đổi phí là chèn dòng mới. Dòng cũ giữ nguyên để giao dịch đã khớp còn trỏ tới. CLI `fee_schedule_insert` là đường ghi của giai đoạn này. Hai người duyệt một lần đổi phí là việc giai đoạn D; giai đoạn này chưa nhận lệnh đổi phí từ một tài khoản khách.

### 9.2 Công thức dùng chung

Hàm trong `apps/backend/src/ledger/money.rs`, kiểu `u128`. Preview và executor đều gọi hàm này. Tràn thì từ chối lệnh, mã `INVALID_PARAMETER`, không ghi một phần.

```text
quote_amount = floor(price * size / 10^base_decimals)
fee          = floor(amount * fee_bps / 10000)
vat          = floor(fee * vat_bps / 10000)
tax          = 0                                         nếu không thuộc diện khấu trừ hoặc quote_amount = 0
             = ceil(quote_amount * withholding_bps / 10000)   nếu thuộc diện khấu trừ
```

`amount` của phí người mua là `fill_size` của token cơ sở. `amount` của phí người bán là `quote_amount`. Suất maker và taker vẫn theo phía như `executor.rs`: bên đến sau chịu taker, bên đã nằm trên sổ chịu maker.

`seller_net = quote_amount - seller_fee - seller_vat - tax`. Nếu phép này âm, cả lệnh API bị `rejected` với mã `TAX_EXCEEDS_PROCEEDS`, không khớp lát nào, không khóa. Với suất mở sổ 10 bps và thuế 10 bps, các `pay` trong mục 14 không rơi vào nhánh này. Nhánh này chặn biểu phí cấu hình sai.

### 9.3 Công bố cho khách

`GET /api/fees?market_id=` không cần đăng nhập.

Trả `current` là biểu hiệu lực tại thời điểm gọi, và `upcoming` là các dòng đã có `announced_at <= now()` và `effective_at > now()` của thị trường đó hoặc của cả sổ. Số là chuỗi nguyên. Route này là kênh báo trước 30 ngày của giai đoạn này. Trang công bố trên website là giai đoạn D.

## 10. Thuế

### 10.1 Tham số

`tax_parameters` chỉ chèn. Mỗi dòng có `venue_id`, `withholding_bps`, `rounding`, `effective_at`.

Migration ghi một dòng cho `vn`: `withholding_bps = 10`, `rounding = up`, `effective_at` bằng thời điểm migration. Một dòng cho `internal`: `withholding_bps = 0`, `rounding = up`. Trigger từ chối `withholding_bps > 0` trên sổ khác `vn`.

Dòng hiệu lực là dòng có `effective_at` lớn nhất không vượt `match_time`. Giao dịch lưu `tax_parameter_id`. Đổi suất là dòng mới. Giao dịch cũ giữ số đã ghi.

`rounding = up` dùng công thức `ceil` ở mục 9.2. `rounding = down` dùng phép chia nguyên. Cả hai đều là số nguyên. Mặc định vận hành của sổ `vn` là `up`.

### 10.2 Ai bị khấu trừ

Bên bán có `party_kind` là `vn_individual`, `foreign_individual` hoặc `foreign_organization`: tính thuế trên `quote_amount` của lát đó.

Bên bán là `vn_organization`: `tax_amount = 0`, không có dòng `tax_withholdings`, có sổ giá vốn mục 10.4.

Bên mua không bị khấu trừ. Sổ `internal` có suất 0 nên mọi lát có `tax_amount = 0` và không có dòng thuế. Bộ test giai đoạn A vì vậy không phát sinh thêm bút toán.

### 10.3 Bút toán của một lát, khi có thuế hoặc VAT

Các dòng giai đoạn A giữ nguyên khi `tax = 0` và `vat = 0`. Không ghi dòng số lượng không.

Khi `tax > 0` hoặc `seller_vat > 0`, dòng quote trả cho người bán giảm tương ứng. Phần giảm sang sổ `tax` hoặc cộng thêm vào sổ `fee`.

Token báo giá, phần giai đoạn A cộng với các dòng mới:

| Nợ                        | Có                           | Số lượng                     | `business_code`       |
| ------------------------- | ---------------------------- | ---------------------------- | --------------------- |
| `client_locked` người mua | `client_available` người mua | `release - pay`              | `trade_quote_surplus` |
| `client_locked` người mua | `client_available` người bán | `seller_net`                 | `trade_quote`         |
| `client_locked` người mua | `fee`                        | `seller_fee`                 | `trade_quote_fee`     |
| `client_locked` người mua | `fee`                        | `seller_vat`, chỉ khi khác 0 | `fee_vat`             |
| `client_locked` người mua | `tax`                        | `tax`, chỉ khi khác 0        | `tax_withholding`     |

Token cơ sở, khi `buyer_vat = 0`, giữ cách giai đoạn A: người mua nhận `fill_size - buyer_fee`, sổ `fee` nhận `buyer_fee`. Khi `buyer_vat` khác 0, người mua nhận `fill_size - buyer_fee - buyer_vat`, và có thêm một dòng từ `client_locked` của người bán sang `fee` với `business_code = fee_vat`, số lượng `buyer_vat`, đơn vị là token cơ sở. `buyer_vat` tính trên `buyer_fee`. Tổng ba dòng bằng `fill_size`.

`ledger_entries` thêm `trade_id` nullable. Mọi dòng của lát khớp điền `trade_id`. Dòng khóa và mở khóa để null.

`trades` thêm `fee_schedule_id`, `buyer_vat`, `seller_vat`, `tax_amount`, `tax_parameter_id`. `tax_amount` là thuế của bên bán trên lát đó, mặc định 0 với giao dịch cũ.

Cùng giao dịch với lát khớp, nếu `tax_amount > 0`:

- Một dòng `tax_withholdings` cho đúng `trade_id`. Unique theo `trade_id`.
- Một dòng `statement_lines` của bên bán với `tax_amount` bằng cột trên `trades`.

Mỗi bên của mọi lát, kể cả thuế bằng 0, có đúng một `statement_lines` của vai trò mình. Unique `(trade_id, account_id, role)`. Bên mua luôn `tax_amount = 0`.

Số fixture `MON-9`, `base_decimals = 0`, giá `10000`, khối lượng `100`, nên `pay = 1000000`. Biểu 10 bps maker và 10 bps taker, `vat_bps = 0`, thuế 10 bps làm tròn lên. Phí người mua trên khối lượng 100 là 0. Phí người bán là 1000. Thuế là 1000. Người bán nhận 998000.

Hai điểm làm tròn phải có trong test, cùng suất thuế 10 bps, phí người bán 10 bps, VAT 0:

| `pay`     | Phí người bán | Thuế   | Người bán nhận |
| --------- | ------------- | ------ | -------------- |
| `1000000` | `1000`        | `1000` | `998000`       |
| `1`       | `0`           | `1`    | `0`            |
| `10001`   | `10`          | `11`   | `9980`         |

Với `pay = 1`, dòng phí người bán không ghi vì bằng 0. Dòng thuế vẫn ghi vì bằng 1.

### 10.4 Sổ giá vốn của tổ chức Việt Nam

Chỉ `vn_organization`. Cá nhân và tổ chức nước ngoài không có dòng trong hai bảng này.

Khi tổ chức Việt Nam mua, chèn `tax_lots`:

- `size_remaining = fill_size - buyer_fee`
- `original_size` bằng số đó
- `original_cost_quote = pay`
- `opened_by_trade_id` unique

`size_remaining = 0` thì không chèn lô.

Khi tổ chức Việt Nam bán, tiêu thụ lô theo `created_at` rồi `id`. Khối lượng cần tiêu là `fill_size` của lát bán, vì phí người bán nằm ở token báo giá. Mỗi lô bị tiêu sinh một `tax_lot_disposals`. Phần không còn lô sinh một dòng disposal với `open_lot_id` null và `cost_quote` null. Không ghi giá vốn bằng 0 cho phần không có lô.

`proceeds` của cả lát bán là `pay - seller_fee - seller_vat`. Chia `proceeds` theo khối lượng từng dòng disposal. Các dòng trừ dòng cuối dùng `floor(proceeds * size_i / fill_size)`. Dòng cuối nhận phần còn lại để tổng bằng `proceeds`.

Faucet và số dư mở sổ không tạo lô. Bán nhiều hơn số đã mua thì phần dư có `cost_quote` null. Giai đoạn C, khi có nạp, mới gắn nguồn lô cho tài sản nạp vào. Giai đoạn này không bịa giá mua.

## 11. Chống tự khớp theo chủ sở hữu hưởng lợi

Matcher bỏ qua maker khi giao của hai tập `account_match_keys` không rỗng, rồi đi tiếp mức sau, cùng cách đang bỏ qua cùng `account_id`. Lệnh đến không bị từ chối chỉ vì phía đối diện là người liên quan. Hết mức thì lệnh limit nằm lại, lệnh market trả phần chưa khớp như giai đoạn A.

Khóa trên sổ nhớ được copy từ `account_match_keys` lúc nhận lệnh. Đổi chủ sở hữu hưởng lợi khi còn lệnh mở đã bị từ chối ở mục 6.4, nên tập khóa trên sổ nhớ trùng bảng.

Trigger hoãn `trades_no_related_party` khi chèn `trades`: nếu hai tài khoản có cùng một `owner_hmac` thì rollback giao dịch sổ cái. Ứng dụng ghi `rejected` mã `RELATED_PARTY` trong giao dịch mới. Không ghi được hàng `rejected` thì engine không mở cổng nhận lệnh, cùng quy tắc phát lại của giai đoạn A.

Ràng buộc `buyer_account_id <> seller_account_id` giữ nguyên.

## 12. Thiết bị và IP

```text
devices
  id, account_id, user_agent, ua_hash, first_ip, last_ip, first_seen_at, last_seen_at
  unique (account_id, ua_hash)
```

`ua_hash` là SHA-256 của byte `User-Agent`. Chuỗi rỗng vẫn thành một thiết bị.

Ghi hoặc cập nhật `devices` khi mở phiên, khi nộp hồ sơ, khi đặt và khi hủy. Lệnh đọc không ghi. `orders` trên sổ `vn` có `device_id`, `client_ip`, `source` khác null. Truy vấn bất biến bắt các lệnh `vn` tạo sau migration mà thiếu một trong ba cột.

`engine_events` thêm `device_id` nullable. Lệnh trên sổ `vn` điền cột này ngay từ hàng `received`.

Log ứng dụng không in `User-Agent` đầy đủ cùng `account_id` trong cùng một dòng ở mức info. Cột database là chỗ lưu 10 năm. Metric không có nhãn tài khoản, IP hay thiết bị.

## 13. Schema

Migration nằm sau migration của giai đoạn A, tách làm hai file. File đầu chỉ `ALTER TYPE ledger_account ADD VALUE 'tax'`. File sau tạo bảng và ghi bút toán dùng giá trị đó. PostgreSQL chưa cho dùng giá trị enum mới trong cùng giao dịch đã thêm nó.

```sql
CREATE TYPE account_status AS ENUM (
    'draft', 'in_review', 'approved', 'restricted', 'suspended', 'closed'
);
CREATE TYPE party_kind AS ENUM (
    'vn_individual', 'foreign_individual', 'vn_organization', 'foreign_organization'
);
CREATE TYPE investor_class AS ENUM ('domestic', 'foreign');
CREATE TYPE investor_scope AS ENUM ('any_verified', 'foreign_only');
CREATE TYPE market_status AS ENUM (
    'pending_notice', 'trading', 'post_only', 'halt', 'withdraw_only', 'delisted'
);
CREATE TYPE screening_outcome AS ENUM (
    'clear', 'hit_sanctions', 'hit_pep', 'inconclusive'
);

ALTER TABLE accounts
    ADD COLUMN status account_status NOT NULL DEFAULT 'draft',
    ADD COLUMN party_id UUID,
    ADD COLUMN investor_class investor_class;

-- Sau backfill: tài khoản venue internal đã tồn tại chuyển sang approved.

CREATE TABLE parties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    kind party_kind NOT NULL,
    id_hmac BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (venue_id, id_hmac),
    UNIQUE (account_id)
);

ALTER TABLE accounts
    ADD CONSTRAINT accounts_party_fk FOREIGN KEY (party_id) REFERENCES parties (id);

CREATE TABLE party_id_history (
    id BIGSERIAL PRIMARY KEY,
    party_id UUID NOT NULL REFERENCES parties (id),
    id_hmac BYTEA NOT NULL,
    retired_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE party_attributes (
    id BIGSERIAL PRIMARY KEY,
    party_id UUID NOT NULL REFERENCES parties (id),
    application_id UUID NOT NULL,
    field TEXT NOT NULL,
    ciphertext BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE kyc_documents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    application_id UUID,
    kind TEXT NOT NULL,
    content_type TEXT NOT NULL,
    plaintext_sha256 BYTEA NOT NULL,
    sealed_sha256 BYTEA NOT NULL,
    byte_length INT NOT NULL CHECK (byte_length > 0 AND byte_length <= 8388608),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE kyc_applications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    party_id UUID NOT NULL REFERENCES parties (id),
    submitted_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    decision TEXT CHECK (decision IN ('approved', 'rejected')),
    decision_reason TEXT,
    decided_by UUID,
    decided_at TIMESTAMPTZ
);

CREATE TABLE beneficial_owners (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    party_id UUID NOT NULL REFERENCES parties (id),
    application_id UUID NOT NULL REFERENCES kyc_applications (id),
    owner_hmac BYTEA NOT NULL,
    name_ciphertext BYTEA NOT NULL,
    id_ciphertext BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE screening_results (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id UUID NOT NULL REFERENCES kyc_applications (id),
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    list_name TEXT NOT NULL,
    list_version TEXT NOT NULL,
    outcome screening_outcome NOT NULL,
    decided_by UUID NOT NULL,
    notes TEXT
);

CREATE TABLE staff_members (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    display_name TEXT NOT NULL,
    subject_account_id UUID REFERENCES accounts (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE account_status_events (
    id BIGSERIAL PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    status account_status NOT NULL,
    actor_staff_id UUID REFERENCES staff_members (id),
    reason TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE account_match_keys (
    account_id UUID NOT NULL REFERENCES accounts (id),
    owner_hmac BYTEA NOT NULL,
    PRIMARY KEY (account_id, owner_hmac)
);

CREATE TABLE devices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    user_agent TEXT NOT NULL DEFAULT '',
    ua_hash BYTEA NOT NULL,
    first_ip TEXT,
    last_ip TEXT,
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (account_id, ua_hash)
);

CREATE TABLE fee_schedules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT REFERENCES markets (id),
    maker_fee_bps INT NOT NULL CHECK (maker_fee_bps BETWEEN 0 AND 10000),
    taker_fee_bps INT NOT NULL CHECK (taker_fee_bps BETWEEN 0 AND 10000),
    vat_bps INT NOT NULL DEFAULT 0 CHECK (vat_bps BETWEEN 0 AND 10000),
    announced_at TIMESTAMPTZ NOT NULL,
    effective_at TIMESTAMPTZ NOT NULL,
    opening BOOLEAN NOT NULL DEFAULT FALSE,
    created_by UUID NOT NULL REFERENCES staff_members (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (opening OR effective_at >= announced_at + INTERVAL '30 days'),
    CHECK (NOT opening OR market_id IS NULL)
);

CREATE UNIQUE INDEX fee_schedules_one_opening
    ON fee_schedules (venue_id) WHERE opening;

CREATE TABLE tax_parameters (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    withholding_bps INT NOT NULL CHECK (withholding_bps BETWEEN 0 AND 10000),
    rounding TEXT NOT NULL CHECK (rounding IN ('up', 'down')),
    effective_at TIMESTAMPTZ NOT NULL,
    UNIQUE (venue_id, effective_at)
);

CREATE TABLE tax_withholdings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    trade_id UUID NOT NULL UNIQUE REFERENCES trades (id),
    seller_account_id UUID NOT NULL REFERENCES accounts (id),
    quote_amount NUMERIC(39, 0) NOT NULL CHECK (quote_amount >= 0),
    tax_amount NUMERIC(39, 0) NOT NULL CHECK (tax_amount > 0),
    withholding_bps INT NOT NULL,
    rounding TEXT NOT NULL,
    parameter_id UUID NOT NULL REFERENCES tax_parameters (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE tax_lots (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id UUID NOT NULL REFERENCES accounts (id),
    token_ticker TEXT NOT NULL REFERENCES tokens (ticker),
    opened_by_trade_id UUID NOT NULL UNIQUE REFERENCES trades (id),
    original_size NUMERIC(39, 0) NOT NULL CHECK (original_size > 0),
    original_cost_quote NUMERIC(39, 0) NOT NULL CHECK (original_cost_quote >= 0),
    size_remaining NUMERIC(39, 0) NOT NULL CHECK (size_remaining >= 0),
    cost_remaining NUMERIC(39, 0) NOT NULL CHECK (cost_remaining >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE tax_lot_disposals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    trade_id UUID NOT NULL REFERENCES trades (id),
    account_id UUID NOT NULL REFERENCES accounts (id),
    open_lot_id UUID REFERENCES tax_lots (id),
    size NUMERIC(39, 0) NOT NULL CHECK (size > 0),
    cost_quote NUMERIC(39, 0),
    proceeds_quote NUMERIC(39, 0) NOT NULL CHECK (proceeds_quote >= 0),
    CHECK ((open_lot_id IS NULL) = (cost_quote IS NULL))
);

CREATE TABLE statement_lines (
    id BIGSERIAL PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts (id),
    trade_id UUID NOT NULL REFERENCES trades (id),
    role TEXT NOT NULL CHECK (role IN ('buyer', 'seller')),
    quote_amount NUMERIC(39, 0) NOT NULL,
    fee_amount NUMERIC(39, 0) NOT NULL,
    vat_amount NUMERIC(39, 0) NOT NULL,
    tax_amount NUMERIC(39, 0) NOT NULL,
    fee_schedule_id UUID REFERENCES fee_schedules (id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (trade_id, account_id, role)
);

CREATE TABLE listing_notices (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    venue_id TEXT NOT NULL REFERENCES venues (id),
    market_id TEXT NOT NULL REFERENCES markets (id),
    reference TEXT NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);
```

`markets`, `orders`, `trades`, `engine_events`, `ledger_entries` nhận các cột đã nêu ở các mục trên. `ledger_entries.account` được phép là `tax` khi `owner_account_id` null, cùng kiểu với `fee`.

Trigger cân của giai đoạn A giữ nguyên: từng `(tx_id, token_ticker)` tổng nợ bằng tổng có. Dòng thuế làm cân vì người bán nhận ít đi đúng bằng số thuế.

Role `exchange_app` thêm:

- `INSERT`, `SELECT` trên các bảng hồ sơ, biểu phí, thuế, sao kê, thiết bị, sàng lọc.
- Không `UPDATE` và không `DELETE` trên `party_attributes`, `kyc_applications`, `kyc_documents`, `beneficial_owners`, `screening_results`, `fee_schedules`, `tax_parameters`, `tax_withholdings`, `statement_lines`, `account_status_events`.
- `INSERT`, `UPDATE`, `DELETE` trên `account_match_keys` và `devices`.
- `UPDATE` cột `status` của `accounts` bị thu hồi. Hàm `apply_account_status` là đường ghi.

## 14. HTTP

Giữ toàn bộ hợp đồng giai đoạn A. Thêm các route sau vào OpenAPI của bản mặc định. CLI nhân sự và route `test-tools` không đưa vào schema đó. `just types` sinh lại SDK.

| Route                                 | Xác thực                | Việc                                                                                                              |
| ------------------------------------- | ----------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `POST /api/kyc/documents`             | Bearer của chủ          | Tải một tệp. Trả `document_id`, `plaintext_sha256`                                                                |
| `POST /api/kyc/applications`          | Bearer của chủ          | Nộp hồ sơ. Body là `party_kind`, các trường mục 6.1, `document_ids`, và mảng chủ sở hữu hưởng lợi nếu là tổ chức  |
| `GET /api/kyc/application`            | Bearer của chủ          | Trạng thái, loại chủ thể, trường đã giải mã của chính mình, danh sách tài liệu gồm id và hash. Không trả byte ảnh |
| `GET /api/fees`                       | Không                   | Biểu hiện tại và biểu sắp hiệu lực                                                                                |
| `POST /api/preview`                   | Bearer hoặc chữ ký lệnh | Ước tính một lệnh. Không ghi `engine_events`, không bút toán                                                      |
| `POST /api/user` biến thể `statement` | Chủ đã xác thực         | Các `statement_lines` của chính chủ                                                                               |

`POST /api/preview` cần đăng nhập để biết `party_kind`, nên biết có khấu trừ hay không. Không cần `approved`, để người đang chờ duyệt vẫn xem được phí và thuế. Body giống lệnh đặt, không có `command_id`.

Cách chọn suất cho ước tính, đọc ảnh sổ lệnh đang phát, không khóa sổ:

- Lệnh market: suất taker, giá để tính `pay` là giá bảo vệ.
- Lệnh limit mua có giá lớn hơn hoặc bằng ask tốt nhất: suất taker. Không có ask, hoặc giá thấp hơn ask: suất maker.
- Lệnh limit bán đối xứng với bid.
- Ảnh sổ trống và lệnh là limit: suất maker.

Trả về các số dạng chuỗi: `quote_amount`, `fee_amount`, `fee_token`, `vat_amount`, `tax_amount`, `net_quote` khi là lệnh bán, `fee_schedule_id`, `tax_treatment` là `withholding` hoặc `cost_basis` hoặc `none`, `basis` là `limit` hoặc `protection`, `as_of` của ảnh sổ. Phí lệnh mua trả `fee_token` là token cơ sở. Phí lệnh bán trả `fee_token` là token báo giá. Đây là ước tính. Số thu là số lúc khớp.

Mã lỗi mới:

| Mã                     | HTTP |
| ---------------------- | ---- |
| `ACCOUNT_NOT_APPROVED` | 403  |
| `INVESTOR_SCOPE`       | 403  |
| `SELF_APPROVAL`        | 403  |
| `MARKET_NOT_TRADING`   | 400  |
| `QUOTE_NOT_VND`        | 400  |
| `FEE_SCHEDULE_MISSING` | 400  |
| `TAX_EXCEEDS_PROCEEDS` | 400  |
| `CLIENT_IP_REQUIRED`   | 400  |
| `KYC_INCOMPLETE`       | 400  |
| `DOCUMENT_REJECTED`    | 400  |
| `DUPLICATE_IDENTITY`   | 409  |
| `APPLICATION_PENDING`  | 409  |
| `OPEN_ORDERS`          | 409  |
| `SCREENING_REQUIRED`   | 409  |
| `RELATED_PARTY`        | 400  |
| `KYC_DISABLED`         | 503  |

`RELATED_PARTY` chỉ xuất hiện khi trigger bắt matcher khớp nhầm. Đường bình thường thì matcher bỏ qua và lệnh không nhận mã này.

Băng công khai vẫn không có `account_id`. Sao kê và hồ sơ chỉ trả cho chủ phiên. `account_id` của người khác trên các route này: HTTP 403, mã `FORBIDDEN`, không có thân dữ liệu.

## 15. Frontend

Sửa trên ứng dụng giao dịch hiện có, đủ để một khách đi hết cổng đóng trên sổ `vn`.

- `useOrderEstimate.ts` không còn là số hiển thị. Hook gọi `POST /api/preview` và đưa kết quả vào `OrderSummary.tsx`. Trong lúc chờ, ô ước tính để trống, không thế bằng phép nhân số thực.
- `OrderSummary.tsx` hiện phí đúng token, hiện thuế khi `tax_amount` khác 0, hiện dòng giá vốn khi `tax_treatment = cost_basis`, và ghi nhãn ước tính.
- `TradePanel.tsx` tắt nút đặt khi trạng thái khác `approved`, và hiện trạng thái lấy từ `GET /api/kyc/application`.
- Một mẫu nộp hồ sơ cho cả bốn `party_kind`, gồm tải tệp rồi nộp đơn. Đặt ở ngay trang giao dịch khi tài khoản chưa duyệt.
- Khi `GET /api/fees` có `upcoming`, một dòng trên `MarketHeader.tsx` hiện ngày hiệu lực và hai suất mới.

Chưa làm trang vận hành, chưa làm nạp rút, chưa hiện ảnh giấy tờ sau khi tải lên. Nút faucet giữ quy tắc giai đoạn A: chỉ khi `NEXT_PUBLIC_TEST_TOOLS=1`.

## 16. Kiểm thử phải có

Giữ bộ giai đoạn A trên `VENUE_ID=internal`. Bộ mới của sổ `vn` nằm trong `apps/backend/tests/`, bật `test-tools` để có faucet và `issue_session`. Mỗi test `vn` tự tạo token `VND` decimals 0, biểu mở sổ, tham số thuế và tài khoản qua API hồ sơ cộng `apply_account_status`. Không cập nhật `status` bằng SQL thường.

**KYC-1.** Tài khoản `draft` đặt lệnh. HTTP 403 `ACCOUNT_NOT_APPROVED`. Không có `engine_events` của `command_id` đó, không có `ledger_entries` mới của tài khoản.

**KYC-2.** Cùng kỳ vọng với `in_review`, `suspended` và `closed`. `suspended` vẫn hủy được một lệnh đã mở từ lúc còn `approved`: số khóa về khả dụng.

**KYC-3.** Cá nhân Việt Nam đã `approved` đặt được lệnh limit trên thị trường `any_verified`.

**KYC-4.** Nộp hồ sơ thiếu mặt căn cước thì `KYC_INCOMPLETE` và trạng thái còn `draft`. Nộp đủ thì sang `in_review`. Duyệt khi chưa có `screening_results` thì `SCREENING_REQUIRED`. Nhân sự có `subject_account_id` trỏ vào chính tài khoản thì `SELF_APPROVAL`.

**KYC-5.** Hai lần nộp cùng một số định danh trên sổ `vn` thì lần sau `DUPLICATE_IDENTITY`. Cột ciphertext không chứa 12 chữ số đó dưới dạng UTF-8. `audit_log.detail` của `kyc_submitted` không chứa 12 chữ số đó.

**MKT-1.** `CreateMarket` và câu `INSERT` trực tiếp với quote `USDC` trên sổ `vn` đều bị từ chối. Cặp đó không có trong `markets`. Cùng cặp trên `internal` vẫn tạo được.

**MKT-2.** Token `VND` với `decimals = 2` bị từ chối. Token `VND` với `decimals = 0` được chấp nhận.

**MKT-3.** Thị trường `vn` còn `pending_notice` từ chối lệnh đặt. Sau khi có `listing_notices` và status sang `trading`, lệnh được nhận. Đưa về `halt` thì lệnh mới bị `MARKET_NOT_TRADING`, lệnh cũ còn trên sổ và còn khóa.

**ISO-5.** Cá nhân Việt Nam đã duyệt đặt trên `foreign_only` thì `INVESTOR_SCOPE`, không bút toán. Cá nhân nước ngoài đã duyệt, cùng thị trường, đặt được. Đây là cổng đã đặt tên trong kế hoạch kiểm thử.

**MON-9.** Ba dòng `pay` trong bảng mục 10.3. Thuế đúng từng dòng, làm tròn lên. `pay = 1000000` sinh đúng một dòng `tax_withholding` và đúng một `statement_lines` của bên bán. Bên mua có một dòng sao kê với `tax_amount = 0` và không có dòng sổ `tax`.

**TAX-ORG.** Tổ chức Việt Nam mua một lát rồi bán đúng khối lượng đó. Lệnh bán không có dòng `tax`, không có `tax_withholdings`, có một `tax_lot_disposals` với `cost_quote` bằng `pay` của lệnh mua và `proceeds_quote` bằng `pay` bán trừ phí bán. Sao kê bán có `tax_amount = 0`.

**TAX-NONE.** Lệnh mua của cá nhân không sinh `tax_withholdings`.

**FEE-1.** Chèn biểu không phải `opening` với `effective_at` sớm hơn 30 ngày thì database từ chối. Đủ 30 ngày thì chèn được. `GET /api/fees` thấy dòng đó trong `upcoming` trước thời điểm hiệu lực, và thấy trong `current` khi `effective_at` đã qua.

**FEE-2.** Có hai biểu đã hiệu lực. Lát khớp gắn `fee_schedule_id` của biểu có `effective_at` muộn hơn. Cột `maker_fee_bps` trên `markets` để một số khác biểu; số phí trên `trades` bằng biểu, không bằng cột.

**FEE-3.** Xóa sạch biểu của một thị trường `vn` trong test rồi đặt lệnh thì `FEE_SCHEDULE_MISSING`, không có `received`.

**FEE-4.** `POST /api/preview` với fixture `pay = 1000000` trả `tax_amount = 1000` và `fee_amount = 1000` cho lệnh bán, và không thêm dòng sổ cái.

**OWN-1.** Hai tổ chức dùng chung một HMAC chủ sở hữu hưởng lợi. Lệnh mua của tổ chức này và lệnh bán của tổ chức kia cùng giá thì không sinh `trades`. Cả hai lệnh còn trên sổ. Một cá nhân thứ ba bán vào lệnh mua thì khớp với cá nhân đó. `INSERT` thẳng một `trades` giữa hai tổ chức thì trigger từ chối.

**DEV-1.** Lệnh đặt trên `vn` có `device_id`, `client_ip`, `source`. Bảng `devices` có một dòng của `User-Agent` đã gửi.

**REC-B.** `ENGINE_FAULT=after_commit` trên một lệnh bán cá nhân có thuế. Tiến trình mới thấy đúng một dòng thuế, đúng số dư, và gửi lại `command_id` không thêm dòng thuế thứ hai.

Truy vấn `scripts/postgres/ledger_invariants.sql` thêm bốn kiểm tra, kết quả rỗng là đạt:

1. Mỗi `tax_withholdings.tax_amount` khác tổng có của dòng `ledger_entries` cùng `trade_id` và `business_code = tax_withholding`.
2. Lát bán thuộc diện khấu trừ với `tax_amount > 0` mà không có đúng một dòng thuế, hoặc có dòng thuế khi `tax_amount = 0`.
3. Lát bán của `vn_organization` không có dòng thuế, và có ít nhất một `tax_lot_disposals`. Tổng `proceeds_quote` của các disposal đó khác `pay - seller_fee - seller_vat`.
4. Lệnh `vn` trạng thái khác null sau thời điểm migration mà thiếu `device_id`, `client_ip` hoặc `source`.

Diễn tập `just drill-restore` của giai đoạn A chạy thêm bốn kiểm tra này.

## 17. Thứ tự làm

1. Enum `tax`, venue `vn`, token VND, trigger quote, cột thị trường, cổng `INVESTOR_SCOPE` và `MARKET_NOT_TRADING`. Test `MKT-*` và `ISO-5` dùng tài khoản được hàm duyệt tạo từ party tối thiểu.
2. Trạng thái tài khoản, `apply_account_status`, đóng đường tự duyệt trên `vn`. Test `KYC-1` đến `KYC-3`.
3. Mã hóa, tệp, nộp hồ sơ, sàng lọc, thiết bị. Test `KYC-4`, `KYC-5`, `DEV-1`.
4. Biểu phí, hàm tiền dùng chung, preview, ngừng đọc cột phí của `markets` khi đã có biểu. Test `FEE-*`.
5. Sổ `tax`, sao kê, sổ giá vốn, khóa chủ sở hữu hưởng lợi, mở rộng truy vấn bất biến và kịch bản giết tiến trình. Test `MON-9`, `TAX-*`, `OWN-1`, `REC-B`.
6. Frontend mục 15, rồi `just types`.

Bước 5 giả định bước 4 đã có một hàm phí duy nhất. Không tính thuế trong executor bằng một công thức riêng của frontend.

## 18. Việc cố ý chưa chốt

- Pháp chế chưa xác nhận khấu trừ tại từng lần bán và làm tròn lên. Hệ thống chạy bằng dòng `tax_parameters`. Muốn đổi trước khi có khách, chèn dòng mới. Không sửa dòng migration gốc sau khi đã có giao dịch thật.
- `vat_bps` để 0 cho đến khi có kết luận phí giao dịch có chịu VAT hay không.
- Danh sách tài sản xin đưa vào giao dịch. Migration không chèn sẵn cặp `BTC/VND`.
- Nhà cung cấp KYC. Bảng `screening_results` nhận kết quả từ CLI. Gắn nhà cung cấp là việc ghi vào cùng bảng, dữ liệu gốc vẫn ở `KYC_STORE` trong lãnh thổ Việt Nam.
- Xoay `PII_KEY`. Giai đoạn này có một khóa. Đổi khóa là việc riêng, có đọc lại và seal lại.
- Đăng nhập nhân sự trên web. CLI dùng role database của máy chủ.
