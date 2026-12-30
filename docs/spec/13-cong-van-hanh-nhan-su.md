# Spec cổng vận hành nhân sự

Spec này bổ sung [07 giao diện](07-giao-dien.md) mục 8. Cổng `apps/frontend_admin` đã có khung, phiên và các hàng chờ tối thiểu. Nhân sự vẫn chưa quản lý đủ vòng đời từng mục, chưa theo dõi sổ sát, và chưa đổi được ngưỡng rủi ro trên cổng.

Đọc cùng [04 giai đoạn D](04-giai-doan-d.md), [05 giai đoạn E](05-giai-doan-e.md), [quản trị rủi ro](../core/09-quan-tri-rui-ro.md) và [chính sách KYC/AML](../core/02-chinh-sach-kyc-aml.md). Khi lệch về bút toán, hai người, hay trạng thái tài khoản, spec giai đoạn thắng. Khi lệch về màn hình, lọc, trang chi tiết và cửa ghi tham số trên cổng nhân sự, spec này thắng.

Spec này không đổi thuật toán khớp, không mở đòn bẩy trên sổ `vn`, không sửa sổ cái, không thêm loại lệnh. Token màu, mật độ bảng và luật phiên giữ mục 2 và mục 8.1 của spec 07.

Ra lệnh lập trình bằng `Làm vận hành N`. Một tin nhắn một đợt. Thứ tự ở mục 16. Chưa có lệnh thì chưa lập trình.

## 1. Xong khi

Cổng nhân sự trên sổ `vn` làm được năm việc sau, trên route `/ops` đã có hoặc route mục 12 đã thêm. Test giai đoạn A đến F và các mã `UI-8` đến `UI-12` vẫn xanh.

1. Mỗi mục ở mục 8 có đủ Tạo, Đọc, Thay, Đóng theo đúng nghĩa mục 4. Không còn màn chỉ đọc một bảng rồi một nút trên hàng đầu.
2. Mọi lần ghi đi qua đúng vai trò, đúng một người hoặc hai người, có lý do khi cửa đòi lý do, và có dòng `audit_log`.
3. Đổi ngưỡng rủi ro, hạn mức tài sản, ngắt giá, trần sổ và hạn mức nhà cái là chèn dòng mới từ cổng. CLI không còn là đường vận hành.
4. Việc hôm nay hiện hàng chờ theo vai trò và dải rủi ro mục 11. Người trực ngắt, siết ngưỡng, hoặc hạn chế tài khoản từ cùng chỗ đang xem số.
5. `engineering` không thấy hồ sơ, cảnh báo, hàng rút, hay trang tài khoản. `support` không thấy ảnh giấy tờ và không thấy tên mẫu giám sát.

Các mã nghiệm thu ở mục 15. Chúng không thay `DAY-1`, `DUAL-1`, `BOOK-1` hay `PILOT-DAY`.

## 2. Ngoài spec này

| Việc                                                | Chỗ nhận                                                               |
| --------------------------------------------------- | ---------------------------------------------------------------------- |
| Đổi khớp lệnh, loại lệnh, trần giá engine           | Spec giai đoạn A và engine                                             |
| Passkey nhân sự, ứng dụng di động                   | Spec 07 mục 2, chưa nhận                                               |
| Màn đặt lệnh hộ nhà cái trên cổng nhân sự           | Không làm. Bot nhà cái đi kênh khách của đúng tài khoản `kind = house` |
| Gửi email cơ quan, tự nhận đã đạt cấp độ 4          | Spec D và E. Phần mềm chỉ ghi mã tham chiếu                            |
| Tạo token, thị trường, faucet qua `POST /api/admin` | Chỉ bản `test-tools`. Cổng nhân sự không gọi `/api/admin`              |
| WebSocket riêng cho cổng nhân sự                    | Sau đợt 5, nếu làm mới 15 giây không đủ                                |
| Sổ nước ngoài ngoài các nút đã có ở `/foreign`      | Spec F. Spec này chỉ bắt các nút đó hết giá trị cứng                   |

## 3. Hiện trạng phải gỡ

Đối chiếu ngày viết spec. Cột “UI đang làm” là `apps/frontend_admin`. Cột “API đã có” là `apps/backend/src/api/rest/ops.rs`.

| Màn               | UI đang làm                                  | API đã có mà UI chưa gọi                          | Việc còn thiếu cả API                                                        |
| ----------------- | -------------------------------------------- | ------------------------------------------------- | ---------------------------------------------------------------------------- |
| `/`               | Đếm KYC, rút, cảnh báo, khiếu nại            | —                                                 | Dải rủi ro, làm mới, liên kết đúng hàng                                      |
| `/kyc`            | Hàng chờ, mở ảnh, duyệt hàng đầu             | `decide` nhận mọi `status` và `actor_b`           | Lọc, từ chối trên đúng hồ sơ, khối hai người                                 |
| `/markets`        | Ngắt và mở lại một cặp                       | Hủy lệnh mở, ngắt sổ, mở cờ sổ, phí, go-live      | Trang chi tiết, checklist niêm yết, `withdraw_only`, `delisted`, `post_only` |
| `/withdrawals`    | Bảng 200 dòng, duyệt ngay trên hàng          | —                                                 | Ngăn đủ đích, hai lần duyệt, lọc trạng thái                                  |
| `/reconciliation` | Đọc đối soát và danh sách quét               | `POST /ops/sweeps`, `POST /ops/halts/clear`, pool | Nút gỡ ngắt, yêu cầu quét, điều kiện tắt nút                                 |
| `/surveillance`   | Đóng cảnh báo mở đầu bằng `not_suspicious`   | `close-only`                                      | Chi tiết `detail`, ba outcome, liên kết tài khoản                            |
| `/complaints`     | Nhận việc                                    | `resolve`                                         | Thân vụ, hạn, đóng vụ                                                        |
| `/publications`   | Đọc mã quy trình, dải sự cố                  | Soạn quy trình, công bố, mở sự cố, ghi chú        | Bảng sự cố, form đủ trường                                                   |
| `/staff`          | Đọc tên và vai trò                           | Tạo nhân sự, cấp và gỡ vai trò                    | Lịch sử vai trò, tắt nhân sự, gắn `subject_account_id`                       |
| `/reports`        | Một đoạn chữ                                 | Xuất tháng, mười nhóm, gói cấp phép               | Các nút xuất                                                                 |
| `/parameters`     | Đọc tham số đang hiệu lực                    | —                                                 | Lịch sử và cửa chèn. `/risk` nhận việc ghi                                   |
| `/statistics`     | Tổng theo cửa sổ                             | —                                                 | Giữ đọc. Không biến thành chỗ ghi                                            |
| `/engineering`    | 50 hành động, không `detail`                 | —                                                 | Lọc theo thời gian. Vẫn không có khách                                       |
| `/pilot`          | Đọc `pilot_open`, `house_enabled`, `missing` | Arm, ủy quyền, diễn tập, daily close, filings     | Form đủ trường, không để mã API trần                                         |
| `/foreign`        | Ba nút giá trị cứng                          | Seal, arm, permit, ủy quyền nước ngoài            | Form thật, chỉ sổ nước ngoài                                                 |
| _(chưa có)_       | —                                            | —                                                 | `/assets`, `/risk`, `/accounts/[id]`, `/house`, `/markets/[id]`, `/fees`     |

Thoát hiện chỉ xóa `sessionStorage`. Phải gọi `DELETE /ops/session` rồi mới xóa.

Không có trang chi tiết, không lọc, không phân trang. Rút bị cắt 200 dòng phía server.

## 4. Luật CRUD trên cổng này

Mỗi mục quản lý có bốn việc. Chữ trên UI là tiếng Việt.

| Việc | Nghĩa trên cổng                                               | Cấm                                                         |
| ---- | ------------------------------------------------------------- | ----------------------------------------------------------- |
| Tạo  | Chèn nhân sự, đề xuất, sự cố, dòng tham số, yêu cầu quét      | Tạo số dư, tạo lệnh hộ khách, mint                          |
| Đọc  | Danh sách lọc được, trang hoặc ngăn chi tiết, lịch sử dòng cũ | Đưa số giấy tờ, ảnh gốc, Bearer vào URL, bảng, toast        |
| Thay | Chèn phiên bản mới với `effective_at`. Dòng cũ giữ            | `UPDATE` tại chỗ, dropdown ghi đè vai trò, sửa số lượng rút |
| Đóng | Ngắt, gỡ vai trò, disposition, resolve, delist, tắt nhân sự   | `DELETE` hàng, xóa cảnh báo, xóa khiếu nại                  |

Bảng chỉ chèn giữ nguyên: tham số, cảnh báo, disposition, khiếu nại, quy trình, công bố, sự kiện thị trường, `audit_log`, sổ cái. “Sửa biểu phí” là đề xuất rồi duyệt. “Xóa nhân sự” là `disabled_at`, phiên đang mở bị thu hồi.

Mọi lần ghi:

- Lý do khi cửa hiện có đòi lý do. Tối đa 200 ký tự. Cấm 9 chữ số liên tiếp. Ô đếm. Lỗi hiện trước khi gọi server.
- Nút phá hủy viền `danger`, chỉ đặc màu sau khi nhập xác nhận.
- Toast chỉ khi vừa xong hoặc lỗi vừa xảy ra. Trạng thái kéo dài nằm trên trang.
- Người trong `staff_cool_off_seconds` vào được cổng. Mọi nút duyệt tắt.
- Khối hai người dùng lại mục 8.2 spec 07. Không ô gõ UUID người thứ hai. Chọn từ danh sách nhân sự đủ vai trò, trừ chính mình. Người đã đứng chỗ 1 không bấm được chỗ 2.

Danh sách mặc định 50 dòng, tối đa 200. Có `limit` và `cursor`. Lọc theo trạng thái và khoảng thời gian khi bảng có cột đó. Tìm theo mã rút gọn hoặc mã khiếu nại. Không tìm theo số giấy tờ.

Sau mỗi lần ghi thành công, tải lại đúng hàng hoặc đúng trang. Không bắt người trực F5.

## 5. Khung, phiên, việc hôm nay

Giữ đăng nhập, header, thanh trái và luật vai trò của spec 07 mục 8.1. Thêm mục thanh trái:

| Mục       | Vai trò                                                      | Route                                                    |
| --------- | ------------------------------------------------------------ | -------------------------------------------------------- |
| Tài sản   | `market` hoặc `reconciliation`                               | `/assets`                                                |
| Biểu phí  | `market`                                                     | `/fees`                                                  |
| Rủi ro    | `legal`, `reconciliation`, `support`, `compliance`, `market` | `/risk`                                                  |
| Nhà cái   | `market` hoặc `reconciliation` hoặc `legal`                  | `/house`, chỉ khi `house_enabled`                        |
| Tài khoản | `kyc` hoặc `compliance` hoặc `withdrawals`                   | `/accounts/[id]`, không có mục lục trống trên thanh trái |

`/parameters` chuyển hướng sang `/risk`. `/statistics` giữ.

Thoát gọi `DELETE /ops/session`. Hết hạn, 401, mất phiên: xóa token, về đăng nhập.

`/` làm mới mỗi 15 giây khi tab đang mở. Mỗi vai trò chỉ thấy ô mình được đọc.

| Ô                                      | Ai thấy               | Dẫn tới           |
| -------------------------------------- | --------------------- | ----------------- |
| Hồ sơ `in_review`                      | `kyc`                 | `/kyc`            |
| Rút `requested` hoặc chờ người thứ hai | `withdrawals`         | `/withdrawals`    |
| Cảnh báo chưa disposition              | `compliance`          | `/surveillance`   |
| Khiếu nại chưa đóng                    | `support`             | `/complaints`     |
| Thị trường `halt` hoặc `post_only`     | `market`              | `/markets`        |
| Đối soát lệch hoặc rút đang tắt        | `reconciliation`      | `/reconciliation` |
| Sự cố `customer_impact` chưa công bố   | `legal` hoặc `market` | `/publications`   |
| Việc pháp chế còn mở trên `/pilot`     | `legal`               | `/pilot`          |

`engineering` không thấy các ô trên. Thấy một câu vào `/engineering`.

Dải rủi ro trên cùng trang, mục 11. Mỗi số dẫn tới đúng hàng, không dẫn tới trang trống.

## 6. Khối dùng chung

Ngoài khối hai người và ô lý do đã có:

- **Ngăn chi tiết.** Mở từ một hàng. Đóng thì bỏ dữ liệu nhạy cảm khỏi bộ nhớ trang. KYC vẫn theo mục 8.2 spec 07: watermark, không tải, không state toàn cục.
- **Lịch sử chỉ chèn.** Bảng mới nhất trên cùng. Cột người ghi, `effective_at`, lý do nếu có. Không nút sửa dòng cũ.
- **Xác nhận phá hủy.** Gõ lại mã cặp, mã tài sản, hoặc chữ `NGAT` tùy cửa. Không dùng `window.confirm`.

## 7. Hiện trạng từng hàng chờ phải hoàn thiện

Làm trên API đã có trước. Đợt 2 mục 16.

### 7.1 Hồ sơ

Hàng `in_review` giữ cột spec 07. Thêm lọc sàng lọc. Mở đúng hàng, không duyệt hàng đầu từ panel chung.

Ngăn hồ sơ: trạng thái, loại chủ thể, sàng lọc, ảnh watermark. Nút theo ma trận:

| Sàng lọc                  | Nút                                                                    |
| ------------------------- | ---------------------------------------------------------------------- |
| `clear`                   | Duyệt một người, hoặc từ chối / `restricted` một người, có lý do       |
| `hit_pep`, `inconclusive` | Chỉ khối hai người `kyc` để lên `approved`. Một người vẫn từ chối được |
| `hit_sanctions`           | Không có nút lên `approved`. Câu `SCREENING_BLOCKED`                   |

`APPROVAL_NEEDS_SECOND` hiện khối hai người, không hiện ô UUID.

### 7.2 Hàng rút

Cột: mã, tài sản, số lượng, đích rút gọn, trạng thái, thời điểm, đã có `approver_a` hay chưa. Ngăn duyệt hiện đủ đích, số lượng, tài sản, trạng thái sàng lọc địa chỉ nếu API trả. Không ô sửa số lượng.

`approve_withdrawal` giữ hai lần gọi, hai nhân sự `withdrawals`. Người thứ nhất thấy “Chờ người thứ hai”. Người đã duyệt không bấm lại. Không có nút từ chối trên cổng nếu hàm giai đoạn C chưa có đường từ chối. Không bịa nút đó.

### 7.3 Cảnh báo

Danh sách thêm lọc mẫu, mở/đã đóng, khoảng thời gian. Mở một cảnh báo gọi route chi tiết mục 12, hiện `detail` nội bộ: số đếm, id lệnh, id rút, id nạp, hash địa chỉ. Không hiện tên khách trên danh sách.

Disposition chọn `not_suspicious`, `watch` hoặc `report`, kèm ghi chú. Không sửa dòng cũ. `report` không gửi cơ quan và không báo khách.

Từ ngăn cảnh báo, `compliance` mở `/accounts/[id]` khi `detail` có `account_id`. Bật `close_only` chỉ khi tài khoản đang `restricted`. Câu spec 07 mục 8.5.

### 7.4 Khiếu nại

Ba nhóm: chưa nhận, đang xử lý, đã đóng. Ngăn hiện `subject`, `body`, hạn, người nhận. Nhận việc gọi assign. Nút tắt nếu tên mình nằm trong thân vụ. Đóng vụ cần `outcome` `upheld` hoặc `rejected` và `result` 1 đến 2000 ký tự. Không lối sang ảnh giấy tờ hay cảnh báo.

### 7.5 Đối soát

Giữ bảng lệch. Hàng bẩn nền `danger`. Gỡ ngắt rút: hai `reconciliation`, chỉ khi hàng mới nhất sạch và mới hơn lần ngắt. Nút tắt thì nói điều kiện chưa đạt.

Yêu cầu quét: loại, số không lớn hơn phần đã thu, hai người. Pool sweep cùng luật hai người khi `house_enabled`.

### 7.6 Nhân sự

Danh sách thêm trạng thái còn hiệu lực hay đã tắt. Tạo nhân sự: tên hiển thị và địa chỉ ký, một `legal`. Cấp và gỡ mọi vai trò: hai `legal`, người được cấp không phải một trong hai. Lịch sử `staff_role_events`, mới nhất trên cùng. Không dropdown ghi đè.

Tắt nhân sự và gắn `subject_account_id`: route mới mục 12, hai `legal`. Tắt thì thu hồi phiên. Không tắt `system`. Không tự tắt chính mình.

### 7.7 Công bố, sự cố, báo cáo, thí điểm

`legal` thấy đủ mười quy trình. Chèn phiên bản: hai `legal`, hash lấy từ tệp `docs/ops/quy-trinh/`, không dán hash tay. Bản chưa `issued` không có nút xem như khách.

Công bố đủ `kind` mục 11 spec D. `listing` hai `market`. `incident` và `abnormal` một `legal` và một `market`. `knowledge` và `financial` một `legal`. Không gõ số phí vào thân bài.

Sự cố: bảng mức, `customer_impact`, đồng hồ 24 giờ. Mở sự cố một `market`. Ghi chú diễn biến. `below_threshold` một `legal`. Header người có mục này giữ đồng hồ spec 07.

Báo cáo: nút xuất tháng, mười nhóm, gói cấp phép. Đích file ngoài repo. `assessment_ref` trống thì “Chưa thẩm định cấp độ 4.”

`/pilot` hiện thiếu sót bằng lời Việt, không để mã trần. Form ủy quyền đủ trường spec E. Arm, diễn tập, daily close, filings: đúng vai trò và hai người đã có trên API.

`/foreign` chỉ sổ nước ngoài. Mỗi nút có form đủ trường. Cấm giá trị `fixture-intl` trên UI vận hành.

## 8. Danh mục mục quản lý

Mỗi hàng là một mục. Cột cửa: 1 = một người, 2 = hai người.

### 8.1 Thị trường

Đọc: danh sách và `/markets/[id]`. Chi tiết có trạng thái, diện nhà đầu tư, lệnh mở, tick, lot, min size, `max_slippage_bps` đang hiệu lực, dòng `circuit_breakers` đang hiệu lực, biểu phí đang hiệu lực, người đã ngắt.

| Việc                                    | Ai                                   | Cửa                                                                |
| --------------------------------------- | ------------------------------------ | ------------------------------------------------------------------ |
| `trading` → `halt`                      | `market`                             | 1, lý do                                                           |
| `halt` → `trading`                      | `market` khác người đã ngắt          | 1, lý do. Cờ sổ đang tắt                                           |
| Đặt `post_only` từ `trading`            | `market`                             | 1, lý do                                                           |
| `trading` hoặc `halt` → `withdraw_only` | `market`                             | 2                                                                  |
| `withdraw_only` → `delisted`            | `market`                             | 2, hết lệnh mở                                                     |
| `pending_notice` → `trading`            | `market`                             | 2, đủ hồ sơ mục 6.4 spec D hoặc `asset_go_live` khi thí điểm đã mở |
| Hủy lệnh mở                             | `market`                             | 2, chỉ khi `halt` hoặc sổ đang ngắt                                |
| Ngắt cả sổ                              | `market`                             | 2, chọn `customer_impact`, lý do                                   |
| Mở cờ sổ                                | một `market` và một `reconciliation` | 2. Không tự mở từng thị trường                                     |
| Chèn `market_risk`                      | `market`                             | 1, đúng hàm đã có                                                  |
| Chèn `circuit_breakers`                 | `market`                             | 1                                                                  |
| Đề xuất biểu phí                        | `market`                             | 1                                                                  |
| Duyệt biểu phí                          | `market` khác người đề xuất          | 2                                                                  |

Không dropdown nhảy trạng thái. Thiếu hồ sơ niêm yết thì liệt kê mục thiếu. `delisted` không có nút về `trading`.

Tạo thị trường mới trên cổng: hai người, một `legal` và một `market`. Trạng thái đầu `pending_notice`. Quote sổ `vn` là `VND`. Không gọi `/api/admin`. Tick, lot, min size ghi lúc tạo. Đổi tick, lot, min size sau đó là hai `market`, có `effective_at`, không sửa lệnh đang mở.

Ngoại lệ cho bản nháp: thị trường còn `pending_notice`, chưa có thông báo niêm yết, biểu phí riêng, lệnh hay dữ liệu khác thì hai người (`legal` và `market`) sửa được tài sản cơ sở, diện nhà đầu tư, tick, lot, min size, hoặc gỡ hẳn. Giá trị trước và sau ghi vào `catalog_draft_events`, hành động ghi `audit_log`. `init_exchange` không khôi phục mục đã sửa hoặc gỡ.

### 8.2 Tài sản

`/assets` đọc chính sách đang hiệu lực, lịch sử, cờ `credits_enabled` và `withdrawals_enabled`.

Chèn `asset_policies`: hai người, một `market` và một `reconciliation`. Đủ cột spec C mục 6.1. Dòng mở sổ được hiệu lực ngay. Đổi `dust_atoms` hoặc `min_withdrawal_atoms` giữ luật 30 ngày. Đổi số xác nhận và hạn mức nóng, ấm, ngày là tham số rủi ro, hiệu lực theo `effective_at`.

Tạo token mới: hai người, một `legal` và một `market`. Không mint. Không gọi `/api/admin`.

Token chưa có chính sách, cấu hình lưu ký, số dư hay dữ liệu khác, và mọi thị trường của nó còn là bản nháp, thì hai người (`legal` và `market`) sửa được mã, tên, số lẻ hoặc gỡ hẳn. Thị trường nháp đổi mã hoặc bị gỡ theo. Đồng định giá của sổ không sửa, không gỡ.

Ngắt rút một tài sản vẫn là cửa giai đoạn C và D. Gỡ bằng `halt_clear`.

### 8.3 Biểu phí

`/fees` đọc đề xuất đang chờ và biểu đang hiệu lực, kể cả biểu đã công bố chưa tới ngày. Đề xuất và duyệt đúng mục 6.2 spec D. Check 30 ngày UTC giữ. Không tạo dòng `opening` từ cổng.

### 8.4 Nhà cái

`/house` chỉ khi `house_enabled`. Đọc hạn mức đang hiệu lực, vị thế theo token, `pool_owed`, cảnh báo `house_dominance` nếu người xem có `compliance` hoặc `market`. Không đọc hàng rút khách, không đọc KYC, không đọc sổ lệnh trước khi lệnh vào hàng.

Mở nhà cái: `POST /ops/house`, một `legal` và một `market`, đúng spec E. Chèn `house_limits`: một `market` và một `reconciliation`, đúng hàm đã có. Đóng nhà cái khi spec E cho phép: hai `legal`, không còn lệnh mở, không còn `pool_owed` khác không.

### 8.5 Tài khoản

`/accounts/[id]` không phải hàng chờ. Vào từ KYC, cảnh báo, hoặc rút.

| Vai trò                           | Được xem                                                                       | Được ghi                                                                       |
| --------------------------------- | ------------------------------------------------------------------------------ | ------------------------------------------------------------------------------ |
| `kyc`                             | Trạng thái, loại chủ thể, sàng lọc, lịch sử trạng thái. Ảnh chỉ sau `kyc/view` | Quyết định hồ sơ                                                               |
| `compliance`                      | Trạng thái, `close_only`, cảnh báo của tài khoản, hạn mức rủi ro đang áp       | `close_only`, chuyển `restricted` khi mẫu cho phép, siết `account_risk_limits` |
| `withdrawals`                     | Rút gần đây của tài khoản, hạn mức ngày còn lại                                | Duyệt rút từ ngăn rút, không từ trang này nếu chưa mở ngăn                     |
| `engineering`, `support`, `legal` | Không vào                                                                      | Không                                                                          |

Không hiện số giấy tờ trên trang này. Không có nút cộng số dư.

Siết hạn mức một tài khoản: chèn `account_risk_limits` chặt hơn dòng đang hiệu lực, một `compliance` hoặc một `market`, có lý do. Nới hạn mức: hai người cùng vai trò đã siết, không vượt `venue_risk_caps`. Khách vẫn tự siết trên kênh khách. Staff không nới hộ khách quá trần sổ.

## 9. Tham số rủi ro

`GET /ops/parameters` giữ để đọc dòng đang hiệu lực. Ghi là route mục 12. `/risk` xếp theo vai trò, cùng cách `desk.rs` đang cắt trường.

| Nhóm                      | Đọc                        | Ghi                         | Cửa                                         |
| ------------------------- | -------------------------- | --------------------------- | ------------------------------------------- |
| `tax_parameters`          | `legal`, `reconciliation`  | `legal`                     | 2                                           |
| `complaint_parameters`    | `legal`, `support`         | `legal`                     | 1, đúng spec D “pháp chế đổi bằng một dòng” |
| `compliance_parameters`   | `compliance`               | `compliance`                | 2                                           |
| `surveillance_parameters` | `compliance`               | `compliance`                | 2, đúng spec D mục 8.2                      |
| `venue_risk_caps`         | `market`                   | `market`                    | 2                                           |
| `circuit_breakers`        | `market`                   | `market`                    | 1                                           |
| `market_risk`             | `market`                   | `market`                    | 1                                           |
| `asset_policies`          | `market`, `reconciliation` | `market` + `reconciliation` | 2                                           |
| `house_limits`            | `market`, `reconciliation` | `market` + `reconciliation` | 2                                           |
| `user_bots_enabled`       | `market`                   | `market`                    | 2, gọi đúng `set_user_bots_enabled`         |

`venue_risk_caps` hiện là một hàng `UPDATE`. Đợt 1 chuyển sang lịch sử chỉ chèn: dòng hiệu lực là dòng `effective_at` lớn nhất không vượt lúc xét. Hàng đang chạy được chép thành dòng mở. Engine đọc dòng hiệu lực, không đọc một hàng bị ghi đè.

Form ghi hiện số đang hiệu lực bên cạnh ô số mới. `effective_at` mặc định là lúc gửi, không cho quá khứ. Gửi xong hiện dòng mới trong lịch sử. Dòng cũ không đổi.

`support` đọc hạn khiếu nại. Không ghi tham số giám sát. `compliance` không ghi trần sổ. `market` không ghi ngưỡng giám sát.

## 10. Việc không làm trên cổng

- Sửa số dư, sửa lệnh, xóa giao dịch.
- Tải ảnh KYC, xuất PII hàng loạt từ UI.
- Hiện tên mẫu giám sát trên kênh khách.
- Một người đứng cả hai chỗ.
- Dùng CLI `asset_policy_insert`, `fee_schedule_insert`, `halt_clear` làm đường vận hành. CLI giữ cho bootstrap, test và máy không có UI.
- Gọi `/api/trade`, `/api/drip`, `/api/admin` từ admin.

## 11. Theo dõi sát và chủ động rủi ro

Bám [09 quản trị rủi ro](../core/09-quan-tri-rui-ro.md). Cảnh báo không tự khóa số dư, trừ quy tắc đã viết: `risky_withdraw` với `hit_sanctions` đưa `approved` sang `restricted` bằng `system`.

### 11.1 Dải trên `/`

Làm mới 15 giây. Màu `danger` khi đang xấu, `warn` khi sắp hạn, `ok` khi sạch.

| Tín hiệu                                               | Ai thấy                         | Ngưỡng hiện                     |
| ------------------------------------------------------ | ------------------------------- | ------------------------------- |
| Sổ `trading_halted`                                    | `market`, `reconciliation`      | Đang ngắt                       |
| Số thị trường `halt`                                   | `market`                        | Lớn hơn 0                       |
| Đối soát `clean = false`                               | `reconciliation`                | Có hàng bẩn                     |
| Rút đang tắt theo tài sản                              | `reconciliation`, `withdrawals` | Cờ tắt                          |
| Cảnh báo mở quá 4 giờ                                  | `compliance`                    | Đếm                             |
| Sự cố `customer_impact` chưa công bố                   | `legal`, `market`               | Đồng hồ 24 giờ                  |
| Nhà cái: cảnh báo `house_dominance` mở                 | `market`, `compliance`          | Có dòng mở                      |
| Go-live bị `FILING_OVERDUE` hoặc `PREVIOUS_ASSET_OPEN` | `market`, `legal`               | Câu trên `/markets` và `/pilot` |

Chưa có API độ sâu sổ lệnh trên cổng ops thì không vẽ cột độ sâu. Không bịa số.

### 11.2 Hành động trên cùng màn đang xem số

Người trực không phải đi CLI.

- Từ `/markets` hoặc `/markets/[id]`: ngắt, `post_only`, hủy lệnh mở khi đủ cửa, chèn biên ngắt giá.
- Từ `/` hoặc `/reconciliation`: thấy rút đang tắt, vào gỡ ngắt khi đủ điều kiện.
- Từ `/risk`: siết ngưỡng bằng dòng mới khi mẫu đang kêu nhiều.
- Từ `/accounts/[id]`: `restricted` hoặc `close_only` khi vai trò và trạng thái cho phép.
- Từ `/house`: thấy hạn mức và vị thế. Vượt hạn mức thì lệnh nhà cái đã bị engine từ chối. UI không nới hạn mức một người.

Ngắt giá tự động vẫn do engine, actor `system`. Người `market` khác người đã ngắt mới mở lại. Có thể chuyển `withdraw_only` hoặc hủy hàng loạt khi đang `halt`.

### 11.3 Giám sát như việc đang mở

Cảnh báo mở là việc, không phải nhật ký. `/surveillance` mặc định lọc chưa đóng. Quá 4 giờ thì hàng `warn`. Disposition `watch` vẫn là việc chưa đóng trên dải hôm nay, đếm riêng với chưa có disposition. Chỉ `not_suspicious` và `report` rời hàng mở. Nếu schema hiện tại coi mọi disposition là đóng, đợt 1 giữ nguyên nghĩa đóng của spec D: có disposition thì `closed = true`. Đếm `watch` riêng chỉ khi API đã trả outcome mới nhất. Không đổi nghĩa `closed` trong im lặng.

## 12. HTTP

Giữ mọi route mục 18.2 spec D và các route E/F đã gắn trên `ops.rs`. Thêm các route dưới. Schema vào `packages/shared/ops.openapi.json`, sinh bằng `just types`. Không đưa vào SDK khách.

Mọi route cần Bearer nhân sự. Thiếu vai trò: 403 `ROLE_FORBIDDEN`. Sai người thứ hai: `SELF_APPROVAL`. Người trong thời gian chờ: không ghi được cửa duyệt.

### 12.1 Đọc thêm

| Route                               | Vai trò                                     | Việc                                                                                                              |
| ----------------------------------- | ------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `GET /ops/kyc/queue`                | `kyc`                                       | Thêm `screening`, `limit`, `cursor`                                                                               |
| `GET /ops/withdrawals`              | `withdrawals`                               | Thêm `status`, `limit`, `cursor`. Trả `approver_a` rút gọn, không trả tên                                         |
| `GET /ops/withdrawals/{id}`         | `withdrawals`                               | Đủ đích, số lượng, trạng thái, sàng lọc địa chỉ nếu có                                                            |
| `GET /ops/surveillance`             | `compliance`                                | Thêm `rule`, `open`, `limit`, `cursor`                                                                            |
| `GET /ops/surveillance/{id}`        | `compliance`                                | `detail` nội bộ, disposition mới nhất                                                                             |
| `GET /ops/complaints/{id}`          | `support`                                   | Thân vụ, hạn, sự kiện                                                                                             |
| `GET /ops/markets/{id}`             | `market`                                    | Chi tiết mục 8.1, checklist niêm yết                                                                              |
| `GET /ops/fees`                     | `market`                                    | Đã có. UI phải gọi                                                                                                |
| `GET /ops/assets`                   | `market` hoặc `reconciliation`              | Token, chính sách hiệu lực, cờ nạp rút                                                                            |
| `GET /ops/assets/{ticker}/draft`    | `legal`                                     | Token còn sửa, gỡ được hay bị chặn bởi dữ liệu nào                                                                |
| `GET /ops/assets/{ticker}/policies` | cùng                                        | Lịch sử chính sách                                                                                                |
| `GET /ops/parameters/history`       | cùng tập đọc `/ops/parameters`              | Lịch sử từng nhóm người đó được đọc                                                                               |
| `GET /ops/accounts/{id}`            | `kyc` hoặc `compliance` hoặc `withdrawals`  | Trường mục 8.5, theo vai trò                                                                                      |
| `GET /ops/staff/{id}/roles`         | `legal`                                     | Lịch sử vai trò                                                                                                   |
| `GET /ops/house`                    | `market` hoặc `reconciliation` hoặc `legal` | Hạn mức, vị thế, `pool_owed`. 404 khi nhà cái chưa mở                                                             |
| `GET /ops/risk/today`               | Bearer                                      | Dải mục 11.1, cắt theo vai trò                                                                                    |
| `GET /ops/audit`                    | `engineering` hoặc `legal`                  | Lọc `action`, khoảng thời gian, `limit`, `cursor`. Không `detail` chứa PII. `engineering` không thấy `account_id` |

`GET /ops/today` giữ. `/ops/risk/today` không thay bốn số hàng chờ.

### 12.2 Ghi thêm

| Route                               | Vai trò                       | Cửa                   | Việc                                          |
| ----------------------------------- | ----------------------------- | --------------------- | --------------------------------------------- |
| `POST /ops/staff/disable`           | `legal`                       | 2                     | Đặt `disabled_at`, thu hồi phiên              |
| `POST /ops/staff/subject`           | `legal`                       | 2                     | Gọi `staff_set_subject`                       |
| `POST /ops/parameters/surveillance` | `compliance`                  | 2                     | Chèn `surveillance_parameters`                |
| `POST /ops/parameters/complaints`   | `legal`                       | 1                     | Chèn `complaint_parameters`                   |
| `POST /ops/parameters/tax`          | `legal`                       | 2                     | Chèn `tax_parameters`                         |
| `POST /ops/parameters/compliance`   | `compliance`                  | 2                     | Chèn `compliance_parameters`                  |
| `POST /ops/parameters/risk-caps`    | `market`                      | 2                     | Chèn dòng trần sổ mới                         |
| `POST /ops/parameters/circuit`      | `market`                      | 1                     | Chèn `circuit_breakers`                       |
| `POST /ops/parameters/market-risk`  | `market`                      | 1                     | Gọi `market_risk_insert`                      |
| `POST /ops/parameters/house-limits` | `market` rồi `reconciliation` | 2                     | Gọi `house_limits_insert`                     |
| `POST /ops/parameters/user-bots`    | `market`                      | 2                     | Gọi `set_user_bots_enabled`                   |
| `POST /ops/assets/policies`         | `market` + `reconciliation`   | 2                     | Chèn `asset_policies`, cùng luật CLI hiện tại |
| `POST /ops/assets`                  | `legal` + `market`            | 2                     | Tạo token, không mint                         |
| `POST /ops/markets`                 | `legal` + `market`            | 2                     | Tạo thị trường `pending_notice`               |
| `POST /ops/assets/edit`             | `legal` + `market`            | 2                     | Sửa mã, tên, số lẻ của token nháp             |
| `POST /ops/assets/remove`           | `legal` + `market`            | 2                     | Gỡ token nháp cùng thị trường nháp của nó     |
| `POST /ops/markets/edit`            | `legal` + `market`            | 2                     | Sửa thị trường nháp                           |
| `POST /ops/markets/remove`          | `legal` + `market`            | 2                     | Gỡ thị trường nháp                            |
| `POST /ops/markets/params`          | `market`                      | 2                     | Đổi tick, lot, min size, `effective_at`       |
| `POST /ops/accounts/risk-limits`    | `compliance` hoặc `market`    | 1 khi siết, 2 khi nới | Chèn `account_risk_limits`                    |

Các `POST` đã có mà UI chưa gọi không đổi chữ ký, trừ khi thiếu `limit` đọc. UI đợt 2 gọi đúng chữ ký hiện tại.

Hàm SQL mới `SECURITY DEFINER`. Role ứng dụng không `UPDATE` bảng chỉ chèn. `exchange_ops` được `EXECUTE` hàm mới, không được `DELETE`.

Mã lỗi giữ bộ đang có. Thêm khi cần: `STAFF_DISABLED`, `ASSET_EXISTS`, `MARKET_EXISTS`, `RISK_CAP_LOOSEN`, `EFFECTIVE_IN_PAST`, `ASSET_IN_USE`, `MARKET_IN_USE`.

## 13. Giao diện

Giữ token, hàng 36px, thanh trái 232px của spec 07. Bổ sung:

- Mỗi danh sách có hàng lọc phía trên bảng.
- Hàng bấm được mở ngăn hoặc trang chi tiết. Nút trên hàng không phải chỗ duy nhất để quyết định.
- Trạng thái bằng lời Việt, mã API để cạnh.
- Số dùng `tabular-nums`, căn phải.
- Dưới 768px: ngăn chi tiết thành trang. Bảng cuộn ngang trong khung, không vỡ header.

`/risk` không dùng dropdown để “áp dụng ngay đè số cũ”. Nút là “Chèn dòng mới”.

`/accounts/[id]` không có trên thanh trái. Có liên kết quay lại hàng chờ vừa mở.

## 14. Thứ tự làm trong một đợt UI

1. Khung lọc, ngăn chi tiết, khối hai người chọn từ danh sách, gọi `DELETE /ops/session` khi thoát.
2. Gắn route đã có vào đúng màn.
3. Trang mới chỉ sau khi route đọc của trang đó đã có.
4. Không vẽ form giả khi API chưa nhận.

## 15. Nghiệm thu

| Mã     | Việc phải thấy                                                                                                             |
| ------ | -------------------------------------------------------------------------------------------------------------------------- |
| OPS-1  | `support` mở `/risk` không thấy form ngưỡng giám sát. Gọi `POST /ops/parameters/surveillance` nhận 403                     |
| OPS-2  | Đổi `cancel_min_count` tạo dòng mới. `GET /ops/parameters` trả số mới sau `effective_at`. Dòng cũ còn trong lịch sử        |
| OPS-3  | KYC mở đúng hồ sơ hàng thứ hai rồi từ chối. Hồ sơ hàng đầu không đổi                                                       |
| OPS-4  | `hit_sanctions` không có nút lên `approved`                                                                                |
| OPS-5  | Rút: ngăn hiện đủ đích. Người thứ nhất duyệt xong thấy chờ người thứ hai. Cùng người bấm lần hai nhận `SELF_APPROVAL`      |
| OPS-6  | Cảnh báo mở hiện `detail`. Đóng bằng `watch` không xóa hàng. Khách không có route đọc mẫu                                  |
| OPS-7  | Khiếu nại đóng được với `result`. Người có tên trong thân vụ không nhận và không đóng được                                 |
| OPS-8  | Tạo nhân sự rồi cấp `kyc` cần hai `legal` khác người được cấp. Lịch sử hiện hai dòng sự kiện nếu vừa tạo vừa cấp           |
| OPS-9  | `/markets` ngắt cả sổ cần hai `market`. Mở cờ sổ cần `market` và `reconciliation`. Thị trường không tự về `trading`        |
| OPS-10 | Hủy lệnh mở khi đang `trading` nhận `MARKET_NOT_HALTED`                                                                    |
| OPS-11 | `/` của `compliance` hiện số cảnh báo mở quá 4 giờ và dẫn tới `/surveillance` đã lọc                                       |
| OPS-12 | `engineering` vào `/accounts/[id]` thấy trang từ chối, không gọi API tài khoản                                             |
| OPS-13 | Thoát gọi `DELETE /ops/session`. Token cũ gọi `GET /ops/today` nhận 401                                                    |
| OPS-14 | `/api/admin` không được gọi từ `frontend_admin`. Tạo thị trường trên cổng đi `POST /ops/markets`                           |
| OPS-15 | Siết `account_risk_limits` một người được. Nới một người nhận `RISK_CAP_LOOSEN` hoặc `APPROVAL_NEEDS_SECOND`               |
| OPS-16 | Hai `market` chèn `venue_risk_caps` mới. Engine từ chối lệnh vượt trần mới. Không còn `UPDATE` tại chỗ trên đường vận hành |
| OPS-17 | Gỡ ngắt rút khi đối soát còn bẩn: nút tắt, câu nói điều kiện. API vẫn từ chối nếu gọi thẳng                                |
| OPS-18 | `/reports` xuất được tháng. File không chứa số định danh. UI không có câu đã đạt cấp độ 4                                  |

Xem trên trình duyệt cổng 3001, vai trò khác nhau. Giữ `UI-8` đến `UI-12`.

## 16. Thứ tự đợt lập trình

Một tin nhắn một lệnh. Đợt trước chưa xong thì không làm đợt sau. Trong đợt, làm API trước UI của cùng đợt. Route chưa có thì không vẽ form.

| Lệnh             | Làm                                                                                                                                   | Xong khi                                                                                                                             |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `Làm vận hành 1` | Route mục 12, hàm SQL, chuyển `venue_risk_caps` sang lịch sử chỉ chèn, test vai trò và hai người                                      | OPS API: thiếu vai trò 403, tự duyệt `SELF_APPROVAL`, lịch sử tham số đọc được. UI chưa bắt buộc đổi, trừ chỗ gãy vì đổi đọc trần sổ |
| `Làm vận hành 2` | Hoàn thiện hàng chờ mục 7 trên UI: KYC, rút, cảnh báo, khiếu nại, đối soát, nhân sự, công bố, báo cáo, thí điểm, foreign, thoát phiên | OPS-3 đến OPS-8, OPS-13, OPS-17, OPS-18                                                                                              |
| `Làm vận hành 3` | `/markets/[id]`, `/fees`, `/assets`, tạo token và thị trường, go-live, hủy lệnh mở, ngắt sổ                                           | OPS-9, OPS-10, OPS-14                                                                                                                |
| `Làm vận hành 4` | `/risk` đọc lịch sử và chèn ngưỡng. `/parameters` chuyển hướng                                                                        | OPS-1, OPS-2, OPS-16                                                                                                                 |
| `Làm vận hành 5` | Dải `/`, `/accounts/[id]`, `/house`, làm mới 15 giây                                                                                  | OPS-11, OPS-12, OPS-15                                                                                                               |

Giữ test giai đoạn đã đóng. Không gộp `Làm vận hành N` với `Làm scale N` hay `Làm bảo mật N`.

Cập nhật [bản đồ repo](../explain/03-ban-do-repo.md) khi từng đợt UI xong, không viết trước khi màn có.

## 17. Chưa chốt

- Tên thương mại, wordmark. Giữ spec 07 mục 9.
- Có làm WebSocket ops sau đợt 5 hay giữ làm mới 15 giây.
- Có cho `legal` đọc `GET /ops/audit` kèm `detail` đã lọc PII hay chỉ `action` và thời điểm. Đợt 1 trả `action`, `at`, `actor_staff_id`. Không trả số giấy tờ.
